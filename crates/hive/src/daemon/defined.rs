//! What the files of the person define, in the daemon: the registry of definition files of block
//! B11 (`hive_registry`), which the daemon loads at its start and scans on its own runtime and
//! clock, and from which it takes the world of its views and what each run is filed under.
//!
//! # The start
//!
//! The start loads the registry over the home with every kind of this build
//! (`hive_registry::kinds::every`) before it makes the hub ([`Watching::load`]), and gives the hub
//! what the files define ([`Defined`]):
//!
//! - the world of the views: the project tree of the registry, with the project that the home
//!   keeps for unfiled work first, as the views of the kit hold it; the accounts of the person's
//!   accounts file, in the person's order (`hive_registry::kinds::accounts`), and the account of
//!   each of their profiles by its key, derived from the folder of the profile as the daemon
//!   resolves a folder (`places`), below the person's folder where the file writes `~`, so that
//!   the readings of the status line of a session started by hand reach the account of its
//!   profile (block B10). A profile whose folder does not resolve on the node, or lies on another
//!   share or machine than the home and the person's folder, or which names a folder by `~` where
//!   the person's folder is not known, has no key, and the daemon says how many have none. Then the
//!   context window of each model that the price table names, by which the context of a session has
//!   its share; and the time for which a node counts as online after its last report, which no file
//!   names (`hub::ONLINE_AFTER_REPORT_MS`). A model whose window no table names gives its session
//!   no share, as before;
//! - the price table: the home's laid over the shipped one (`hive_registry::kinds::prices::of`),
//!   by which cost prices each request;
//! - the folders that declare a project, by which the ingest files the run of a session that the
//!   person started by hand ([`Declared`], block B09's `Declarations`), with the definitions of the
//!   same snapshot that stand for a run of each project ([`Definitions`]), by which the ingest
//!   records what defined each run that it opens;
//! - the rules of the file `rules.toml` of the home, or why that file gives none
//!   (`crate::rules::file`), from which the start makes the list of rules in force before it makes
//!   the hub (`crate::rules::daemon`).
//!
//! # The scan
//!
//! A task on the runtime of the daemon (`listen.rs`) waits until the time of the clock of the
//! daemon that the registry names for its next scan ([`Watching::due_in`]), on the timer of the
//! daemon (`sources::Deadline`), and scans every root at the time of the clock on a thread that
//! may block ([`Watching::scan`]). Where a definition, a problem or a root changed, the hub takes
//! what the snapshot that then stands defines (`Hub::define`), and the rules take their file again,
//! which changes the list in force only where that file changed. The task ends with the serving,
//! before the parts stop. A clock that a correction moved back holds no scan back for longer than
//! the interval of the scans (`hive_registry::version::SCAN_EVERY_MS`).
//!
//! The scan is the registry's scan in two phases (`Registry::scan_shared`): the lock of the
//! registry is held to take what the scan reads against and to swap in its snapshot, and for no
//! work on the file system. So the writer of the store never waits on a scan, and a scan whose
//! listing takes long, as on a share that does not answer, holds no hook: a session that starts in
//! a checkout has the checkout added while the scan reads (A checkout that a session starts in). A
//! scan that a checkout was added beside is dropped by the registry, and the hub takes the world
//! with the checkout, as after any checkout that was added.
//!
//! # A checkout that a session starts in
//!
//! Where the observation of a hook says that a session starts in a folder of the node of the home,
//! the hub asks the registry of the checkout that holds that folder before the run of the session
//! is filed ([`Watching::checkouts`], `Hub::watch_checkouts`): its canonical path is searched
//! upwards for `.hive/project.toml` (`hive_registry::file::repository_of`, which passes over the
//! person's folder and the folder of the home), and a checkout that it finds becomes a root of the
//! registry (`Registry::add_repository_shared`, the form behind a lock of
//! `Registry::add_repository`, whose doc asks the daemon for this call). The job of the hook files
//! the run by what the snapshot then declares. The next scan gives the hub the world of that
//! snapshot, with the projects of the checkout, as it gives a change of a file. A folder that no
//! checkout holds adds nothing.
//!
//! A repository may hold a project below another one, each with its own file. The one of the session
//! stands below the others, so each at a folder above it is added first, up to the top of the repository
//! (`placing/files.rs`): a project whose parent nobody read has no place in the tree, and its run would be
//! filed nowhere. In a repository whose top is the checkout this is one look at one name, since the writer waits.
//!
//! The file of a worktree gives way to the one of its main checkout, and no session need have started there yet. So
//! the main checkout that git names is added before the worktree ([`mains_at`]). Were the worktree read alone, the
//! first place that its project is given would be the one that the worktree says, and that is kept ([`moves`]).
//!
//! The checkout is added in the registry's two phases too: its `.hive/` folder alone is listed and read
//! outside the lock of the registry, and the lock is taken to make it a root and swap in the snapshot with
//! its files, which keeps the files of the other roots as they stand. So a listing of the home that takes
//! long holds no hook, and a listing of the checkout that takes long holds no reader of the registry and no
//! scan. **The job of the hook reads nothing of it by itself** (`defined/below.rs`): a reader of the picture
//! does before it, and where that got no answer the session waits, and nobody else does.
//!
//! The home keeps which checkouts are roots, and a start gives them to the registry again, so that a
//! restart changes nothing of what the files say ([`kept`]).
//!
//! # A checkout that a launch names
//!
//! A launch names a folder in which no session may have been yet. What the files say with its checkout is asked
//! before the launch, by the look of a hook and on a copy of the registry, and the checkout is taken up once the launch
//! is in the log ([`tried`]).
//!
//! # Each folder is asked for once
//!
//! The declarations and the policies of a snapshot name each folder as the file system spells it. A session
//! that starts in a new checkout makes a new snapshot, and waits until each folder of it is known. On Windows
//! one folder takes about a millisecond, so asking for each of a hundred checkouts again would take a tenth of
//! a second. So the daemon keeps what it was told of each folder ([`Once`]), and the folders of the new checkout
//! alone are asked for. The next scan after it asks for all of
//! them again, on its own thread, as does every scan that finds a change, and makes the policies with them. A folder
//! that was moved, or a link that leads elsewhere, is known from then on, also where a session starts in a checkout
//! that the daemon knows. The folders that a file of the home lists for a project are that project's whatever stands
//! in them, and a checkout whose whole folder is gone holds no work of a project. So each scan asks for those of the
//! checkouts without their project file, and each tenth one, of which none found anything, for those that the home
//! lists ([`LISTED_EVERY`]). Where one of these is another than it was, all others are asked for again
//! ([`Watching::turned`]).
//!
//! # A folder that a file names
//!
//! A project file names the folders of its workspaces, and the accounts file those of its profiles.
//! Whoever may write such a file could name a folder on another machine, which would then be contacted
//! at each start, at each scan that changed a file, and in the job of a hook. So such a folder is asked
//! for beside its file alone, by the rule of `hive_core::place::reach` and through the links on its way
//! (`Resolve::resolve_named`). A workspace that is not asked for is declared by its spelling, and a
//! session that starts there is filed by it where the harness spells the folder alike. A profile that
//! is not asked for has no key, and the daemon says how many have none. A checkout that is a root
//! already, and the folder that a hook reports, are asked for as they are.
//!
//! # A run keeps what it started with
//!
//! A snapshot never changes, and the hub hands the declarations of the snapshot that stands when a
//! hook comes to the job of that hook. The ingest files a run once, when it opens it: so a run
//! keeps the project that the files declared at its start, whatever changes on disk later, and a
//! run that opens after a scan takes what the new files declare (B11's checklist, line 3).
//!
//! The run's log names the version of each definition that stood for it, by its hash: the ingest
//! writes `run.defined` right after the start of a run that it opens, in the same batch, from the
//! definitions that the declarations of that job give for the project that it files the run under
//! (`Declarations::defined`). They are the files of the four kinds of B11, project, router, role
//! and prices, that the snapshot of those declarations holds with a version, from Hive, from the
//! installation, and from the roots of the run's project and of each project above it in the tree
//! ([`Definitions::for_run_of`]). A file that changes while the run goes on leaves the run's record
//! on the version of its start, and a run that opens after the scan names the new version. The
//! events that name the version of a definition beside it, a plan and the use of a template, are
//! written by the blocks that start runs from definitions, from the snapshot of their run.
//!
//! What the daemon says of the files names how many changed and how many problems they have, and
//! never what a file holds, since a file may hold a secret: `hive check` names each problem. A
//! standing rule of the inbox that waits for the person's confirmation is no problem of its file: the
//! hub, which knows what was confirmed, names where each stands (`inbox/confirmed.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use hive_api::server::read::World;
use hive_claude::adapter::harness;
use hive_core::clock::Clock;
use hive_core::cost::PriceTable;
use hive_core::event::run::{self, Definition, DefinitionOrigin};
use hive_core::id::{NodeId, ProjectId, WorkspaceId};
use hive_core::place::Folder;
use hive_core::place::{Spelling, System, links};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Root, Whose, repository_of};
use hive_registry::kinds::sanitizer::{self, InForce};
use hive_registry::kinds::{self, accounts, prices, project, role, router};
use hive_registry::problem::printable;
use hive_registry::registry::{Changed, Origin, Registry, Snapshot};
use hive_registry::version::SCAN_EVERY_MS;
use hive_router::contract::Request;
use hive_router::rules::files;
use hive_router::rules::stood::{self, Stood};
use hive_router::rules::ways::{Ways, Why};
use hive_router::shadow::decide::{Facts, request};
use hive_router::shadow::writer::OfRoutes;
use hive_router::tiers::{UNPRICED, cost_of};
use hive_store::contract::Reader;
use hive_store::ingest::Home;
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::{Resolution, Resolve};
use hive_store::projections::tree::places::Place;

use super::disk::{FilesOnDisk, FoldersOnDisk};
use super::hub::{Checkouts, first_world, unfiled};
use super::inbox::confirmed::Declares;
use super::inbox::place;
use super::picture::{Picture, Silence};
use super::placing::door::{self, At, Door, Work};
use super::placing::files::{self as place_files, Grounds, Not, Stands, Worktrees};
use super::placing::near::Near;
use super::placing::types::{self, Types};
use super::router::Policies;
use crate::accounts::launch::OfFile;
use crate::doctor::machine::managed_settings;
use crate::rules::file::{self as rules_file, Unread};
use crate::rules::making::Definitions as RuleDefinitions;
pub use below::Rounds;
use below::{Adds, Below, ByDisk, Looks};

mod below;
mod kept;
pub mod moves;
mod tried;

pub use kept::{CHECKOUTS_FILE, Unfiled};
pub use tried::Tried;

/// What the files of the person define for the hub at one time (the module doc).
#[derive(Clone)]
pub struct Defined {
    /// The world of the views: the project tree, the windows of the models, and the time for which
    /// a node counts as online.
    pub world: World,
    /// The price table, or `None` where no table loads.
    pub prices: Option<PriceTable>,
    /// The folders that declare a project.
    pub declarations: Arc<dyn Declarations>,
    /// The policies by which the writer of shadow mode decides ([`Policied`]).
    pub policies: Arc<dyn Policies>,
    /// The definitions of the list of rules, or why the file of rules gives none.
    pub rules: Result<RuleDefinitions, Unread>,
    /// What the files declare of the standing rules of the inbox (`inbox/confirmed.rs`).
    pub standing: Arc<Declares>,
    /// What the file `sanitizer.toml` of the home adds to the sanitizer.
    pub sanitizer: InForce,
    /// The person's rules for using their accounts, or those that hold where they wrote none.
    pub using: accounts::Using,
    /// What the accounts file says of a launch on this node: the accounts with a profile here, and whether one of them
    /// names the default one (block B31).
    pub of_accounts: OfFile,
}

impl Defined {
    /// What `snapshot` defines for the home `ids` in the folder `folder`, its folders resolved and
    /// spelled on `places`, the file system of the node of the home, for the person whose folder is
    /// `person`, below which the accounts file names a folder by `~`.
    pub fn of(
        snapshot: &Arc<Snapshot>,
        ids: Home,
        folder: &Path,
        places: &dyn Resolve,
        person: Option<&Path>,
    ) -> Self {
        let home = unfiled(ids.unfiled);
        let mut projects = vec![home];
        projects.extend(
            project::tree(snapshot)
                .projects
                .into_iter()
                .filter(|project| project.id != ids.unfiled),
        );
        let standing = Declares::of(snapshot, ids.unfiled, places);
        let list = prices::of(snapshot);
        let windows = list
            .as_ref()
            .map(|list| {
                list.windows
                    .iter()
                    .filter_map(|(model, window)| {
                        DialSetting::from_reported(model)
                            .ok()
                            .map(|model| (model, *window))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            world: World {
                projects: vec![(None, projects)],
                accounts: accounts::accounts(snapshot),
                profiles: accounts::keys(snapshot, ids.node, person, &|profile| {
                    of_profile(places, folder, person, profile)
                }),
                windows,
                ..first_world()
            },
            prices: list.map(|list| list.table),
            declarations: Arc::new(Declared::of(snapshot, ids.node, places)),
            policies: Arc::new(Held::of(snapshot, ids.unfiled, places)),
            rules: rules_file::of_snapshot(snapshot, folder),
            standing: Arc::new(standing),
            sanitizer: sanitizer::in_force(snapshot),
            using: accounts::of(snapshot).map_or_else(Default::default, |file| file.using.clone()),
            of_accounts: OfFile::read(snapshot, &harness(), person, &|profile| {
                of_profile(places, folder, person, profile)
            }),
        }
    }
}

/// The policies of one snapshot by which the writer of shadow mode decides a session (`router.rs`):
/// the policy that the router files of the snapshot give the request of the session, in the project of
/// its run at the time of its start (`hive_router::rules::ways`), or why its launch would wait, with
/// the router file of the checkout of its workspace as its own where the snapshot holds that checkout
/// as a root (D15 of B19). That checkout is the nearest root at the folder of the workspace or above it
/// (`placing/door.rs`), as a run is filed by the nearest folder that is declared. So a project in a folder
/// without git, or below the top of a repository, is held like any other. A checkout is known by the key of its
/// spelling on the node of the home, as a declared folder is.
///
/// The writer asks it at each hook that starts a session or a worker, so it reads the price table
/// of its snapshot once, and the ways up of each project, with its own checkout or none, once
/// (`hive_router::rules::files::ways`): a policy is then the levels of the way that holds for the
/// request, priced at the time of the session's start. What it keeps grows with the projects
/// and the checkouts of the snapshot, never with the log.
///
/// A run stays in the project of its start. So a session that started in a folder without a project file
/// stays under the home's project for unfiled work, also once the person wrote that file and the folder
/// is a checkout of another project. That checkout is none of the session's then, and the session is
/// placed as before. Where its file does not load, the checkout stays the session's own: a session may
/// have broken it, and then the session waits. So does one that started once the folder was a checkout
/// ([`kept`], Since when), also when its file loads again: it is filed there since the file did not load
/// at that moment, or since the tree had no place for its project.
///
/// A project of which no file gives the place that it had waits ([`moves`]), and so does all work in a checkout
/// that declared it, whatever project its file names now. While the file that keeps the checkouts and those
/// places cannot be read, all work waits. Work waits for a checkout that is kept and gave no answer yet too
/// ([`Held`]).
pub struct Policied {
    snapshot: Arc<Snapshot>,
    unfiled: ProjectId,
    system: System,
    /// The checkouts that are roots, by the keys of their own spellings, and of where each leads now, where a link was
    /// put in its place. A snapshot holds two that lead to one folder for one, so no key is that of two. The other one is
    /// known by its own name ([`Held::holder`]).
    checkouts: BTreeMap<String, PathBuf>,
    /// Those that are roots.
    roots: BTreeSet<PathBuf>,
    /// The folders that the project files kept in the home list on this node, by the keys of their spellings.
    listed: BTreeMap<String, ProjectId>,
    /// The checkouts whose folder is gone, which hold no work any more ([`gone_in`]).
    gone: BTreeSet<PathBuf>,
    prices: Option<prices::PriceList>,
    ways: Mutex<BTreeMap<OfProject, Arc<Ways>>>,
    /// Since when each checkout is one ([`kept`]).
    since: kept::Since,
    /// Where the projects stood, and those that have not that place, with where each stands now.
    places: Arc<moves::Places>,
    waiting: BTreeMap<ProjectId, stood::Now>,
    /// The checkouts whose file names another project than the one to which they are held ([`moves::Places::left`]).
    left: BTreeMap<PathBuf, stood::Now>,
    /// The project to which each checkout is held that came with a project which another one took
    /// ([`moves::Places::came`]).
    came: BTreeMap<PathBuf, ProjectId>,
    /// Whether the file that keeps the checkouts cannot be read, and that file.
    unread: (Arc<AtomicBool>, String),
}

/// A project, with the own checkout of the work where it has one.
type OfProject = (ProjectId, Option<Origin>);

impl Policied {
    /// The policies of `snapshot`, its checkouts spelled on `places`, the file system of the node
    /// of the home, which keeps the project `unfiled` for unfiled work.
    pub fn of(snapshot: &Arc<Snapshot>, unfiled: ProjectId, places: &dyn Resolve) -> Self {
        let system = places.system();
        let checkouts = snapshot.roots().iter().filter_map(|root| match root {
            Root::Repository(path) => Some((Folder::new(path.display().to_string()).ok()?, path)),
            _ => None,
        });
        let key = |folder: &Folder| Spelling::of(system, folder).key().to_owned();
        let leads = |folder: &Folder| places.resolve(folder).resolved.map(|to| key(&to));
        let to = (checkouts.clone()).filter_map(|(at, one)| Some((leads(&at)?, one.clone())));
        let own = (checkouts.clone()).map(|(at, one)| (key(&at), one.clone()));
        let by_key = to.chain(own).collect();
        Self {
            snapshot: Arc::clone(snapshot),
            unfiled,
            system,
            roots: checkouts.map(|(_, one)| one.clone()).collect(),
            checkouts: by_key,
            listed: listed_in(snapshot, places),
            gone: gone_in(snapshot, places),
            prices: prices::of(snapshot),
            ways: Mutex::new(BTreeMap::new()),
            since: kept::Since::default(),
            places: Arc::default(),
            waiting: BTreeMap::new(),
            left: BTreeMap::new(),
            came: BTreeMap::new(),
            unread: (Arc::default(), String::new()),
        }
    }

    /// The same policies, by which a session waits that started in a checkout of `since` and was filed as
    /// unfiled work, and any of a project that has not the place that `moves` kept, and all while the file
    /// of the checkouts cannot be read.
    fn over_the_kept(mut self, moves: &moves::Moves, places: Arc<moves::Places>) -> Self {
        self.since = Arc::clone(&moves.since);
        let file = moves.home.join(CHECKOUTS_FILE).display().to_string();
        self.unread = (Arc::clone(&moves.unread), file);
        let says = moves::Says::of(&self.snapshot);
        self.waiting = places.waiting(&says);
        self.left = places.left(&self.snapshot, &says);
        self.came = places.came(&self.snapshot);
        self.places = places;
        self
    }

    /// The project to which a checkout is held: the one that it declared, or that of the checkout with whose new
    /// project it came.
    fn holds(&self, checkout: &Path) -> Option<ProjectId> {
        let declared = self.places.declared_by(checkout);
        declared.or_else(|| self.came.get(checkout).copied())
    }

    /// The checkouts that are kept and are no roots of the snapshot, but for those of `away` ([`kept::displaced`]), each
    /// with the key of its spelling. One that is a root by another spelling of its name is left out.
    fn displaced(
        &self,
        away: &BTreeMap<PathBuf, kept::Away>,
    ) -> Vec<(String, PathBuf, kept::Times)> {
        let displaced = kept::displaced(&self.since, away, |one| self.roots.contains(one));
        let displaced = displaced.into_iter();
        displaced
            .filter_map(|(one, times)| Some((self.key_at(&one)?, one, times)))
            .filter(|(key, _, _)| self.root_named(key).is_none())
            .collect()
    }

    /// The root whose own spelling has this key.
    fn root_named(&self, key: &str) -> Option<&Path> {
        let root = self.checkouts.get(key)?;
        (self.key_at(root).as_deref() == Some(key)).then_some(root)
    }

    fn key(&self, folder: &Folder) -> String {
        Spelling::of(self.system, folder).key().to_owned()
    }

    /// The key of the spelling of a checkout, or `None` where that is no text.
    fn key_at(&self, checkout: &Path) -> Option<String> {
        Some(self.key(&folder_of(checkout)?))
    }

    /// The keys of `folder` and of each folder above it, the nearest first.
    fn above(&self, folder: Option<&Folder>) -> Vec<String> {
        let folder = folder.map(|folder| Spelling::of(self.system, folder));
        let above = folder.iter().flat_map(Spelling::ancestors);
        above.map(|one| one.key().to_owned()).collect()
    }

    /// Whether a checkout is gone with its folder. A plain folder in its place is none of it.
    fn is_gone(&self, checkout: &Path) -> bool {
        self.gone.contains(checkout) || kept::went(&self.since, checkout).is_some()
    }

    /// Whether a checkout that is a root holds nothing of the work of `counts`: its folder is gone, or the person let its
    /// project go. One that is gone holds unfiled work still that began while it was a checkout, of which nobody knows the
    /// pins, and which has no other file.
    fn holds_nothing(&self, checkout: &Path, counts: &Counts) -> bool {
        let is_filed = counts.project != self.unfiled;
        let times = || kept::times(&self.since, checkout);
        let is_none_of_its = || times().is_some_and(|times| !times.hold(counts.began));
        self.places.let_go(checkout) || self.is_gone(checkout) && (is_filed || is_none_of_its())
    }

    /// The checkout that is a root and has this key, or `None` where it holds nothing of the work of `counts`.
    fn checkout(&self, key: &str, counts: &Counts) -> Option<&Path> {
        let checkout = self.checkouts.get(key).map(PathBuf::as_path);
        checkout.filter(|checkout| !self.holds_nothing(checkout, counts))
    }

    /// Whether a file that loaded declares `project`.
    fn is_declared(&self, project: ProjectId) -> bool {
        let files = self.snapshot.all::<project::ProjectKind>();
        files.iter().any(|file| file.definition.id == project)
    }

    /// The file of the checkouts, where it cannot be read.
    fn unread(&self) -> Option<String> {
        let (unread, file) = &self.unread;
        unread.load(Ordering::SeqCst).then(|| file.clone())
    }

    /// What counts for `work` in a folder.
    fn counts(&self, work: &Work<'_>, folder: Option<&Folder>) -> Counts {
        let (project, began) = (work.project, work.began);
        let above = self.above(folder);
        let is_listed = |key: &String| self.listed.get(key) == Some(&project);
        Counts {
            listed: above.iter().position(is_listed),
            project,
            began,
            above,
        }
    }

    /// The ways up from `project` for work in the checkout `own`, or from the project to which this one is held, where
    /// that waits for the word of the person. Work in a checkout whose file names another project than that waits too.
    fn ways(&self, project: ProjectId, own: Option<Origin>) -> Arc<Ways> {
        let checkout = match &own {
            Some(Origin::Root(Root::Repository(one))) => Some(one),
            _ => None,
        };
        let declared = checkout.and_then(|one| self.holds(one));
        let kept = declared.and_then(|declared| self.places.stood.get(&declared));
        let left = checkout.and_then(|one| self.left.get(one));
        if let Some((now, kept)) = left.zip(kept) {
            return Arc::new(Ways {
                levels: Vec::new(),
                waits: Some(Why::Moved {
                    project: kept.path.clone(),
                    now: now.clone(),
                }),
            });
        }
        let declared = declared.filter(|declared| self.waiting.contains_key(declared));
        let project = declared.unwrap_or(project);
        let makes = || {
            let kept = self.places.stood.get(&project);
            let mut ways = files::ways_from(&self.snapshot, project, own.as_ref(), kept);
            // A worktree may still give the place that its main checkout gives no more ([`moves`]).
            if let Some((now, kept)) = self.waiting.get(&project).zip(kept)
                && ways.waits.is_none()
            {
                ways.levels.clear();
                ways.waits = Some(Why::Moved {
                    project: kept.path.clone(),
                    now: now.clone(),
                });
            }
            Arc::new(ways)
        };
        // One that is no root is named by the log, whose folders are without number.
        let is_of_the_log =
            matches!(&own, Some(Origin::Root(one)) if !self.snapshot.roots().contains(one));
        if is_of_the_log {
            return makes();
        }
        let mut ways = self.ways.lock().unwrap_or_else(PoisonError::into_inner);
        let ways = ways.entry((project, own.clone())).or_insert_with(makes);
        Arc::clone(ways)
    }
}

/// The files of a checkout, as a snapshot names them.
fn origin_of(checkout: &Path) -> Origin {
    Origin::Root(Root::Repository(checkout.to_owned()))
}

/// What counts for a piece of work, of its folder and of those above it (`placing/door.rs`, What the home lists).
struct Counts {
    project: ProjectId,
    /// When the session of the work began, where somebody knows it.
    began: Option<Timestamp>,
    /// The keys of the folders, the nearest first.
    above: Vec<String>,
    /// Which of them the home lists for the project, the nearest.
    listed: Option<usize>,
}

impl Counts {
    /// Whether the checkout with the key `key` counts, whose file declares or declared last the project `declares`.
    /// One with a key that is none of the folders is where a link leads, and counts.
    fn has<'a>(
        &self,
        key: impl FnOnce() -> Option<&'a str>,
        declares: impl FnOnce() -> Option<ProjectId>,
    ) -> bool {
        let Some(listed) = self.listed else {
            return true;
        };
        let at = key().and_then(|key| self.above.iter().position(|one| one == key));
        at.is_none_or(|at| at < listed || at == listed && declares() == Some(self.project))
    }
}

/// The policies of a snapshot held against all that the home keeps, by which work of every kind gets its routes
/// (`placing/door.rs`). Beside those of [`Policied`] it knows the kept checkouts that are no roots yet ([`kept`],
/// The start): work in one of them waits, and so does the work of a project that no file declares and that one
/// of them declared last. And it knows those that are none any more, each by its own name ([`Self::holder`]).
struct Held {
    policied: Arc<Policied>,
    away: Arc<BTreeMap<PathBuf, kept::Away>>,
    /// Those that are no roots and gave an answer, by the keys of their own spellings ([`Policied::displaced`]).
    displaced: Vec<(String, PathBuf, kept::Times)>,
    /// The folder of the place that the files were asked for, where they were asked for one.
    folder: Option<Folder>,
}

impl Held {
    /// The policies of a home that keeps nothing.
    fn of(snapshot: &Arc<Snapshot>, unfiled: ProjectId, places: &dyn Resolve) -> Self {
        Self {
            policied: Arc::new(Policied::of(snapshot, unfiled, places)),
            away: Arc::default(),
            displaced: Vec::new(),
            folder: None,
        }
    }

    /// The checkout by which the work of `counts` goes in the place with the key `key`: the one that is there, or the one to
    /// which a link of the person led from there last ([`moves::Places::led`]). Each is known by its own name, since the
    /// registry may have the two for one, by the name of the link. One that is no root and is not gone, or that gave no
    /// answer yet, holds the work as well, which then waits for its file. `None` where no checkout holds it.
    fn holder(&self, key: &str, counts: &Counts) -> Option<Holder<'_>> {
        let (policied, led) = (&*self.policied, &self.policied.places.led);
        let is_unfiled = counts.project == policied.unfiled;
        let (mut key, mut known) = (key.to_owned(), None);
        for step in 0..=led.len() {
            let named = policied.root_named(&key);
            // One that was read by its own name since is a root, and no more away.
            if named.is_none()
                && let Some(away) = kept::away_at(&self.away, &key)
            {
                return Some(Holder::Away(away));
            }
            let own = self.holds_unfiled(&key, counts);
            let root = own.or_else(|| policied.checkout(&key, counts));
            // Unfiled work stays with the checkout in whose folder it began.
            if is_unfiled && root.is_some() {
                return root.map(Holder::Known);
            }
            known = root.or(known);
            let displaced = self.displaced.iter().find(|(at, _, _)| *at == key);
            let one = displaced.map(|(_, one, _)| one.as_path());
            let one = one.or(named);
            let next = one.and_then(|one| led.get(one));
            let Some(next) = next.and_then(|to| policied.key_at(to)) else {
                let itself = one.filter(|one| !policied.holds_nothing(one, counts));
                return root.or(itself).or(known).map(Holder::Known);
            };
            // Two notes of different times may lead to each other. Then nobody knows where the work goes.
            if step == led.len() {
                known = known.or(one);
            }
            key = next;
        }
        known.map(Holder::Known)
    }

    /// The own checkout of the work (`placing/door.rs`), where `counts` says what counts for it.
    fn own(&self, work: &Work<'_>, counts: &Counts) -> Option<Origin> {
        let policied = &*self.policied;
        let holder = |key: &str| Some(self.holder(key, counts)?.checkout());
        let near = |one: &Path| place_files::Near {
            root: origin_of(one),
            // One that nobody noted yet came later than each session.
            since: Some(kept::noted(&policied.since, one).unwrap_or(Timestamp::MAX)),
        };
        let above = counts.above.iter();
        let above: Vec<_> = above.filter_map(|key| Some((key, holder(key)?))).collect();
        let read = |read: &place_files::Near| match &read.root {
            Origin::Root(Root::Repository(one)) if policied.holds_nothing(one, counts) => {
                Some(near(holder(&policied.key_at(one)?)?))
            }
            _ => Some(read.clone()),
        };
        let mut nears: Vec<_> = match work.at {
            At::Folder(_) => above.iter().map(|(_, one)| near(one)).collect(),
            At::Read { roots } => roots.iter().filter_map(read).collect(),
        };
        nears.retain(|near| {
            let Origin::Root(Root::Repository(one)) = &near.root else {
                return true;
            };
            let at = || above.iter().find(|(_, holder)| holder == one);
            let declares = || project::project_of(&policied.snapshot, &near.root);
            counts.has(|| at().map(|(key, _)| key.as_str()), declares)
        });
        door::own(&policied.snapshot, policied.unfiled, work, &nears).cloned()
    }

    /// The project file for which work waits since the drive or the share of its checkout gave no answer yet: that of
    /// the checkout in which it runs, or of the one that declared its project last, where no file declares that now.
    fn awaited(&self, counts: &Counts) -> Option<String> {
        if self.away.is_empty() {
            return None;
        }
        let policied = &*self.policied;
        let declared = &policied.places.declared;
        // One that is a root stands nearer than any that is away above it.
        let nearest = counts.above.iter().find_map(|key| {
            let Holder::Away(away) = self.holder(key, counts)? else {
                return Some(None);
            };
            let declares = || declared.get(away).copied();
            counts.has(|| Some(key), declares).then_some(Some(away))
        });
        let own = nearest.flatten();
        let project = counts.project;
        let known = project == policied.unfiled || policied.is_declared(project);
        kept::awaited(&self.away, declared, own, (!known).then_some(project))
    }

    /// The nearest checkout that holds unfiled work of `counts` though it is no root: its folder is gone and a link stands
    /// in its place, or stood there at the last start, so that the registry has what that leads to. It is known by its own
    /// name, whatever that is and whichever of the two was read first ([`kept`], A link in its place).
    fn displaced(&self, counts: &Counts) -> Option<&Path> {
        let mut above = counts.above.iter();
        above.find_map(|key| self.holds_unfiled(key, counts))
    }

    /// The same for the place with the key `key`.
    fn holds_unfiled(&self, key: &str, counts: &Counts) -> Option<&Path> {
        let policied = &*self.policied;
        let mut displaced = self.displaced.iter();
        let (_, checkout, times) = displaced.find(|(at, _, _)| at == key)?;
        let declares = || policied.places.declared.get(checkout).copied();
        let is_held = counts.project == policied.unfiled
            && times.hold(counts.began)
            && !policied.places.let_go(checkout);
        (is_held && counts.has(|| Some(key), declares)).then_some(checkout)
    }

    /// The policy that the files give `request`, whose prices are those of `at`, for work in `folder` whose session
    /// began then.
    fn by(&self, request: &Request, at: Timestamp, folder: Option<&Folder>) -> OfRoutes {
        let ways = self.ways(&Work {
            project: request.project,
            began: Some(at),
            at: At::Folder(folder),
        });
        let cost = |model: &DialSetting| {
            let list = self.policied.prices.as_ref();
            list.map_or(UNPRICED, |list| cost_of(&list.table, model, at))
        };
        ways.of(request, &cost).into()
    }
}

/// The checkout by which work goes in a place ([`Held::holder`]).
enum Holder<'a> {
    /// It gave an answer.
    Known(&'a Path),
    /// It gave none yet.
    Away(&'a Path),
}

impl<'a> Holder<'a> {
    fn checkout(self) -> &'a Path {
        match self {
            Self::Known(one) | Self::Away(one) => one,
        }
    }
}

impl Door for Held {
    fn ways(&self, work: &Work<'_>) -> Arc<Ways> {
        let folder = match work.at {
            At::Folder(folder) => folder,
            At::Read { .. } => self.folder.as_ref(),
        };
        let counts = self.policied.counts(work, folder);
        let away = self.awaited(&counts).map(|file| Why::Unknown { file });
        let unread = || (self.policied.unread()).map(|file| Why::Forgotten { file });
        let displaced = || {
            let file = kept::file_of(self.displaced(&counts)?);
            Some(Why::Unknown { file })
        };
        if let Some(why) = away.or_else(unread).or_else(displaced) {
            return Arc::new(Ways {
                levels: Vec::new(),
                waits: Some(why),
            });
        }
        let ways = |work: &Work<'_>| {
            let own = self.own(work, &counts);
            let is_in_one = own.is_some();
            (self.policied.ways(work.project, own), is_in_one)
        };
        let (read, _) = ways(work);
        if matches!(work.at, At::Folder(_)) || read.waits.is_some() {
            return read;
        }
        // A session may have put a link in the place of its folder. It waits for the checkout that it left as well.
        let (left, is_in_one) = ways(&Work {
            at: At::Folder(folder),
            ..*work
        });
        if is_in_one && left.waits.is_some() {
            left
        } else {
            read
        }
    }

    fn stood(&self) -> &BTreeMap<ProjectId, Stood> {
        &self.policied.places.stood
    }

    fn declared_by(&self, checkout: &Path) -> Option<ProjectId> {
        // What stands in the place of a checkout that is gone may be no checkout and a problem all the same, as a file
        // by the name of its folder. A project that the person let go is held for no checkout.
        let policied = &*self.policied;
        (policied.places.declared_by(checkout)).filter(|_| !policied.is_gone(checkout))
    }

    fn way_out(&self, why: &Why) -> Option<String> {
        let (_, kept) = &self.policied.unread;
        match why {
            Why::Forgotten { file } => Some(format!(
                "The account of the daemon needs the right to read {}, and no other program may keep that file closed. The daemon reads it again by itself, at each scan.",
                printable(file)
            )),
            Why::Unknown { file } => {
                let is_it = |one: &&PathBuf| *file == kept::file_of(one);
                // One that is gone, or has a link in its place, holds unfiled work alone ([`Policied::holds_nothing`]). Each
                // other one that is no root stands still.
                let policied = &*self.policied;
                let is_gone = |one: &&PathBuf| policied.is_gone(one);
                let is_led = |one: &&PathBuf| policied.places.led.contains_key(*one);
                let displaced = self.displaced.iter().map(|(_, one, _)| one);
                let displaced = displaced.filter(|one| is_gone(one) || is_led(one));
                let mut gone = policied.roots.iter().filter(is_gone).chain(displaced);
                if let Some(gone) = gone.find(is_it) {
                    return Some(format!(
                        "The checkout {} is gone with its folder. Work that began there and is filed under no project waits until its session ends, also where the folder comes back and after a new start of the daemon, so the same call gets no other answer. A new session in another folder does not wait for it.",
                        printable(&gone.display().to_string())
                    ));
                }
                let mut away = self.away.keys();
                let checkout = away.find(is_it)?.display().to_string();
                Some(format!(
                    "The checkout {} has given the daemon no answer since it started, as one on a drive that is away or on another machine. The daemon reads it once its drive is back, and one on another machine with the next session that starts there. Where it will not come back, the person stops the daemon and takes the entry of that checkout out of {}.",
                    printable(&checkout),
                    printable(kept)
                ))
            }
            // These say themselves what helps, or name the file to mend.
            Why::Moved { .. }
            | Why::NeverLoaded { .. }
            | Why::Undeclared { .. }
            | Why::Disagree => None,
        }
    }
}

impl Policies for Held {
    fn policy(&self, facts: &Facts, folder: Option<&Folder>) -> OfRoutes {
        self.by(&request(facts), facts.started_at, folder)
    }
}

/// What a [`Held`] is made of, for all that place work and for the words before a launch.
#[derive(Clone)]
struct Holds {
    unfiled: ProjectId,
    places: Arc<Once>,
    /// The kept checkouts that the registry does not have yet ([`kept`]).
    remembered: kept::Remembered,
    /// Since when each checkout is one, by the clock of the daemon.
    since: kept::Since,
    /// Where the projects stood.
    moves: moves::Moves,
    /// The policies of the last snapshot that one of them asked for, by that snapshot.
    policied: Arc<Mutex<Option<Of<Policied>>>>,
}

impl Holds {
    /// The policies of `snapshot` for work in `folder`, where the files were asked for one place. `away` was read
    /// before the snapshot: a checkout that became a root meanwhile is in the snapshot as well.
    fn held(
        &self,
        snapshot: &Arc<Snapshot>,
        away: Arc<BTreeMap<PathBuf, kept::Away>>,
        folder: Option<Folder>,
    ) -> Held {
        self.held_by(self.places.as_ref(), snapshot, away, folder)
    }

    /// The same with the folders asked for on `places`.
    fn held_by(
        &self,
        places: &dyn Named,
        snapshot: &Arc<Snapshot>,
        away: Arc<BTreeMap<PathBuf, kept::Away>>,
        folder: Option<Folder>,
    ) -> Held {
        let stood = self.moves.see(snapshot);
        let of = (Arc::clone(snapshot), Some(Arc::clone(&stood)));
        let policied = Of::made_by(&self.policied, of, (&self.places, places), |snapshot| {
            let policied = Policied::of(snapshot, self.unfiled, places);
            Arc::new(policied.over_the_kept(&self.moves, stood))
        });
        Held {
            displaced: policied.displaced(&away),
            policied,
            away,
            folder,
        }
    }
}

/// The folders that the project files of a snapshot declare on the node of the home, each by the
/// key of its spelling on that node, resolved where it resolves (B11's `declarations`, B09's
/// `place`). A folder that two files declare is the first one's, in the order of the snapshot. A
/// folder of another node, which a file names by the name of that node, is not the home's to file:
/// the home files only the runs of its own node (`hive_store::ingest::attribute`).
///
/// It gives the definitions of the same snapshot that stood for a run of each project as well
/// ([`Definitions`]), so that the record of what defined a run names the files that filed it.
#[derive(Clone, Debug)]
pub struct Declared {
    node: NodeId,
    folders: BTreeMap<String, ProjectId>,
    definitions: Definitions,
}

impl Declared {
    /// The folders that `snapshot` declares on the node `node`, resolved and spelled on `places`. A
    /// folder that a project file names is asked for beside the root of that file alone
    /// (`Resolve::resolve_named`), and one that may not be asked for is declared by its spelling, as one
    /// that is gone is.
    pub fn of(snapshot: &Snapshot, node: NodeId, places: &dyn Resolve) -> Self {
        let mut folders = BTreeMap::new();
        for (declaration, resolved) in resolved_in(snapshot, places) {
            let spelling = Spelling::of(
                places.system(),
                resolved.as_ref().unwrap_or(&declaration.folder),
            );
            folders
                .entry(spelling.key().to_owned())
                .or_insert(declaration.project);
        }
        Self {
            node,
            folders,
            definitions: Definitions::of(snapshot),
        }
    }
}

/// The folders of this node that `snapshot` declares, each with its project, in the order in which they
/// count, and as `places` resolves it, or `None` for one that is gone or that may not be asked for.
fn resolved_in(
    snapshot: &Snapshot,
    places: &dyn Resolve,
) -> Vec<(project::Declaration, Option<Folder>)> {
    let roots = roots_of(snapshot);
    let declared = project::declarations(snapshot).into_iter();
    declared
        .filter(|declaration| declaration.node.is_none())
        .map(|declaration| {
            let resolved = resolution(snapshot, &roots, &declaration, places).resolved;
            (declaration, resolved)
        })
        .collect()
}

/// The folders of this node that the project files kept in the home list, each with the project of the first that does,
/// by the keys of their spellings on `places`. A session can write the file of its own checkout, so what that lists says
/// nothing here.
///
/// Whose a link on the way is does not count here (`hive_registry::file::Whose`). The person names the folder in a file of
/// their own, perhaps by a link that a repository holds, and the runs there are filed by the same question ([`Declared`]):
/// two answers would file work under a project and place it by the files of another. No checkout becomes a root by it.
fn listed_in(snapshot: &Snapshot, places: &dyn Resolve) -> BTreeMap<String, ProjectId> {
    let mut listed = BTreeMap::new();
    for file in snapshot.all::<project::ProjectKind>() {
        if !matches!(file.origin, Origin::Root(Root::Kept { .. })) {
            continue;
        }
        let Some(home) = root_of(&file.origin) else {
            continue;
        };
        for one in file.definition.workspaces.iter() {
            if one.node.is_some() {
                continue;
            }
            let resolved = places.resolve_named(&one.path, &home).resolved;
            let spelling = Spelling::of(places.system(), resolved.as_ref().unwrap_or(&one.path));
            let key = spelling.key().to_owned();
            listed.entry(key).or_insert(file.definition.id);
        }
    }
    listed
}

/// The checkouts of `snapshot` that lost their project file with their whole folder, as the person deletes a worktree,
/// asked for on `places`. The registry has them on, after a new start as well ([`kept`], A checkout whose folder is gone).
/// The folder above such a one still stands, so its drive is not away. One that gives no answer is not gone.
fn gone_in(snapshot: &Snapshot, places: &dyn Resolve) -> BTreeSet<PathBuf> {
    let is = |path: &Path, stands: links::Stands| {
        path.to_str()
            .is_some_and(|path| places.stands(path) == stands)
    };
    let files = snapshot.all::<project::ProjectKind>().into_iter();
    let whole: BTreeSet<&Path> = files
        .filter_map(|file| match &file.origin {
            Origin::Root(Root::Repository(path)) => Some(path.as_path()),
            _ => None,
        })
        .collect();
    let checkouts = snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(path) => Some(path),
        _ => None,
    });
    checkouts
        .filter(|path| !whole.contains(path.as_path()))
        .filter(|path| {
            let above = path.parent();
            is(path, links::Stands::Nothing)
                && above.is_some_and(|above| is(above, links::Stands::Folder))
        })
        .cloned()
        .collect()
}

/// The folder of the root from which a file comes, a checkout or the home, or `None` for a file that
/// Hive ships.
fn root_of(origin: &Origin) -> Option<Folder> {
    match origin {
        Origin::Root(
            Root::Repository(folder) | Root::Home(folder) | Root::Kept { home: folder, .. },
        ) => folder_of(folder),
        Origin::Shipped => None,
    }
}

/// A folder of this node as text, or `None` where it is none.
fn folder_of(folder: &Path) -> Option<Folder> {
    Folder::new(folder.to_str()?).ok()
}

/// The folders of the roots that hold a project file.
fn roots_of(snapshot: &Snapshot) -> Vec<Folder> {
    let files = snapshot.all::<project::ProjectKind>().into_iter();
    files.filter_map(|file| root_of(&file.origin)).collect()
}

/// What `places` says of the folder of `declaration`. A checkout is one of `roots`, which the registry reads
/// already. Any other folder is one that a project file names, so it is asked for beside that file.
fn resolution(
    snapshot: &Snapshot,
    roots: &[Folder],
    declaration: &project::Declaration,
    places: &dyn Resolve,
) -> Resolution {
    let folder = &declaration.folder;
    if roots.contains(folder) {
        return places.resolve(folder);
    }
    let files = named_in(snapshot, declaration).into_iter();
    let mut found = files.map(|file| places.resolve_named(folder, &file));
    let found = found.find(|found| found.resolved.is_some());
    found.unwrap_or_default()
}

/// The folders on the node `here` that `snapshot` declares for `project` (`Grounds::folders`).
fn folders_of(
    snapshot: &Snapshot,
    (project, here): (ProjectId, NodeId),
    places: &dyn Resolve,
) -> Vec<Place> {
    let roots = roots_of(snapshot);
    let mut folders: Vec<Place> = Vec::new();
    for declaration in project::declarations(snapshot) {
        if declaration.project != project || declaration.node.is_some() {
            continue;
        }
        let found = resolution(snapshot, &roots, &declaration, places);
        let resolved = found.resolved.is_some();
        let folder = found.resolved.unwrap_or(declaration.folder);
        let key = Spelling::of(places.system(), &folder).key().to_owned();
        if folders.iter().any(|one| one.key == key) {
            continue;
        }
        folders.push(Place {
            node: here,
            key,
            workspace: WorkspaceId::derived(here, folder.as_str()),
            folder,
            resolved,
            checkout: found.checkout,
            repository: found.repository,
        });
    }
    folders
}

/// The key of the folder that `snapshot` declares for `project` on the node `here` in the spelling whose id is
/// `named`, as it resolves (`Grounds::spelled`).
fn spelled_in(
    snapshot: &Snapshot,
    (project, here): (ProjectId, NodeId),
    named: WorkspaceId,
    places: &dyn Resolve,
) -> Option<String> {
    let mut declared = project::declarations(snapshot).into_iter();
    let declaration = declared.find(|one| {
        one.project == project && one.node.is_none() && one.folder.workspace(here) == named
    })?;
    let found = resolution(snapshot, &roots_of(snapshot), &declaration, places);
    let folder = found.resolved.unwrap_or(declaration.folder);
    Some(Spelling::of(places.system(), &folder).key().to_owned())
}

/// The folders of the roots whose project files name the folder of `declaration` for its project.
fn named_in(snapshot: &Snapshot, declaration: &project::Declaration) -> Vec<Folder> {
    let files = snapshot.all::<project::ProjectKind>().into_iter();
    files
        .filter(|file| {
            let mut named = file.definition.workspaces.iter();
            file.definition.id == declaration.project
                && named.any(|one| one.node.is_none() && one.path == declaration.folder)
        })
        .filter_map(|file| root_of(&file.origin))
        .collect()
}

/// The folder of a profile of the accounts file as `places` resolves it: the file of the home
/// `home` names it, below the person's folder `person` where it writes `~`, so it is asked for
/// beside these two alone (`Resolve::resolve_named`).
fn of_profile(
    places: &dyn Resolve,
    home: &Path,
    person: Option<&Path>,
    profile: &Folder,
) -> Option<Folder> {
    [Some(home), person]
        .into_iter()
        .flatten()
        .filter_map(folder_of)
        .find_map(|beside| places.resolve_named(profile, &beside).resolved)
}

impl Declarations for Declared {
    fn declared(&self, node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        if node != self.node {
            return None;
        }
        self.folders.get(folder.key()).copied()
    }

    /// The definitions that stood for a run of `project` in the snapshot of these declarations
    /// ([`Definitions::for_run_of`]), always. They come in the order of [`Definition`] and each
    /// once, as the check of `run.defined` asks: a list out of that order, or naming one definition
    /// twice, would make the core refuse the record, and the ingest would then refuse the whole
    /// batch that opens the run (`NotTaken::Event`).
    fn defined(&self, project: ProjectId) -> Option<run::Defined> {
        Some(self.definitions.for_run_of(project))
    }
}

/// The definitions of the four kinds of B11 in a snapshot, by where each file comes from, from
/// which the record of what defined a run is made (`run.defined`, the module doc).
#[derive(Clone, Debug, Default)]
pub struct Definitions {
    /// The files that Hive ships and those of the installation, which stand for every run.
    installation: Vec<Definition>,
    /// The files of the roots of each project, by the project that the project file of their root
    /// declares.
    projects: BTreeMap<ProjectId, Vec<Definition>>,
    /// The parent of each project of the tree that has one.
    parents: BTreeMap<ProjectId, ProjectId>,
}

impl Definitions {
    /// The files of the four kinds that `snapshot` holds with a version: a file that no longer loads
    /// with the version that it last loaded with, and no file that never loaded. A file of a root
    /// whose project file never loaded names no project, and is left out.
    pub fn of(snapshot: &Snapshot) -> Self {
        let origin = |from: &Origin| match from {
            Origin::Shipped => Some(DefinitionOrigin::Shipped {}),
            Origin::Root(Root::Home(_)) => Some(DefinitionOrigin::Installation {}),
            Origin::Root(_) => project::project_of(snapshot, from)
                .map(|project| DefinitionOrigin::Project { project }),
        };
        let mut files: Vec<(DefinitionOrigin, Definition)> = Vec::new();
        for one in snapshot.all::<project::ProjectKind>() {
            files.extend(origin(&one.origin).map(|origin| {
                let version = one.version.clone();
                (origin.clone(), Definition::Project { origin, version })
            }));
        }
        for one in snapshot.all::<router::RouterKind>() {
            files.extend(origin(&one.origin).map(|origin| {
                let version = one.version.clone();
                (origin.clone(), Definition::Router { origin, version })
            }));
        }
        for one in snapshot.all::<role::RoleKind>() {
            files.extend(origin(&one.origin).map(|origin| {
                let (role, version) = (one.definition.name.clone(), one.version.clone());
                (
                    origin.clone(),
                    Definition::Role {
                        origin,
                        role,
                        version,
                    },
                )
            }));
        }
        for one in snapshot.all::<prices::PricesKind>() {
            files.extend(origin(&one.origin).map(|origin| {
                let version = one.version.clone();
                (origin.clone(), Definition::Prices { origin, version })
            }));
        }
        let mut definitions = Self::default();
        for (origin, definition) in files {
            match origin {
                DefinitionOrigin::Project { project } => definitions
                    .projects
                    .entry(project)
                    .or_default()
                    .push(definition),
                DefinitionOrigin::Shipped {} | DefinitionOrigin::Installation {} => {
                    definitions.installation.push(definition);
                }
            }
        }
        for placed in project::tree(snapshot).projects {
            if let Some(parent) = placed.parent {
                definitions.parents.insert(placed.id, parent);
            }
        }
        definitions
    }

    /// The record of the definitions that stood for a run of `project`: those of Hive and of the
    /// installation, and those of the roots of the project and of each project above it in the
    /// tree. They are sorted in the order of [`Definition`] and each is given once, as the check of
    /// `run.defined` asks: the files are gathered by kind and by root, which is not that order, and
    /// two checkouts of one project whose files are alike give one definition twice.
    pub fn for_run_of(&self, project: ProjectId) -> run::Defined {
        let mut definitions = self.installation.clone();
        let mut above = Some(project);
        let mut met = BTreeSet::new();
        while let Some(at) = above.filter(|at| met.insert(*at)) {
            definitions.extend(self.projects.get(&at).into_iter().flatten().cloned());
            above = self.parents.get(&at).copied();
        }
        definitions.sort();
        definitions.dedup();
        run::Defined { definitions }
    }
}

/// The file system of the node as the declarations and the policies of a snapshot ask it, each folder once,
/// until all of them are asked for again (the module doc, Each folder is asked for once).
struct Once {
    places: Arc<dyn Resolve>,
    said: Mutex<Said>,
}

/// What the file system said of the folders that were asked for.
#[derive(Default)]
struct Said {
    /// How often all of them were asked for again.
    round: u64,
    folders: BTreeMap<Folder, Resolution>,
    /// Those that a file names, each with the folder beside which it was asked for.
    named: BTreeMap<(Folder, Folder), Resolution>,
    /// What stands at each path that was asked for as it is.
    stood: BTreeMap<String, links::Stands>,
}

impl Once {
    fn new(places: Arc<dyn Resolve>) -> Self {
        Self {
            places,
            said: Mutex::default(),
        }
    }

    /// What was said. No lock is held while the file system is asked, which may take long.
    fn said(&self) -> std::sync::MutexGuard<'_, Said> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What was said of `folder`, beside `beside` where a file names it, where it was asked for.
    fn known(&self, folder: &Folder, beside: Option<&Folder>) -> Option<Resolution> {
        let said = self.said();
        match beside {
            Some(beside) => (said.named).get(&(folder.clone(), beside.clone())).cloned(),
            None => said.folders.get(folder).cloned(),
        }
    }

    /// Takes what somebody else was told, where nobody asked yet.
    fn hears(&self, folder: &Folder, beside: Option<&Folder>, found: &Resolution) {
        let mut said = self.said();
        let new = || found.clone();
        match beside {
            Some(beside) => {
                let by = (folder.clone(), beside.clone());
                said.named.entry(by).or_insert_with(new);
            }
            None => {
                said.folders.entry(folder.clone()).or_insert_with(new);
            }
        }
    }

    /// What was said to stand at `path`, where it was asked.
    fn stood(&self, path: &str) -> Option<links::Stands> {
        self.said().stood.get(path).cloned()
    }

    /// The same of what stands at `path`.
    fn hears_what_stands(&self, path: &str, stood: &links::Stands) {
        let mut said = self.said();
        said.stood
            .entry(path.to_owned())
            .or_insert_with(|| stood.clone());
    }

    /// What `makes` makes with every folder asked for again. Whoever asks meanwhile is told what was said
    /// before, and from then on what was said now.
    fn again<T>(&self, makes: impl FnOnce(&dyn Resolve) -> T) -> T {
        let anew = Self::new(Arc::clone(&self.places));
        let made = makes(&anew);
        let now = std::mem::take(&mut *anew.said());
        let mut said = self.said();
        let round = said.round + 1;
        *said = Said { round, ..now };
        made
    }
}

impl Resolve for Once {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let known = self.known(folder, None);
        known.unwrap_or_else(|| {
            let found = self.places.resolve(folder);
            self.said().folders.insert(folder.clone(), found.clone());
            found
        })
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        self.places.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> links::Stands {
        self.stood(path).unwrap_or_else(|| {
            let found = self.places.stands(path);
            self.said().stood.insert(path.to_owned(), found.clone());
            found
        })
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        let known = self.known(folder, Some(beside));
        known.unwrap_or_else(|| {
            let found = self.places.resolve_named(folder, beside);
            let by = (folder.clone(), beside.clone());
            self.said().named.insert(by, found.clone());
            found
        })
    }
}

/// The registry of the home as the daemon keeps it: loaded at the start, scanned on the clock of
/// the daemon, and given the checkouts that sessions start in (the module doc).
pub struct Watching {
    registry: Arc<Mutex<Registry>>,
    ids: Home,
    clock: Arc<dyn Clock>,
    files: Arc<dyn Files>,
    places: Arc<dyn Resolve>,
    /// The same file system, as the declarations and the policies ask it.
    once: Arc<Once>,
    home: PathBuf,
    /// The person's folder, below which the accounts file names a folder by `~`.
    person: Option<PathBuf>,
    /// The worktrees that sessions started in since the load.
    known: Arc<Worktrees>,
    /// How many checkouts the registry was given since its load ([`Watching::checkouts`]).
    added: Arc<AtomicU64>,
    rounds: Arc<Rounds>,
    /// How many of them the last scan gave the hub.
    given: u64,
    /// Where the links in the place of kept checkouts led at the last scan ([`moves::Places::led`]).
    led: BTreeMap<PathBuf, PathBuf>,
    /// What the files declare of the standing rules, as the hub was given it last.
    standing: Mutex<Arc<Declares>>,
    /// The keeping of the checkouts over a restart ([`kept`]), where the daemon keeps them.
    keeping: Option<kept::Keeping>,
    /// The kept checkouts that the registry does not have yet.
    remembered: kept::Remembered,
    /// The folders of the log whose checkouts are asked for.
    recorded: Arc<Mutex<kept::Recorded>>,
    /// How many kept checkouts turned out to be gone since the last scan.
    gone: Arc<AtomicU64>,
    /// Since when each checkout is one.
    since: kept::Since,
    /// Whether the file that keeps the checkouts cannot be read.
    unread: Arc<AtomicBool>,
    /// Whether the home at the path is the daemon's still, which each write into it asks ([`kept`]).
    stands: crate::daemon::parts::Stands,
    /// Where the projects stood.
    moves: moves::Moves,
    /// The policies of the last snapshot that was asked for them.
    policied: Arc<Mutex<Option<Of<Policied>>>>,
    /// How many scans in a row found nothing since the folders that the home lists were asked for.
    quiet: u8,
    /// The checkouts that a link of a repository is on the way to, as they were said last.
    linked: kept::Linked,
}

/// At which scan of those that find nothing the folders are asked for that the home lists. On Windows 300 of them take
/// about a quarter of a second, and a scan comes each two seconds.
const LISTED_EVERY: u8 = 10;

impl Watching {
    /// Loads the registry over the home `home` at the time of `clock`, reading the files through
    /// `files` and resolving the folders that they declare on `places`, for the person whose
    /// folder is `person`.
    pub fn load(
        home: &Path,
        ids: Home,
        clock: Arc<dyn Clock>,
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        person: Option<PathBuf>,
    ) -> Self {
        let registry = Registry::new(kinds::every(), home);
        let mut registry = registry.of_the_person(person.clone());
        registry.load(files.as_ref(), clock.now());
        let registry = Arc::new(Mutex::new(registry));
        Self::over(registry, (home, ids), clock, files, places, person)
    }

    /// The same over a registry that is loaded.
    fn over(
        registry: Arc<Mutex<Registry>>,
        (home, ids): (&Path, Home),
        clock: Arc<dyn Clock>,
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
        person: Option<PathBuf>,
    ) -> Self {
        let whose = (registry.lock().unwrap_or_else(PoisonError::into_inner)).whose();
        let unread = Arc::new(AtomicBool::new(false));
        let remembered = kept::Remembered::default();
        let since = kept::Since::default();
        let moves = moves::Moves {
            registry: Arc::clone(&registry),
            files: Arc::clone(&files),
            clock: Arc::clone(&clock),
            home: home.to_owned(),
            person: person.clone(),
            whose,
            unfiled: ids.unfiled,
            unread: Arc::clone(&unread),
            held: Arc::default(),
            stands: crate::daemon::parts::stays(),
            remembered: Arc::clone(&remembered),
            since: Arc::clone(&since),
            scanning: Arc::default(),
            writing: Arc::default(),
        };
        Self {
            registry,
            ids,
            clock,
            files,
            once: Arc::new(Once::new(Arc::clone(&places))),
            places,
            home: home.to_owned(),
            person,
            known: Arc::default(),
            added: Arc::default(),
            rounds: Arc::default(),
            given: 0,
            led: BTreeMap::new(),
            standing: Mutex::default(),
            keeping: None,
            remembered,
            recorded: Arc::default(),
            gone: Arc::default(),
            since,
            unread,
            stands: crate::daemon::parts::stays(),
            moves,
            policied: Arc::default(),
            quiet: 0,
            linked: kept::Linked::default(),
        }
    }

    /// Writes into the home only while `stands` says that the one at the path is the daemon's still.
    pub fn while_stands(mut self, stands: crate::daemon::parts::Stands) -> Self {
        self.moves.stands = Arc::clone(&stands);
        self.stands = stands;
        self
    }

    /// Whose the links on the way to a checkout are, by the rule of the registry.
    pub fn whose(&self) -> Whose {
        self.registry().whose()
    }

    /// The registry, its lock taken. A scan or a checkout that panicked leaves the registry as
    /// it stood, which a snapshot never changes.
    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The snapshot that stands.
    fn current(&self) -> Arc<Snapshot> {
        self.registry().current()
    }

    /// What the files define now.
    pub fn defined(&self) -> Defined {
        self.defined_by(&self.current())
    }

    /// What `snapshot` defines, which the hub is given, with every folder asked for again.
    fn defined_by(&self, snapshot: &Arc<Snapshot>) -> Defined {
        let person = self.person.as_deref();
        let defined =
            (self.once).again(|places| Defined::of(snapshot, self.ids, &self.home, places, person));
        *self.standing.lock().unwrap_or_else(PoisonError::into_inner) =
            Arc::clone(&defined.standing);
        // The policies are made here as well: the first that asks for them is a hook, and somebody waits for that.
        let _ = self.holds().held(snapshot, Arc::default(), None);
        defined
    }

    /// Has the registry read the checkout of each of `folders`, the confirmed folders that do not load
    /// (`inbox/confirmed.rs`), where one stands there. The next [`Watching::scan`] gives what they
    /// declare.
    ///
    /// A session can put a link to another machine in the place of a folder that was confirmed. So the way
    /// to it is walked first, one name at a time (`inbox/place.rs`), and the files are asked for the folder
    /// to which that leads, never for the path itself. A pull can put a link of the repository there, and one that
    /// does not load is asked for again at each scan, so nobody asks behind such a link
    /// ([`moves::Moves::reaches`]).
    pub fn read_folders(&self, folders: &[PathBuf]) {
        let checkouts = self.checkouts(self.person.clone());
        let system = self.places.system();
        let is_followed = |folder: &&PathBuf| {
            folder_of(folder).is_some_and(|folder| self.moves.reaches(system, &folder, &folder))
        };
        for folder in folders.iter().filter(is_followed) {
            let real = place::real(self.places.as_ref(), folder);
            if let Some(real) = real.and_then(|real| Folder::new(real.to_str()?).ok()) {
                checkouts.below(&real);
            }
        }
    }

    /// What the files declare of the standing rules where that is something else than the hub was
    /// given, though no file changed: a folder that a file names came, went or leads elsewhere now.
    pub fn look(&self) -> Option<Arc<Declares>> {
        let now = Declares::of(&self.current(), self.ids.unfiled, self.places.as_ref());
        let mut given = self.standing.lock().unwrap_or_else(PoisonError::into_inner);
        (**given != now).then(|| {
            *given = Arc::new(now);
            Arc::clone(&given)
        })
    }

    /// What the daemon says of the files as they stand, at the start: their problems and the profiles
    /// of the accounts file that have no key, where there are any, and nothing where there are none.
    pub fn said(&self) -> Option<String> {
        let snapshot = self.current();
        let lines: Vec<String> = [problems_line(&snapshot), self.keyless(&snapshot)]
            .into_iter()
            .flatten()
            .collect();
        (!lines.is_empty()).then(|| lines.join("; "))
    }

    /// What the daemon says of the profiles that have no key ([`keyless_line`]).
    fn keyless(&self, snapshot: &Snapshot) -> Option<String> {
        let person = self.person.as_deref();
        keyless_line(snapshot, &self.home, self.places.as_ref(), person)
    }

    /// The checkouts that sessions start in, which the hub asks before it files a run (the module
    /// doc, A checkout that a session starts in), for the person whose folder is `person`, which
    /// is no checkout.
    pub fn checkouts(&self, person: Option<PathBuf>) -> Arc<dyn Checkouts> {
        Arc::new(ByDisk {
            of: self.adds(person),
            files: Arc::clone(&self.files),
            places: Arc::clone(&self.places),
        })
    }

    /// The same for the writer of the log, which goes by what `picture` knows and asks no disk (`defined/below.rs`). The
    /// readers of the picture make the searches from here on.
    pub fn checkouts_by(&self, person: Option<PathBuf>, picture: &Picture) -> Arc<dyn Checkouts> {
        let of = self.adds(person.clone());
        picture.searches_by(Arc::new(of.looks.clone()));
        Arc::new(Below {
            of,
            picture: picture.clone(),
            last: Mutex::default(),
            rounds: Arc::clone(&self.rounds),
            back: Mutex::default(),
            grounds: self.of_places(person),
        })
    }

    fn adds(&self, person: Option<PathBuf>) -> Adds {
        Adds {
            looks: Looks {
                registry: Arc::clone(&self.registry),
                holds: self.holds(),
                home: self.home.clone(),
                person,
            },
            added: Arc::clone(&self.added),
            node: self.ids.node,
            clock: Arc::clone(&self.clock),
            declared: Mutex::default(),
        }
    }

    /// What each of those that place work gets its policies from.
    fn holds(&self) -> Holds {
        Holds {
            unfiled: self.ids.unfiled,
            places: Arc::clone(&self.once),
            remembered: Arc::clone(&self.remembered),
            since: Arc::clone(&self.since),
            moves: self.moves.clone(),
            policied: Arc::clone(&self.policied),
        }
    }

    /// The files that a worker of a session is placed by, for the place of the session, with the person
    /// of [`Watching::checkouts`].
    pub fn grounds(&self, person: Option<PathBuf>) -> Arc<dyn Grounds> {
        Arc::new(self.of_places(person))
    }

    fn of_places(&self, person: Option<PathBuf>) -> OfPlaces {
        let managed = managed_settings(System::here(), &|name| std::env::var_os(name));
        OfPlaces {
            registry: Arc::clone(&self.registry),
            known: Arc::clone(&self.known),
            added: Arc::clone(&self.added),
            files: Arc::clone(&self.files),
            places: Arc::clone(&self.places),
            clock: Arc::clone(&self.clock),
            holds: self.holds(),
            home: self.home.clone(),
            person,
            managed: managed
                .iter()
                .filter_map(|file| Some(file.parent()?.to_owned()))
                .collect(),
        }
    }

    /// What the files say at any time, for whoever starts a session by them.
    pub fn files(&self) -> OfFiles {
        OfFiles {
            registry: Arc::clone(&self.registry),
            holds: self.holds(),
            away: kept::away(&self.remembered),
            ids: self.ids,
            home: self.home.clone(),
            person: self.person.clone(),
        }
    }

    /// How long until the next scan is due by the clock: nothing where it is due, and never more
    /// than the interval of the scans, so that a clock moved back holds no scan back.
    pub fn due_in(&self) -> std::time::Duration {
        let (next, now) = (self.registry().next_scan(), self.clock.now());
        let millis = u64::try_from(next.unix_millis().saturating_sub(now.unix_millis()))
            .unwrap_or(0)
            .min(SCAN_EVERY_MS);
        std::time::Duration::from_millis(millis)
    }

    /// Scans every root at the time of the clock, in the two phases of the registry (the module
    /// doc, The scan). What the files define where anything changed, or where a checkout was added
    /// since the scan before, with what the daemon says of it, and `None` where neither came. What
    /// the files define is that of the snapshot that stands once the checkouts are counted, so that
    /// a checkout added just after the scan is in what the hub takes where it is counted. The first
    /// scan fills the kept checkouts where the home kept none, and each keeps those that stand ([`kept`]).
    pub fn scan(&mut self) -> Option<(Defined, String)> {
        self.scan_and_ask().0
    }

    /// The scan, and what closes once each kept checkout that it asks for on threads of their own gave an
    /// answer.
    fn scan_and_ask(&mut self) -> (Option<(Defined, String)>, mpsc::Receiver<()>) {
        let scan = self.rounds.begins();
        let filled = self.fill();
        // The places of what stands are kept before a file is read again.
        self.moves.see(&self.current());
        let files = Arc::clone(&self.moves.files);
        // Each way is walked once in a scan, for the daemon and for the registry.
        let ways = hive_registry::file::Ways::new(files.as_ref());
        let linked = self.note_the_gone(&ways);
        let filled = [filled, self.gone(), self.behind_links(linked)];
        let filled = filled.into_iter().flatten();
        let (changed, _) = self.moves.scan(&ways);
        self.moves.see(&self.current());
        self.keep();
        let looks = self.ask_for_the_kept();
        let links = self.links_changed();
        let turned = (changed.is_none()).then(|| self.turned(links));
        let turned = turned.flatten();
        let news = filled.chain(self.moves.news()).chain(turned).collect();
        let changed = self.changed(changed, news);
        scan.ends();
        (changed, looks)
    }

    /// The scans of these files, for whoever runs them when somebody waits for one.
    pub fn rounds(&self) -> Arc<Rounds> {
        Arc::clone(&self.rounds)
    }

    /// What is said where a folder that says which files hold work is another than it was, though no file changed: one
    /// that the home lists for a project leads elsewhere, that of a checkout without its project file went or came, or a
    /// link in the place of a checkout did, of which `links` says it.
    fn turned(&mut self, links: Option<&str>) -> Option<String> {
        self.quiet += 1;
        let is_due = self.quiet >= LISTED_EVERY;
        if is_due {
            self.quiet = 0;
        }
        let snapshot = self.current();
        let (now, before): (&dyn Resolve, &dyn Resolve) =
            (self.places.as_ref(), self.once.as_ref());
        if is_due && listed_in(&snapshot, now) != listed_in(&snapshot, before) {
            Some("hive daemon: a folder that a project file of the home lists leads elsewhere now, and the work there goes by that".to_owned())
        } else if gone_in(&snapshot, now) != gone_in(&snapshot, before) {
            Some("hive daemon: the folder of a checkout without its project file went or came, and the work there goes by that".to_owned())
        } else {
            links.map(|links| {
                format!("hive daemon: {links}, and the work of a project there goes by that")
            })
        }
    }

    /// What is said of the links of the person in the places of kept checkouts, where they are others than at the scan
    /// before, or than the home kept them before the first. A home of an older build kept none.
    fn links_changed(&mut self) -> Option<&'static str> {
        let led = self.moves.places().led.clone();
        let before = std::mem::replace(&mut self.led, led.clone());
        let is_turned =
            |(one, to): (&PathBuf, &PathBuf)| before.get(one).is_some_and(|was| was != to);
        if led.iter().any(is_turned) {
            Some("a link in the place of a checkout leads elsewhere now")
        } else {
            (led != before).then_some(
                "it is known now where a link in the place of a checkout leads, or that none is there any more",
            )
        }
    }

    /// What the hub is given after a scan that found `changed`, with `news` of what came besides, or `None`
    /// where nothing is new.
    fn changed(
        &mut self,
        changed: Option<Changed>,
        news: Vec<String>,
    ) -> Option<(Defined, String)> {
        let added = self.added.load(Ordering::SeqCst);
        let checkouts = added.saturating_sub(self.given);
        self.given = added;
        let mut line = match changed {
            Some(changed) => {
                let files = changed.files.len();
                format!(
                    "hive daemon: the definition files changed ({files} of them), and each run that starts from now on takes them"
                )
            }
            None if checkouts > 0 => format!(
                "hive daemon: {checkouts} checkouts with definition files came, which the registry reads from now on"
            ),
            None if !news.is_empty() => String::new(),
            None => return None,
        };
        for news in news {
            line = if line.is_empty() {
                news
            } else {
                format!("{line}; {news}")
            };
        }
        self.quiet = 0;
        let snapshot = self.current();
        if let Some(problems) = problems_line(&snapshot) {
            line = format!("{line}; {problems}");
        }
        if let Some(keyless) = self.keyless(&snapshot) {
            line = format!("{line}; {keyless}");
        }
        Some((self.defined_by(&snapshot), line))
    }
}

/// What the definition files say, for whoever starts a session by them (`launching/first.rs`), over the
/// registry of a [`Watching`]. Its folders are resolved as those of the declarations are, each asked for once
/// (the module doc, Each folder is asked for once).
#[derive(Clone)]
pub struct OfFiles {
    registry: Arc<Mutex<Registry>>,
    holds: Holds,
    /// The kept checkouts that had given no answer before any snapshot of these files was asked for. One that answers
    /// later is here still, and a root of the snapshots after that.
    away: Arc<BTreeMap<PathBuf, kept::Away>>,
    ids: Home,
    home: PathBuf,
    person: Option<PathBuf>,
}

/// The clock of a command line, which reads none: each time that it gives is the first one.
struct Still;

impl Clock for Still {
    fn now(&self) -> Timestamp {
        kept::ever()
    }
}

/// A folder of this node in which a project works, as the file system resolves it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ProjectFolder {
    /// The project.
    pub project: ProjectId,
    /// The id of the workspace, which is that of the folder as it resolves: the harness reports the folder
    /// of a session so.
    pub workspace: WorkspaceId,
    /// The folder.
    pub folder: Folder,
}

/// The folder at `path` as the file system of this node resolves it, or `None` where none is there: the folder
/// that a command line names is told by the same look as the one that a file names.
pub fn folder_there(path: &Path) -> Option<Folder> {
    let folder = Folder::new(path.to_str()?).ok()?;
    FoldersOnDisk.resolve(&folder).resolved
}

impl OfFiles {
    /// What the files of the home `home` say now, read once through `files`, for the person whose folder is
    /// `person`: a command line asks the same files as the daemon, by the same code. It reads no clock, since
    /// the time of a load counts for the scans after it alone.
    pub fn read(home: &Path, ids: Home, files: &dyn Files, person: Option<PathBuf>) -> Self {
        let registry = Registry::new(kinds::every(), home);
        let mut registry = registry.of_the_person(person.clone());
        registry.load(files, Timestamp::MIN);
        Self::watched(Arc::new(Mutex::new(registry)), (home, ids), person).files()
    }

    /// The files of a registry that is loaded, as a command line has them.
    fn watched(
        registry: Arc<Mutex<Registry>>,
        of: (&Path, Home),
        person: Option<PathBuf>,
    ) -> Watching {
        let (clock, files) = (Arc::new(Still), Arc::new(FilesOnDisk));
        Watching::over(registry, of, clock, files, Arc::new(FoldersOnDisk), person)
    }

    /// These files, those of the checkouts that the home keeps, and those of the checkout that holds `folder`,
    /// where one does: the daemon has the kept ones since its start ([`kept`]), and reads that one too once a session
    /// started there (the module doc, A checkout that a session starts in). So these files say of a launch what the
    /// daemon does with it, but where a file does not load that did as the daemon read it last: it counts there as
    /// it loaded then, and nobody but that daemon knows how.
    #[must_use]
    pub fn with_the_checkout_of(self, folder: &Folder, files: &dyn Files) -> Self {
        self.with_the_kept(kept::WITHIN).with_that_of(folder, files)
    }

    /// These files and those of the checkouts that the home keeps. One that gave no answer after `within` is away.
    fn with_the_kept(self, within: std::time::Duration) -> Self {
        let of = (self.home.as_path(), self.ids);
        let mut watching = Self::watched(self.registry, of, self.person);
        watching.recall(within);
        watching.files()
    }

    /// These files and those of the checkout that holds `folder`, where one does.
    fn with_that_of(self, folder: &Folder, files: &dyn Files) -> Self {
        let Ok(canonical) = files.canonical(Path::new(folder.as_str())) else {
            return self;
        };
        let person = self.person.as_deref();
        let checkouts = checkouts_at(files, &canonical, &self.home, person);
        if !checkouts.is_empty() {
            let by = (files, self.holds.places.as_ref() as &dyn Resolve);
            let mains = mains_at(by, &canonical, &self.home, person);
            for checkout in mains.iter().chain(&checkouts) {
                Registry::add_repository_shared(&self.registry, checkout, files);
            }
        }
        self
    }

    /// The policy that the files of `snapshot` give a request of a project for a session in `folder`, at the
    /// newest prices, or why it would wait.
    pub fn policy(&self, snapshot: &Arc<Snapshot>, request: &Request, folder: &Folder) -> OfRoutes {
        let held = self.holds.held(snapshot, Arc::clone(&self.away), None);
        held.by(request, Timestamp::MAX, Some(folder))
    }

    /// The snapshot that stands.
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.registry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .current()
    }

    /// The node of the home.
    pub fn node(&self) -> NodeId {
        self.ids.node
    }

    /// The home.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The person's folder.
    pub fn person(&self) -> Option<&Path> {
        self.person.as_deref()
    }

    /// The folders of this node that `snapshot` declares, each once: that of the first file that names it, as
    /// a run in it is filed. One that does not resolve is none.
    pub fn folders(&self, snapshot: &Snapshot) -> Vec<ProjectFolder> {
        let mut folders: Vec<ProjectFolder> = Vec::new();
        for (declaration, resolved) in resolved_in(snapshot, self.holds.places.as_ref()) {
            let Some(folder) = resolved else { continue };
            let workspace = folder.workspace(self.ids.node);
            if folders.iter().all(|one| one.workspace != workspace) {
                folders.push(ProjectFolder {
                    project: declaration.project,
                    workspace,
                    folder,
                });
            }
        }
        folders
    }

    /// The folders that the project files of `snapshot` name on this node, each with its project and as its file spells it. Nothing
    /// is asked of the disk.
    pub fn named(&self, snapshot: &Snapshot) -> Vec<(ProjectId, Folder)> {
        folders_named(snapshot)
    }

    /// The folder of a profile of the accounts file as it resolves.
    pub fn profile(&self, profile: &accounts::ConfigDir) -> Option<Folder> {
        let folder = profile.folder(self.person())?;
        of_profile(
            self.holds.places.as_ref(),
            &self.home,
            self.person(),
            &folder,
        )
    }

    /// What the accounts file of these says of the launches on this node.
    pub fn of_accounts(&self) -> OfFile {
        OfFile::read(&self.snapshot(), &harness(), self.person(), &|profile| {
            of_profile(
                self.holds.places.as_ref(),
                &self.home,
                self.person(),
                profile,
            )
        })
    }

    /// The definitions that stand in `snapshot` for a run of `project`.
    pub fn defined(&self, snapshot: &Snapshot, project: ProjectId) -> run::Defined {
        Definitions::of(snapshot).for_run_of(project)
    }
}

/// [`OfFiles::named`].
fn folders_named(snapshot: &Snapshot) -> Vec<(ProjectId, Folder)> {
    let declared = project::declarations(snapshot).into_iter();
    let here = declared.filter(|one| one.node.is_none());
    here.map(|one| (one.project, one.folder)).collect()
}

/// The path of a project in the tree of the files, its names joined by `/`, as the person names it, or
/// `None` where no file that loads declares it.
pub fn path_of(snapshot: &Snapshot, project: ProjectId) -> Option<String> {
    let files = snapshot.all::<project::ProjectKind>().into_iter();
    let mut files = files.map(|one| &one.definition);
    let known = files.find(|one| one.id == project)?;
    let names: Vec<&str> = (known.path.names().iter())
        .map(|name| name.as_str())
        .collect();
    Some(names.join("/"))
}

/// The checkout that holds the folder `canonical`, last, behind those above it whose files count for it, or
/// none where no checkout holds it.
fn checkouts_at(
    files: &dyn Files,
    canonical: &Path,
    home: &Path,
    person: Option<&Path>,
) -> Vec<PathBuf> {
    let Some(checkout) = repository_of(files, canonical, home, person) else {
        return Vec::new();
    };
    let mut checkouts = place_files::above_a_checkout(files, Not { home, person }, &checkout);
    checkouts.push(checkout);
    checkouts
}

/// The folders with a project file in the main checkouts of the worktree that holds the folder `canonical`, as git
/// names them on `places`, to be added before the worktree (`placing/files.rs`, `mains_above`). They are asked for
/// beside that folder, the home and the person's folder alone.
fn mains_at(
    (files, places): (&dyn Files, &dyn Resolve),
    canonical: &Path,
    home: &Path,
    person: Option<&Path>,
) -> Vec<PathBuf> {
    let Some(found) = folder_of(canonical).map(|of| places.resolve(&of)) else {
        return Vec::new();
    };
    let whose = hive_registry::file::Whose::at_home(home, person.map(Path::to_owned));
    let beside = (whose, [canonical].into_iter().chain(person));
    let near = Near::new((files, places), None, beside, [home]);
    let by_git = (found.checkout.as_ref(), found.repository.as_ref());
    place_files::mains_above(&near, Not { home, person }, canonical, by_git)
}

/// The folders that the files name, as whoever makes something of a snapshot asks for them ([`Of`]).
trait Named: Resolve {
    /// How long what was made of what it said is kept.
    fn lasts(&self) -> Lasts {
        Lasts::Always
    }

    /// Whether `silence` lasts still.
    fn is_still(&self, _: &Silence) -> bool {
        false
    }
}

impl Named for Once {}

/// How long what was made of a snapshot is kept, beside that and its round.
enum Lasts {
    NotAtAll,
    Always,
    /// As long as nothing of what gave no answer gives one.
    While(Silence),
}

/// What was made of a snapshot, once for it and for the round in which its folders were asked for.
struct Of<T: ?Sized> {
    snapshot: Arc<Snapshot>,
    round: u64,
    /// Where the projects stood, for what is made of that as well.
    stood: Option<Arc<moves::Places>>,
    /// What gave no answer meanwhile, where something did.
    silence: Option<Silence>,
    made: Arc<T>,
}

impl<T: ?Sized> Of<T> {
    /// What `kept` holds of a snapshot, and of where the projects stood where that is given, made anew by
    /// `makes` where it is of another one, or of another round of `once`.
    fn made(
        kept: &Mutex<Option<Self>>,
        of: (Arc<Snapshot>, Option<Arc<moves::Places>>),
        once: &Once,
        makes: impl FnOnce(&Arc<Snapshot>) -> Arc<T>,
    ) -> Arc<T> {
        Self::made_by(kept, of, (once, once), makes)
    }

    /// The same, where `makes` asks `named` for the folders. No lock is held meanwhile, as it may ask the disk: a worker that is
    /// placed waits for that, and the writer of the log for no disk.
    fn made_by(
        kept: &Mutex<Option<Self>>,
        (snapshot, stood): (Arc<Snapshot>, Option<Arc<moves::Places>>),
        (once, named): (&Once, &dyn Named),
        makes: impl FnOnce(&Arc<Snapshot>) -> Arc<T>,
    ) -> Arc<T> {
        // Read first: what is made while a scan asks again is made anew at the next question.
        let round = once.said().round;
        if let Some(made) = Self::kept(kept, (&snapshot, stood.as_ref()), (once, named)) {
            return made;
        }
        let made = makes(&snapshot);
        let silence = match named.lasts() {
            Lasts::NotAtAll => return made,
            Lasts::Always => None,
            Lasts::While(silence) => Some(silence),
        };
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(Self {
            snapshot,
            round,
            stood,
            silence,
            made: Arc::clone(&made),
        });
        made
    }

    /// What `kept` holds of this snapshot and these places, in the round of now, where what gave no answer to `named` gives none
    /// still.
    fn kept(
        kept: &Mutex<Option<Self>>,
        (snapshot, stood): (&Arc<Snapshot>, Option<&Arc<moves::Places>>),
        (once, named): (&Once, &dyn Named),
    ) -> Option<Arc<T>> {
        let round = once.said().round;
        let kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        let of = kept.as_ref()?;
        let is_of_it = Arc::ptr_eq(&of.snapshot, snapshot)
            && of.round == round
            && of.stood.as_ref().map(Arc::as_ptr) == stood.map(Arc::as_ptr)
            && of.silence.as_ref().is_none_or(|of| named.is_still(of));
        is_of_it.then(|| Arc::clone(&of.made))
    }
}

/// [`Grounds`] over the registry of the daemon, which gets the checkouts of a place as [`Below`] gives
/// it one, and over the files of its machine. The log names the place, so its files are asked for beside it
/// and beside the person's own folders alone ([`Near`]).
#[derive(Clone)]
struct OfPlaces {
    registry: Arc<Mutex<Registry>>,
    known: Arc<Worktrees>,
    added: Arc<AtomicU64>,
    files: Arc<dyn Files>,
    places: Arc<dyn Resolve>,
    clock: Arc<dyn Clock>,
    holds: Holds,
    home: PathBuf,
    person: Option<PathBuf>,
    /// The folders in which an organisation keeps the settings of the harness on this node.
    managed: Vec<PathBuf>,
}

impl OfPlaces {
    /// The files that are asked for on the word of `place`, for a session whose configuration folder is
    /// `config`.
    fn near<'a>(&'a self, place: Option<&Place>, config: Option<&Path>) -> Near<'a> {
        let managed = self.managed.iter().map(PathBuf::as_path);
        let theirs = [Some(self.home.as_path()), config].into_iter().flatten();
        let whose = hive_registry::file::Whose::at_home(&self.home, self.person.clone());
        let by = (self.files.as_ref(), self.places.as_ref());
        let beside = (whose, self.person.as_deref());
        Near::new(by, place, beside, theirs.chain(managed))
    }
}

impl Grounds for OfPlaces {
    fn stands(&self, place: Option<&Place>) -> Stands {
        let not = Not {
            home: &self.home,
            person: self.person.as_deref(),
        };
        // Counted once the snapshot that stands holds it, as in `Below::below`.
        let mut is_new = false;
        let mut added = || {
            is_new = true;
            self.added.fetch_add(1, Ordering::SeqCst);
        };
        if place.is_some() {
            for heard in self.known.heard() {
                let by_git = (heard.checkout.as_ref(), heard.repository.as_ref());
                (self.known).learn(&self.near(Some(&heard), None), by_git.0, by_git.1);
            }
        }
        let (near, holds) = (self.near(place, None), &self.holds);
        // A kept checkout that the registry was not given yet is one of the place, as for a session (`Below::below`),
        // also where it lost its project file. It comes behind its main checkouts, as there.
        let kept = place.and_then(|place| {
            let at = near.canonical(Path::new(place.folder.as_str())).ok()?;
            let kept = kept::nearest(&holds.remembered, &at)?;
            let by_git = (place.checkout.as_ref(), place.repository.as_ref());
            let mut behind = place_files::mains_above(&near, not, &at, by_git);
            behind.push(kept);
            Some(behind)
        });
        for one in kept.into_iter().flatten() {
            if Registry::add_repository_shared(&self.registry, &one, &near).new {
                added();
            }
        }
        let of = (place, self.known.as_ref());
        let away = kept::away(&holds.remembered);
        let folder = place.map(|place| place.folder.clone());
        let door = |snapshot: &Arc<Snapshot>| -> Arc<dyn Door> {
            Arc::new(holds.held(snapshot, Arc::clone(&away), folder.clone()))
        };
        let mut stands = place_files::stands(&self.registry, &near, not, of, &mut added, &door);
        let (since, now) = (&holds.since, self.clock.now());
        if is_new {
            kept::came_unnamed(since, &holds.remembered, now, &stands.snapshot);
        }
        // One that is gone and is no root since a link stood in its place holds what is there as well.
        if stands.is_nowhere
            && let Some(folder) = &folder
        {
            let displaced = kept::displaced(since, &away, |_| false);
            let system = self.places.system();
            let above = Spelling::of(system, folder).ancestors();
            let is_above = |one: &Path| {
                let one = folder_of(one).map(|one| Spelling::of(system, &one));
                one.is_some_and(|one| above.iter().any(|above| above.key() == one.key()))
            };
            stands.is_nowhere = !displaced.iter().any(|(one, _)| is_above(one));
        }
        for near in &mut stands.roots {
            if let Origin::Root(Root::Repository(root)) = &near.root {
                // One that nobody noted yet came in this moment.
                near.since = Some(kept::noted(since, root).unwrap_or(now));
            }
        }
        stands
    }

    fn unread(&self) -> Vec<(ProjectId, String)> {
        let away = kept::away(&self.holds.remembered);
        kept::unread(&away, &self.holds.moves.places().declared)
    }

    fn types(&self, place: Option<&Place>, config: Option<&Path>) -> Types {
        types::of(&self.near(place, config), place, config, &self.managed)
    }

    fn folders(&self, project: ProjectId, here: NodeId) -> Vec<Place> {
        let registry = self.registry.lock();
        let snapshot = registry.unwrap_or_else(PoisonError::into_inner).current();
        folders_of(&snapshot, (project, here), self.places.as_ref())
    }

    fn spelled(
        &self,
        (project, here): (ProjectId, NodeId),
        named: WorkspaceId,
        log: Option<&dyn Reader>,
    ) -> Option<String> {
        let places = self.places.as_ref();
        let by_a_file = {
            let registry = self.registry.lock();
            let snapshot = registry.unwrap_or_else(PoisonError::into_inner).current();
            spelled_in(&snapshot, (project, here), named, places)
        };
        by_a_file.or_else(|| Some(self.led((named, here), log?)?.1))
    }

    fn led(
        &self,
        (named, here): (WorkspaceId, NodeId),
        log: &dyn Reader,
    ) -> Option<(Folder, String)> {
        let (files, places) = (self.files.as_ref(), self.places.as_ref());
        let folder = kept::led(log, (named, here), (files, self.home.as_path()), places)?;
        let key = Spelling::of(places.system(), &folder).key().to_owned();
        Some((folder, key))
    }

    fn met(&self, place: &Place) {
        self.known.hears(place);
    }
}

/// What the daemon says of the problems of a snapshot, or `None` where it has none. It names how
/// many there are, and never what a file holds. It says what becomes of a file that does not load: its last
/// good definition stays, and at the start, or in a file that is new, there is none.
fn problems_line(snapshot: &Snapshot) -> Option<String> {
    match snapshot.problems().len() {
        0 => None,
        problems => Some(format!(
            "hive daemon: the definition files have {problems} problems, which hive check names; a file that no longer loads keeps its last good definition, and one that never loaded does not hold"
        )),
    }
}

/// What the daemon says of the profiles of the accounts file that have no key on the node of the
/// home, their folders resolved on `places` below the person's folder `person`
/// (`accounts::keys`), or `None` where every profile has one. It names how many there are, and
/// never a folder.
fn keyless_line(
    snapshot: &Snapshot,
    home: &Path,
    places: &dyn Resolve,
    person: Option<&Path>,
) -> Option<String> {
    let keyless = accounts::of(snapshot).map_or(0, |file| {
        file.listed
            .iter()
            .flat_map(|listed| &listed.profiles)
            .filter(|profile| {
                profile
                    .config_dir
                    .folder(person)
                    .and_then(|folder| of_profile(places, home, person, &folder))
                    .is_none()
            })
            .count()
    });
    match keyless {
        0 => None,
        keyless => Some(format!(
            "hive daemon: {keyless} profiles of the accounts file have no key, as their folder does not resolve on this node, or lies on another share or machine than the accounts file, or the person's folder is not known, so the readings of their status lines reach no account"
        )),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::SimulatedClock;
    use hive_core::id::{PersonId, RANDOM_BYTES};
    use hive_core::place::Folder;
    use hive_core::time::{Duration, Timestamp};
    use hive_orch::inbox::rules::Reach;
    use hive_registry::file::{Disk as FilesOnDisk, Standing};
    use hive_registry::problem::Severity;
    use hive_registry::version::VERIFY_EVERY;
    use hive_store::ingest::places::Disk;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;
    use crate::daemon::hub::testing::Noted;
    use crate::daemon::placing::world::{link_to_folder, unlink};

    /// The first time of the tests.
    fn start() -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000).expect("a time")
    }

    /// The ids of the home of a test.
    fn ids() -> Home {
        Home {
            node: NodeId::new(start(), [0x11; RANDOM_BYTES]),
            person: PersonId::new(start(), [0x12; RANDOM_BYTES]),
            unfiled: ProjectId::new(start(), [0x13; RANDOM_BYTES]),
        }
    }

    /// The id of a project of the tests, by its number.
    fn project_id(n: u8) -> String {
        format!("019af463-8f9b-700{n}-8203-040506070809")
    }

    /// Writes the file `path`, its folders made, below `folder`.
    fn write(folder: &Path, path: &str, text: &str) {
        let file = path
            .split('/')
            .fold(folder.to_owned(), |file, name| file.join(name));
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("the folders of a file of a test");
        }
        std::fs::write(&file, text).expect("a file of a test");
    }

    /// A project kept in the home under `name`, with its id `n` and a workspace in `folder`.
    fn keep_project(home: &Path, name: &str, n: u8, folder: &Path) {
        write(
            home,
            &format!("projects/{name}/project.toml"),
            &format!(
                "id = \"{}\"\n\n[[workspace]]\npath = {}\n",
                project_id(n),
                toml_text(folder)
            ),
        );
    }

    /// A folder as a TOML string.
    fn toml_text(folder: &Path) -> String {
        format!("'{}'", folder.display())
    }

    /// The registry of the home of a test, on its disk and on the simulated clock.
    fn watching(home: &Path, clock: &Arc<SimulatedClock>) -> Watching {
        Watching::load(
            home,
            ids(),
            Arc::clone(clock) as Arc<dyn Clock>,
            Arc::new(FilesOnDisk),
            Arc::new(Disk),
            None,
        )
    }

    /// The folder `folder` spelled on this node.
    fn spelled(folder: &Path) -> Spelling {
        let folder = Folder::new(folder.display().to_string()).expect("a folder");
        let resolved = Disk.resolve(&folder).resolved;
        Spelling::of(Disk.system(), resolved.as_ref().unwrap_or(&folder))
    }

    /// The names of the projects of the tree of a world.
    fn names(world: &World) -> Vec<String> {
        world
            .projects
            .last()
            .map(|(_, tree)| {
                tree.iter()
                    .map(|project| project.name.as_str().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn the_registry_of_the_home_gives_its_projects_after_the_unfiled_one_its_prices_and_windows() {
        let home = TestHome::new("defined").expect("a home of the test");
        let work = home.folder().join("work");
        std::fs::create_dir_all(&work).expect("the folder of the work");
        keep_project(home.folder(), "shop", 1, &work);
        let clock = Arc::new(SimulatedClock::new(start()));
        let watching = watching(home.folder(), &clock);
        assert_eq!(
            watching.said(),
            None,
            "the files of the test have no problem"
        );
        let defined = watching.defined();
        assert_eq!(names(&defined.world), ["unfiled", "shop"]);
        assert_eq!(
            defined.world.projects[0].1[0],
            unfiled(ids().unfiled),
            "the project for unfiled work is the home's own"
        );
        let shipped = prices::of(&watching.current()).expect("the shipped table loads");
        assert_eq!(
            defined.prices,
            Some(shipped.table),
            "the shipped table prices"
        );
        assert!(
            !shipped.windows.is_empty() && defined.world.windows.len() == shipped.windows.len(),
            "the shipped table names the windows of its models, and each is the window of a model"
        );
        for (model, window) in &defined.world.windows {
            assert_eq!(
                shipped.windows.get(model.reported().as_ref()),
                Some(window),
                "the window of {model:?}"
            );
        }
        assert_eq!(
            defined.world.online_after,
            first_world().online_after,
            "no file names how long a node counts as online"
        );
    }

    /// A confirmed folder is read though no session started in it, and a folder that a file names is
    /// looked at again though no file changed.
    #[test]
    fn a_folder_is_read_as_it_is_named_and_looked_at_again_where_no_file_changed() {
        let home = TestHome::new("folders").expect("a home of the test");
        let (kept, shop) = (home.folder().join("home"), home.folder().join("shop"));
        let work = home.folder().join("work");
        std::fs::create_dir_all(&kept).expect("the home");
        std::fs::create_dir_all(shop.join(".git")).expect("a repository");
        let text = format!("id = \"{}\"\nname = \"shop\"\n", project_id(2));
        write(&shop, ".hive/project.toml", &text);
        let asks = "[[rule]]\nname = \"asks\"\nask = {}\n";
        write(&kept, "inbox.toml", asks);
        keep_project(&kept, "kept", 1, &work);
        let clock = Arc::new(SimulatedClock::new(start()));
        let mut watching = watching(&kept, &clock);
        let folders = |standing: &Declares| -> Vec<(String, Vec<bool>)> {
            let projects = standing.list().projects.iter();
            projects
                .map(|one| {
                    let stands = one.folders.iter().map(|folder| folder.stands);
                    (one.at.path.clone(), stands.collect())
                })
                .collect()
        };
        let first = watching.defined().standing;
        assert_eq!(folders(&first), [("kept".to_owned(), vec![false])]);
        assert_eq!(watching.look(), None, "nothing came and nothing went");
        watching.read_folders(&[shop.clone(), home.folder().join("nowhere")]);
        clock.advance(Duration::from_millis(SCAN_EVERY_MS).expect("an interval"));
        let (defined, _) = watching.scan().expect("a checkout was added");
        let both = [
            ("kept".to_owned(), vec![false]),
            ("shop".to_owned(), vec![true]),
        ];
        assert_eq!(folders(&defined.standing), both);
        assert_eq!(watching.look(), None);
        std::fs::create_dir_all(&work).expect("the folder comes");
        let looked = watching.look().expect("another look");
        assert_eq!(folders(&looked)[0], ("kept".to_owned(), vec![true]));
        assert_eq!(watching.look(), None, "the hub was given it");
    }

    /// The rules of the inbox file are given from the snapshot that stands, each with the projects in
    /// which it holds, and from the scan that found another.
    #[test]
    fn the_rules_of_the_inbox_file_are_given_with_the_projects_in_which_they_hold() {
        let home = TestHome::new("standing").expect("a home of the test");
        let work = home.folder().join("work");
        std::fs::create_dir_all(&work).expect("the folder of the work");
        keep_project(home.folder(), "shop", 1, &work);
        let rules = |asks: &str| {
            [
                ("reads", r#"yes = { classes = ["read"] }"#),
                (asks, r#"ask = { consequences = ["deletes"] }"#),
                (
                    "half-an-hour",
                    r#"recommended = { kinds = ["question"], after = "30m" }"#,
                ),
            ]
            .map(|(name, form)| {
                format!("[[rule]]\nname = \"{name}\"\nprojects = [\"shop\"]\n{form}\n")
            })
            .concat()
        };
        write(home.folder(), "inbox.toml", &rules("never-quietly"));
        let clock = Arc::new(SimulatedClock::new(start()));
        let mut watching = watching(home.folder(), &clock);
        let shop: ProjectId = project_id(1).parse().expect("an id");
        let named = |defined: &Defined| -> Vec<String> {
            let rules = &defined.standing.list().rules;
            for rule in rules {
                assert_eq!(rule.holds_in, Reach::Projects(vec![shop]));
            }
            (rules.iter())
                .map(|rule| rule.name.as_str().to_owned())
                .collect()
        };
        let first = ["reads", "never-quietly", "half-an-hour"];
        assert_eq!(named(&watching.defined()), first);
        write(home.folder(), "inbox.toml", &rules("the-same-later"));
        clock.advance(Duration::from_millis(SCAN_EVERY_MS).expect("an interval"));
        let (defined, _) = (0..VERIFY_EVERY)
            .find_map(|_| watching.scan())
            .expect("a scan finds the change");
        let later = ["reads", "the-same-later", "half-an-hour"];
        assert_eq!(named(&defined), later, "from the scan on");
    }

    /// The rules stand in the order of the registry, those of the home before those of the projects,
    /// with the project tree of the same snapshot, by which a rule of a project holds in those below
    /// it.
    #[test]
    fn the_standing_rules_stand_in_their_order_over_the_tree_of_the_projects() {
        let home = TestHome::new("ordered").expect("a home of the test");
        for (path, n) in [("clients", 3), ("clients/acme", 4)] {
            let text = format!("id = \"{}\"\n", project_id(n));
            write(
                home.folder(),
                &format!("projects/{path}/project.toml"),
                &text,
            );
        }
        let asks = |names: &[&str]| -> String {
            (names.iter())
                .map(|name| {
                    format!(
                        "[[rule]]\nname = \"{name}\"\nask = {{ consequences = [\"deletes\"] }}\n"
                    )
                })
                .collect()
        };
        write(home.folder(), "inbox.toml", &asks(&["one", "another"]));
        write(
            home.folder(),
            "projects/clients/inbox.toml",
            &asks(&["of-clients"]),
        );
        let clock = Arc::new(SimulatedClock::new(start()));
        let defined = watching(home.folder(), &clock).defined();
        let rules = &defined.standing.list().rules;
        let clients: ProjectId = project_id(3).parse().expect("an id");
        let declared: Vec<(&str, Option<ProjectId>)> = rules
            .iter()
            .map(|rule| (rule.name.as_str(), rule.project))
            .collect();
        assert_eq!(
            declared,
            [
                ("one", None),
                ("another", None),
                ("of-clients", Some(clients))
            ]
        );
        let tree = &defined.world.projects.last().expect("a tree").1;
        assert!(
            tree.iter().any(|project| project.parent == Some(clients)),
            "one project stands below the other"
        );
        let above: BTreeMap<ProjectId, Option<ProjectId>> = (defined.standing.projects().iter())
            .map(|at| (at.project, at.parent))
            .collect();
        // The project of what belongs to none is no project of a file.
        let of_files = tree.iter().filter(|project| project.id != ids().unfiled);
        assert_eq!(
            above,
            of_files
                .map(|project| (project.id, project.parent))
                .collect()
        );
    }

    #[test]
    fn a_folder_that_a_project_declares_files_the_sessions_below_it_on_the_home_s_node_alone() {
        let home = TestHome::new("declared").expect("a home of the test");
        let work = home.folder().join("work");
        let deep = work.join("deep");
        std::fs::create_dir_all(&deep).expect("the folders of the work");
        keep_project(home.folder(), "shop", 1, &work);
        let clock = Arc::new(SimulatedClock::new(start()));
        let defined = watching(home.folder(), &clock).defined();
        let shop: ProjectId = project_id(1).parse().expect("an id");
        let declarations = defined.declarations;
        assert_eq!(
            declarations.declared(ids().node, &spelled(&work)),
            Some(shop),
            "the folder of the workspace"
        );
        assert_eq!(
            hive_store::ingest::attribute::project_of(
                declarations.as_ref(),
                ids().node,
                &spelled(&deep),
                ids().unfiled
            ),
            shop,
            "a folder below the workspace"
        );
        assert_eq!(
            declarations.declared(ids().node, &spelled(home.folder())),
            None,
            "a folder above it"
        );
        let other = NodeId::new(start(), [0x21; RANDOM_BYTES]);
        assert_eq!(
            declarations.declared(other, &spelled(&work)),
            None,
            "the folder on another node"
        );
    }

    #[test]
    fn a_scan_comes_at_the_time_that_the_registry_names_and_gives_what_changed() {
        let home = TestHome::new("scanned").expect("a home of the test");
        let work = home.folder().join("work");
        std::fs::create_dir_all(&work).expect("the folder of the work");
        let clock = Arc::new(SimulatedClock::new(start()));
        let mut watching = watching(home.folder(), &clock);
        let every = std::time::Duration::from_millis(SCAN_EVERY_MS);
        assert_eq!(
            watching.due_in(),
            every,
            "the first scan comes one interval after the load"
        );
        assert!(watching.scan().is_none(), "nothing changed");
        keep_project(home.folder(), "shop", 1, &work);
        clock.advance(Duration::from_millis(SCAN_EVERY_MS).expect("an interval"));
        // A file written within the same tick of the file system is found by the full reading of
        // every VERIFY_EVERYth scan at the latest.
        let mut scanned = None;
        for _ in 0..VERIFY_EVERY {
            if let Some(changed) = watching.scan() {
                scanned = Some(changed);
                break;
            }
        }
        let (defined, said) = scanned.expect("a scan finds the new project");
        assert_eq!(names(&defined.world), ["unfiled", "shop"]);
        assert!(said.contains("1 of them"), "{said}");
        assert!(
            !said.contains(&project_id(1)) && !said.contains("shop"),
            "what the daemon says names nothing that a file holds: {said}"
        );
        assert_eq!(
            defined.declarations.declared(ids().node, &spelled(&work)),
            Some(project_id(1).parse().expect("an id"))
        );
    }

    #[test]
    fn a_clock_moved_back_holds_no_scan_back_past_the_interval() {
        let home = TestHome::new("moved").expect("a home of the test");
        let clock = Arc::new(SimulatedClock::new(start()));
        let watching = watching(home.folder(), &clock);
        let every = std::time::Duration::from_millis(SCAN_EVERY_MS);
        clock.set(Timestamp::from_unix_millis(1_000).expect("a time long before"));
        assert_eq!(watching.due_in(), every, "the wait is the interval at most");
        clock.set(
            start()
                .checked_add(Duration::from_millis(SCAN_EVERY_MS * 3).expect("three intervals"))
                .expect("a time"),
        );
        assert_eq!(
            watching.due_in(),
            std::time::Duration::ZERO,
            "a scan that is due waits for nothing"
        );
    }

    /// A session that starts in a folder below a checkout that no root names yet has the checkout
    /// added before its run is filed: the declarations that the question gives file the folder
    /// under the project of the checkout, the next scan gives the hub the world with that project,
    /// and a folder that no checkout holds adds nothing.
    #[test]
    fn a_checkout_that_a_session_starts_in_is_added_before_its_run_is_filed() {
        let home = TestHome::new("checkout").expect("a home of the test");
        let checkout = home.folder().join("clone");
        let deep = checkout.join("src").join("deep");
        std::fs::create_dir_all(&deep).expect("the folders of the checkout");
        let elsewhere = home.folder().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).expect("a folder outside the checkout");
        write(
            &checkout,
            ".hive/project.toml",
            &format!("id = \"{}\"\nname = \"clone\"\n", project_id(2)),
        );
        let clock = Arc::new(SimulatedClock::new(start()));
        let mut watching = watching(&home.folder().join("hive-home"), &clock);
        assert_eq!(names(&watching.defined().world), ["unfiled"]);
        // The person's folder is passed over, as the daemon passes it over: its `.hive` is not
        // read.
        let checkouts = watching.checkouts(std::env::home_dir());
        let folder = |path: &Path| Folder::new(path.display().to_string()).expect("a folder");
        assert!(
            checkouts.below(&folder(&elsewhere)).is_none(),
            "a folder that no checkout holds adds nothing"
        );
        let declarations = checkouts
            .below(&folder(&deep))
            .expect("the folder is below a checkout");
        let clone: ProjectId = project_id(2).parse().expect("an id");
        assert_eq!(
            hive_store::ingest::attribute::project_of(
                declarations.as_ref(),
                ids().node,
                &spelled(&deep),
                ids().unfiled
            ),
            clone,
            "a folder below the checkout is filed under the project of the checkout"
        );
        assert_eq!(
            watching.registry().repositories().len(),
            1,
            "the checkout is a root of the registry"
        );
        assert!(
            checkouts.below(&folder(&checkout)).is_some(),
            "a second session in the checkout is filed the same way"
        );
        assert_eq!(
            watching.registry().repositories().len(),
            1,
            "a checkout is added once"
        );
        let (defined, said) = watching
            .scan()
            .expect("the scan after a checkout was added gives the hub its world");
        assert_eq!(names(&defined.world), ["unfiled", "clone"]);
        assert!(said.contains("1 checkouts"), "{said}");
        assert!(!said.contains("clone"), "{said}");
        assert!(
            watching.scan().is_none(),
            "a checkout is given the hub once"
        );
    }

    /// A file system on which every folder stands as itself, but for the one that a link leads to another. It keeps
    /// the folders that it was asked for.
    #[derive(Default)]
    struct Leads {
        link: Mutex<Option<(Folder, Folder)>>,
        asked: Mutex<Vec<String>>,
    }

    impl Leads {
        /// The folders that it was asked for since this was called last.
        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut *self.asked.lock().expect("no test panicked"))
        }
    }

    impl Resolve for Leads {
        fn system(&self) -> System {
            System::here()
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            let mut asked = self.asked.lock().expect("no test panicked");
            asked.push(folder.as_str().to_owned());
            let link = self.link.lock().expect("no test panicked");
            let led = link.as_ref().filter(|(from, _)| from == folder);
            Resolution {
                resolved: Some(led.map_or(folder, |(_, to)| to).clone()),
                ..Resolution::default()
            }
        }

        fn stands(&self, path: &str) -> links::Stands {
            let mut asked = self.asked.lock().expect("no test panicked");
            asked.push(path.to_owned());
            links::Stands::Folder
        }
    }

    /// The folders of a test of many checkouts: that of the home, and those of the checkout `n` and of the
    /// workspace beside it that its file names.
    fn of_checkout(n: usize) -> (PathBuf, Folder, Folder) {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        let folder = |name: &str| {
            let path: PathBuf = [root, "work", &format!("{name}-{n}")].iter().collect();
            Folder::new(path.display().to_string()).expect("a folder")
        };
        let home = [root, "hive"].iter().collect();
        (home, folder("clone"), folder("beside"))
    }

    /// The registry of a home without a file, over `count` checkouts in memory, and the project of each.
    fn over_checkouts(count: usize, places: &Arc<Leads>) -> (Watching, Vec<ProjectId>) {
        let memory = hive_registry::file::Memory::new();
        let projects = (0..count).map(|n| {
            let (_, checkout, beside) = of_checkout(n);
            let id = format!("019af463-8f9b-7001-8203-{n:012x}");
            let file: PathBuf = [checkout.as_str(), ".hive", "project.toml"]
                .iter()
                .collect();
            let text = format!(
                "id = \"{id}\"\nname = \"clone-{n}\"\n\n[[workspace]]\npath = {}\n",
                toml_text(Path::new(beside.as_str()))
            );
            memory.write(&file, text.as_bytes());
            id.parse().expect("an id")
        });
        let projects = projects.collect();
        let watching = Watching::load(
            &of_checkout(0).0,
            ids(),
            Arc::new(SimulatedClock::new(start())),
            Arc::new(memory),
            Arc::clone(places) as Arc<dyn Resolve>,
            None,
        );
        (watching, projects)
    }

    /// A session that starts in a new checkout holds up every other hook, so it has the daemon ask for the
    /// folders of that checkout alone, however many it knows. The scan after it asks for each one again.
    #[test]
    fn a_start_in_a_new_checkout_asks_for_its_folders_alone_however_many_are_known() {
        let places = Arc::new(Leads::default());
        let (mut watching, _) = over_checkouts(301, &places);
        let checkouts = watching.checkouts(None);
        let starts = |n: usize| {
            let below = checkouts.below(&of_checkout(n).1);
            assert!(below.is_some(), "a checkout holds the folder {n}");
            checkouts.policies();
        };
        let (mut known, mut counts) = (0, Vec::new());
        for roots in [3, 40, 300] {
            (known..roots).for_each(&starts);
            places.asked();
            assert!(watching.scan().is_some(), "{roots}: checkouts were added");
            let asked = places.asked();
            for n in 0..roots {
                let (_, checkout, beside) = of_checkout(n);
                for folder in [checkout, beside] {
                    let times = asked.iter().filter(|one| *one == folder.as_str());
                    assert!(times.count() >= 1, "{roots}: the scan asks for {n} again");
                }
            }
            starts(roots);
            let asked = places.asked();
            for n in 0..roots {
                let (_, checkout, beside) = of_checkout(n);
                let is_asked = |of: &Folder| asked.iter().any(|one| one == of.as_str());
                assert!(!is_asked(&checkout) && !is_asked(&beside), "{roots}: {n}");
            }
            let own = of_checkout(roots).1;
            assert_eq!(
                asked.iter().filter(|one| *one == own.as_str()).count(),
                1,
                "{roots}: {asked:?}"
            );
            counts.push(asked.len());
            starts(roots);
            assert_eq!(
                places.asked(),
                Vec::<String>::new(),
                "{roots}: all is known"
            );
            known = roots + 1;
        }
        assert_eq!(
            counts, [counts[0]; 3],
            "the asks do not grow with the roots"
        );
    }

    /// A link that leads elsewhere is known from the next scan on that gives the hub anything, also for a session
    /// that starts in a checkout that the daemon knew before.
    #[test]
    fn a_folder_that_leads_elsewhere_is_known_from_the_next_scan_on() {
        let places = Arc::new(Leads::default());
        let (mut watching, projects) = over_checkouts(2, &places);
        let checkouts = watching.checkouts(None);
        let folder = |n: usize| of_checkout(n).1;
        let moved = of_checkout(7).1;
        let files = |of: &Folder| {
            let declared = checkouts.below(&folder(1)).expect("a checkout");
            declared.declared(ids().node, &Spelling::of(System::here(), of))
        };
        checkouts.below(&folder(0));
        *places.link.lock().expect("no test panicked") = Some((folder(0), moved.clone()));
        assert_eq!(
            files(&folder(0)),
            Some(projects[0]),
            "as it was said before"
        );
        assert_eq!(files(&moved), None);
        let (defined, _) = watching.scan().expect("checkouts were added");
        let spelling = Spelling::of(System::here(), &moved);
        let by_the_scan = defined.declarations.declared(ids().node, &spelling);
        assert_eq!(by_the_scan, Some(projects[0]));
        assert_eq!(files(&moved), Some(projects[0]), "no snapshot is new");
        assert_eq!(files(&folder(0)), None);
    }

    /// A launch runs in a folder that the files of its project declare, as the node resolves it, since that is
    /// the one that its harness reports. Two names of one folder are one.
    #[test]
    fn the_folders_of_a_project_are_those_that_its_files_declare_each_once_as_it_resolves() {
        let places = Arc::new(Leads::default());
        let (watching, projects) = over_checkouts(2, &places);
        let (checkouts, grounds) = (watching.checkouts(None), watching.grounds(None));
        let given = |n: usize| -> Vec<(Folder, WorkspaceId)> {
            let folders = grounds.folders(projects[n], ids().node).into_iter();
            folders.map(|one| (one.folder, one.workspace)).collect()
        };
        let of = |folder: &Folder| {
            let workspace = WorkspaceId::derived(ids().node, folder.as_str());
            (folder.clone(), workspace)
        };
        let (_, clone, beside) = of_checkout(0);
        assert!(given(0).is_empty(), "no file of it was read yet");
        checkouts.below(&clone);
        checkouts.below(&of_checkout(1).1);
        assert_eq!(given(0), [of(&clone), of(&beside)]);
        let elsewhere = of_checkout(7).1;
        for (leads_to, folders) in [
            (&clone, vec![of(&clone)]),
            (&elsewhere, vec![of(&clone), of(&elsewhere)]),
        ] {
            let link = Some((beside.clone(), leads_to.clone()));
            *places.link.lock().expect("no test panicked") = link;
            assert_eq!(given(0), folders);
        }
    }

    /// The id of a folder is made of its spelling, and a person who names a folder writes it as the project file
    /// does. So the folder is found by the id of that spelling, where the disk has it now: through a link, and on
    /// Windows with `/` for `\` and in another case.
    #[test]
    fn a_folder_of_a_project_is_found_by_the_id_of_the_spelling_of_its_file() {
        let home = TestHome::new("spelled").expect("a home of the test");
        let [work, other, away] = ["work", "other", "away"].map(|name| {
            let folder = home.folder().join(name);
            std::fs::create_dir_all(&folder).expect("a folder of the work");
            folder
        });
        let link = home.folder().join("link");
        link_to_folder(&work, &link);
        let mut spellings = vec![link.display().to_string()];
        if cfg!(windows) {
            let work = work.display().to_string();
            spellings.extend([work.replace('\\', "/"), work.to_uppercase()]);
        }
        let here = ids().node;
        let shop = project_id(1).parse().expect("an id");
        let clock = Arc::new(SimulatedClock::new(start()));
        let key = |folder: &std::path::Path| spelled(folder).key().to_owned();
        for spelling in spellings {
            let text = format!(
                "id = \"{}\"\n\n[[workspace]]\npath = '{spelling}'\n[[workspace]]\npath = {}\n",
                project_id(1),
                toml_text(&other)
            );
            write(home.folder(), "projects/shop/project.toml", &text);
            let grounds = watching(home.folder(), &clock).grounds(None);
            let named = WorkspaceId::derived(here, &spelling);
            let folders = grounds.folders(shop, here);
            let given: Vec<_> = folders.iter().map(|one| one.key.clone()).collect();
            assert_eq!(given, [key(&work), key(&other)], "{spelling}");
            assert_ne!(folders[0].workspace, named, "the premise of {spelling}");
            assert_eq!(
                grounds.spelled((shop, here), named, None),
                Some(key(&work)),
                "{spelling}"
            );
            let farm = project_id(2).parse().expect("an id");
            assert_eq!(
                grounds.spelled((farm, here), named, None),
                None,
                "of another project"
            );
            let neither = WorkspaceId::derived(here, &format!("{spelling}/."));
            assert_eq!(
                grounds.spelled((shop, here), neither, None),
                None,
                "{spelling}"
            );
        }
        // The file names the link, so it declares the folder to which that leads by now, and none once it is gone.
        let text = format!(
            "id = \"{}\"\n\n[[workspace]]\npath = {}\n",
            project_id(1),
            toml_text(&link)
        );
        write(home.folder(), "projects/shop/project.toml", &text);
        let grounds = watching(home.folder(), &clock).grounds(None);
        let named = WorkspaceId::derived(here, &link.display().to_string());
        unlink(&link);
        link_to_folder(&away, &link);
        assert_eq!(grounds.spelled((shop, here), named, None), Some(key(&away)));
        assert_eq!(grounds.folders(shop, here)[0].key, key(&away));
        unlink(&link);
        assert_eq!(grounds.spelled((shop, here), named, None), Some(key(&link)));
        assert!(!grounds.folders(shop, here)[0].resolved, "it is gone");
    }

    /// No session starts in a folder of another node. One that is gone is given as one that does not resolve.
    #[test]
    fn a_folder_that_does_not_stand_on_this_node_is_none_to_launch_in() {
        let home = TestHome::new("folders").expect("a home of the test");
        let work = home.folder().join("work");
        std::fs::create_dir_all(&work).expect("the folder of the work");
        let gone = home.folder().join("gone");
        let text = format!(
            "id = \"{}\"\n\n[[workspace]]\npath = {}\n[[workspace]]\npath = {}\n[[workspace]]\nnode = \"birch\"\npath = {}\n",
            project_id(1),
            toml_text(&gone),
            toml_text(&work),
            toml_text(home.folder())
        );
        write(home.folder(), "projects/shop/project.toml", &text);
        let clock = Arc::new(SimulatedClock::new(start()));
        let grounds = watching(home.folder(), &clock).grounds(None);
        let shop = project_id(1).parse().expect("an id");
        let folders = grounds.folders(shop, ids().node).into_iter();
        let given: Vec<_> = folders.map(|one| (one.key, one.resolved)).collect();
        let of = |folder: &std::path::Path| spelled(folder).key().to_owned();
        assert_eq!(given, [(of(&gone), false), (of(&work), true)]);
        // Nor is a folder of this node found by what the file says of the other one.
        let leads = |folder: &std::path::Path| {
            let named = WorkspaceId::derived(ids().node, &folder.display().to_string());
            grounds.spelled((shop, ids().node), named, None)
        };
        assert_eq!(leads(&work), Some(of(&work)));
        assert_eq!(leads(home.folder()), None);
    }

    /// The first session of a daemon starts in a project below another one of its repository. Nothing above
    /// the repository is read.
    #[test]
    fn a_session_that_starts_below_two_projects_of_a_repository_is_filed_under_the_lower_one() {
        let home = TestHome::new("nested").expect("a home of the test");
        let main = home.folder().join("outer").join("main");
        std::fs::create_dir_all(main.join(".git")).expect("a folder of git");
        let deep = main.join("api").join("src");
        std::fs::create_dir_all(&deep).expect("a folder of the test");
        for (folder, n, more) in [
            ("outer", 4, "name = \"outer\"\n"),
            ("outer/main", 2, "name = \"shop\"\n"),
            ("outer/main/api", 3, "name = \"api\"\nparent = \"shop\"\n"),
        ] {
            let text = format!("id = \"{}\"\n{more}", project_id(n));
            write(
                home.folder(),
                &format!("{folder}/.hive/project.toml"),
                &text,
            );
        }
        let clock = Arc::new(SimulatedClock::new(start()));
        let watching = watching(&home.folder().join("hive-home"), &clock);
        let checkouts = watching.checkouts(std::env::home_dir());
        let folder = Folder::new(deep.display().to_string()).expect("a folder");
        let declarations = checkouts.below(&folder).expect("a checkout holds it");
        let of = hive_store::ingest::attribute::project_of(
            declarations.as_ref(),
            ids().node,
            &spelled(&deep),
            ids().unfiled,
        );
        assert_eq!(of.to_string(), project_id(3));
        let mut names = names(&watching.defined().world);
        names.sort();
        assert_eq!(names, ["api", "shop", "unfiled"]);
    }

    /// A link that a session puts in the place of its folder leads the daemon to no other machine: neither
    /// the files that a worker is placed by nor the types that it can be of are read there.
    #[test]
    fn the_files_of_a_place_are_read_beside_it_alone() {
        let (home, by, away, cedar) = if cfg!(windows) {
            (r"C:\hive", r"C:\work\by", r"C:\work\away", r"\\cedar\work")
        } else {
            ("/hive", "/work/by", "/work/away", "/net/cedar/work")
        };
        let memory = hive_registry::file::Memory::new();
        for (n, folder) in [(1, by), (2, away)] {
            let text = format!("id = \"{}\"\nname = \"shop-{n}\"\n", project_id(n));
            let file = Path::new(folder).join(".hive").join("project.toml");
            memory.write(&file, text.as_bytes());
        }
        let places = Arc::new(Noted::new(System::here(), &[(away, cedar)]));
        let watching = Watching::load(
            Path::new(home),
            ids(),
            Arc::new(SimulatedClock::new(start())),
            Arc::new(memory),
            Arc::clone(&places) as Arc<dyn Resolve>,
            None,
        );
        let (grounds, config) = (watching.grounds(None), Path::new(home).join("config"));
        for (at, is_read) in [(by, true), (away, false)] {
            let folder = Folder::new(at).expect("a folder");
            let place = Place {
                node: ids().node,
                key: at.to_owned(),
                workspace: folder.workspace(ids().node),
                folder,
                resolved: true,
                checkout: None,
                repository: None,
            };
            let own = grounds.stands(Some(&place)).own;
            assert_eq!(own.is_some(), is_read, "the files of {at}");
            let types = grounds.types(Some(&place), Some(&config));
            assert_eq!(types.unread() == 0, is_read, "the types of {at}");
        }
        let asked = places.asked();
        assert!(!asked.iter().any(|at| at.contains("cedar")), "{asked:?}");
    }

    /// A session that makes a repository of its own out of its worktree takes no limit off the next one that
    /// starts there: git's word of the first start stands, also where that session called no worker.
    #[test]
    fn a_worktree_that_a_session_started_in_stays_one_for_the_next_session_there() {
        let home = TestHome::new("worktree-of-a-start").expect("a home of the test");
        let (main, tree) = (home.folder().join("main"), home.folder().join("tree"));
        let admin = main.join(".git/worktrees/tree");
        write(&admin, "commondir", "../..\n");
        write(&tree, ".git", &format!("gitdir: {}\n", admin.display()));
        for (checkout, n) in [(&main, 2), (&tree, 3)] {
            let text = format!("id = \"{}\"\nname = \"shop-{n}\"\n", project_id(n));
            write(checkout, ".hive/project.toml", &text);
        }
        let clock = Arc::new(SimulatedClock::new(start()));
        let watching = watching(&home.folder().join("hive-home"), &clock);
        let folder = Folder::new(tree.display().to_string()).expect("a folder");
        let recorded = || {
            let found = Disk.resolve(&folder);
            Place {
                node: ids().node,
                key: folder.as_str().to_owned(),
                workspace: folder.workspace(ids().node),
                folder: folder.clone(),
                resolved: found.resolved.is_some(),
                checkout: found.checkout,
                repository: found.repository,
            }
        };
        let grounds = watching.grounds(std::env::home_dir());
        grounds.met(&recorded());

        std::fs::remove_file(tree.join(".git")).expect("a file of a test goes");
        std::fs::create_dir_all(tree.join(".git")).expect("a folder of git");
        let place = recorded();
        grounds.met(&place);
        let stands = grounds.stands(Some(&place));
        let declared: Vec<_> = (stands.mains.iter())
            .filter_map(|main| project::project_of(&stands.snapshot, main))
            .map(|project| project.to_string())
            .collect();
        assert_eq!(declared, [project_id(2)], "the main checkout holds it");
    }

    #[test]
    fn a_file_with_an_error_is_said_by_the_count_of_its_problems_alone() {
        let home = TestHome::new("problems").expect("a home of the test");
        write(
            home.folder(),
            "projects/shop/project.toml",
            "id = \"secret-word\"\n",
        );
        let clock = Arc::new(SimulatedClock::new(start()));
        let said = watching(home.folder(), &clock)
            .said()
            .expect("a file with an error is said");
        assert!(said.contains("problems"), "{said}");
        assert!(!said.contains("secret-word"), "{said}");
    }

    /// The accounts file may name the folder to which the default profile leads by a link. Then a launch may go there, and it
    /// is no profile that the list leaves out.
    #[test]
    fn a_list_that_names_the_default_profile_by_another_path_holds_it() {
        let (system, home, person, login) = if cfg!(windows) {
            (System::Windows, r"C:\home\.hive", r"C:\home", r"D:\login")
        } else {
            (System::Linux, "/home/dev/.hive", "/home/dev", "/srv/login")
        };
        let memory = hive_registry::file::Memory::new();
        memory.write(
            &Path::new(home).join("accounts.toml"),
            format!(
                "[[account]]\nid = \"{}\"\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n[[account.profile]]\nharness = \"claude-code\"\nconfig_dir = '{login}'\n",
                project_id(1)
            )
            .as_bytes(),
        );
        let roots = [Root::Home(PathBuf::from(home))];
        let snapshot = Arc::new(hive_registry::registry::load(
            &kinds::every(),
            &roots,
            &memory,
        ));
        let leaves_out = |links: &[(&'static str, &'static str)]| {
            let places = Noted::new(system, links);
            let person = Some(Path::new(person));
            let defined = Defined::of(&snapshot, ids(), Path::new(home), &places, person);
            defined.of_accounts.lacks_the_default()
        };
        assert!(leaves_out(&[]), "two folders");
        let default = if cfg!(windows) {
            r"C:\home\.claude"
        } else {
            "/home/dev/.claude"
        };
        assert!(!leaves_out(&[(default, login)]), "one folder by a link");
    }

    #[test]
    fn the_profiles_of_the_accounts_file_that_have_no_key_are_said_by_their_count_alone() {
        let home = TestHome::new("keyless").expect("a home of the test");
        let there = home.folder().join("profile there");
        std::fs::create_dir_all(&there).expect("the folder of a profile");
        let absent = home.folder().join("profile absent");
        let profile = |folder: &str| {
            format!(
                "\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = {folder}\n"
            )
        };
        let file = format!(
            "[[account]]\nid = \"{}\"\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n{}{}{}",
            project_id(1),
            profile(&toml_text(&there)),
            profile(&toml_text(&absent)),
            profile("'~/profile elsewhere'"),
        );
        let clock = Arc::new(SimulatedClock::new(start()));
        let mut watching = watching(home.folder(), &clock);
        assert_eq!(watching.said(), None, "no accounts file, nothing said");

        write(home.folder(), "accounts.toml", &file);
        clock.advance(Duration::from_millis(SCAN_EVERY_MS).expect("an interval"));
        let mut scanned = None;
        for _ in 0..VERIFY_EVERY {
            if let Some(changed) = watching.scan() {
                scanned = Some(changed);
                break;
            }
        }
        let (defined, scan_said) = scanned.expect("a scan finds the accounts file");
        assert_eq!(
            defined.world.profiles.len(),
            1,
            "the folder that is there has its key"
        );
        let said = watching
            .said()
            .expect("the profiles without a key are said");
        for line in [&said, &scan_said] {
            assert!(
                line.contains("2 profiles of the accounts file have no key"),
                "a folder that is not there and a folder below an unknown person's folder: {line}"
            );
            assert!(
                !line.contains("profile absent") && !line.contains("profile elsewhere"),
                "what the daemon says names no folder: {line}"
            );
        }
    }

    /// Two projects may name one folder, from files that lie on two machines. Each names it for itself, so
    /// the file of the one has nothing asked for on the word of the other. A file that names the folder of
    /// another node says nothing of the folder here.
    #[test]
    fn a_folder_that_two_projects_name_is_named_by_the_file_of_each_for_itself() {
        let memory = hive_registry::file::Memory::new();
        let folder = Folder::new(r"\\birch\home\both").expect("a folder");
        let roots = [(3, r"C:\work\shop"), (4, r"\\birch\home\shop")];
        for (id, at) in roots {
            memory.write(
                &Path::new(at).join(".hive").join("project.toml"),
                format!(
                    "id = \"{}\"\nname = \"shop-{id}\"\n[[workspace]]\npath = '{}'\n",
                    project_id(id),
                    folder.as_str()
                )
                .as_bytes(),
            );
        }
        // A second checkout of the first project names the folder of another node.
        let second = r"\\birch\home\second";
        memory.write(
            &Path::new(second).join(".hive").join("project.toml"),
            format!(
                "id = \"{}\"\nname = \"shop-3\"\n[[workspace]]\nnode = \"birch\"\npath = '{}'\n",
                project_id(3),
                folder.as_str()
            )
            .as_bytes(),
        );
        let loaded = [roots[0].1, roots[1].1, second].map(|at| Root::Repository(PathBuf::from(at)));
        let snapshot = hive_registry::registry::load(&kinds::every(), &loaded, &memory);
        let named: BTreeMap<String, Vec<Folder>> = project::declarations(&snapshot)
            .into_iter()
            .filter(|one| one.node.is_none() && one.folder == folder)
            .map(|one| (one.project.to_string(), named_in(&snapshot, &one)))
            .collect();
        let each = roots.map(|(id, at)| (project_id(id), vec![Folder::new(at).expect("a folder")]));
        assert_eq!(named, BTreeMap::from(each), "look at named_in");
    }

    /// A folder that a definition names is asked for only where it lies on this node, or on the share
    /// or the machine of the file: another is compared by its spelling, and a profile there has no key.
    /// The links on the way are read, and none is followed to another machine.
    #[test]
    fn a_folder_that_a_definition_names_is_asked_for_beside_its_file_alone() {
        /// A node with a home, the person's folder and a checkout, whose project file and accounts
        /// file each name four folders: one on another machine, a link that leads there, a link on
        /// this node, with the folder to which it leads, and one that lies beside the file.
        struct Case {
            system: System,
            home: &'static str,
            person: &'static str,
            checkout: &'static str,
            elsewhere: &'static str,
            away: (&'static str, &'static str),
            near: (&'static str, &'static str),
            own: &'static str,
        }
        let windows = Case {
            system: System::Windows,
            home: r"C:\home\.hive",
            person: r"C:\home",
            checkout: r"C:\work\shop",
            elsewhere: r"\\cedar\work\shop",
            away: (r"C:\work\away", r"\\cedar\work"),
            near: (r"C:\work\near", r"D:\near"),
            own: r"C:\work\own",
        };
        let linux = Case {
            system: System::Linux,
            home: "/home/dev/.hive",
            person: "/home/dev",
            checkout: "/work/shop",
            elsewhere: "/net/cedar/shop",
            away: ("/work/away", "/net/cedar"),
            near: ("/work/near", "/srv/near"),
            own: "/work/own",
        };
        // The checkout and the person's folder on a share, which the files there may name.
        let shared = Case {
            person: r"\\birch\home\dev",
            checkout: r"\\birch\home\shop",
            own: r"\\birch\home\own",
            ..windows
        };
        let mounted = Case {
            person: "/net/birch/dev",
            checkout: "/net/birch/shop",
            own: "/net/birch/own",
            ..linux
        };
        for case in [windows, linux, shared, mounted] {
            let (shop, at) = (project_id(5), case.checkout);
            let named = [case.elsewhere, case.away.0, case.near.0, case.own];
            let memory = hive_registry::file::Memory::new();
            let workspaces: String = named
                .iter()
                .map(|folder| format!("[[workspace]]\npath = '{folder}'\n"))
                .collect();
            // A project whose file the home keeps, with a folder behind the link on this node.
            let separator = if case.system == System::Windows {
                '\\'
            } else {
                '/'
            };
            let below = |folder: &str| format!("{folder}{separator}kept");
            let kept = project_id(2);
            memory.write(
                &Path::new(case.home)
                    .join("projects")
                    .join("kept")
                    .join("project.toml"),
                format!(
                    "id = \"{kept}\"\n[[workspace]]\npath = '{}'\n",
                    below(case.near.0)
                )
                .as_bytes(),
            );
            memory.write(
                &Path::new(at).join(".hive").join("project.toml"),
                format!("id = \"{shop}\"\nname = \"shop\"\n{workspaces}").as_bytes(),
            );
            let profiles: String = named
                .iter()
                .chain(&["~/profile"])
                .map(|folder| {
                    format!(
                        "[[account.profile]]\nharness = \"claude-code\"\nconfig_dir = '{folder}'\n"
                    )
                })
                .collect();
            memory.write(
                &Path::new(case.home).join("accounts.toml"),
                format!(
                    "[[account]]\nid = \"{}\"\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n{profiles}",
                    project_id(1)
                )
                .as_bytes(),
            );
            let roots = [
                Root::Home(PathBuf::from(case.home)),
                Root::Repository(PathBuf::from(at)),
            ];
            let snapshot = hive_registry::registry::load(&kinds::every(), &roots, &memory);
            // That a folder lies on another machine may be said as a warning: the file loads.
            let errors: Vec<_> = (snapshot.problems().iter())
                .filter(|problem| problem.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "the files of the test load: {errors:?}");
            let (snapshot, home) = (Arc::new(snapshot), Path::new(case.home));
            let person = Some(Path::new(case.person));
            let places = Noted::new(case.system, &[case.away, case.near]);
            let defined = Defined::of(&snapshot, ids(), home, &places, person);

            let spelt =
                |folder: &str| Spelling::of(case.system, &Folder::new(folder).expect("a folder"));
            let shop = shop.parse().expect("an id");
            for (folder, found) in [
                (at, Some(shop)),
                (case.elsewhere, Some(shop)),
                (case.away.0, Some(shop)),
                (case.near.0, None),
                (case.near.1, Some(shop)),
                (case.own, Some(shop)),
            ] {
                let declared = defined.declarations.declared(ids().node, &spelt(folder));
                assert_eq!(declared, found, "{folder}, declared by {at}");
            }
            let declared = defined
                .declarations
                .declared(ids().node, &spelt(&below(case.near.1)));
            let kept = kept.parse().expect("an id");
            assert_eq!(declared, Some(kept), "declared by a file of {}", case.home);
            let keys = defined.world.profiles.len();
            assert_eq!(
                keys, 3,
                "a link on this node, the own folder and `~` have a key: {at}"
            );
            let line = keyless_line(&snapshot, home, &places, person).expect("a line");
            assert!(line.contains("2 profiles"), "{line}");

            let asked = places.asked();
            let own = [at, case.home, case.person].map(spelt);
            for path in &asked {
                let lies_there = own.iter().any(|own| !spelt(path).is_elsewhere(own));
                assert!(
                    lies_there,
                    "{path} was asked for by a file at {at} or {}",
                    case.home
                );
            }
            for path in [case.near.1, case.own] {
                assert!(
                    asked.iter().any(|asked| asked == path),
                    "{path} is asked for"
                );
            }
        }
    }

    /// The definitions of a run are those of Hive, of the installation, and of the roots of its
    /// project and of each project above it, never those of another project, in the order of
    /// `Definition` and each once, as the check of `run.defined` asks: the files are gathered by
    /// kind and by root, and two checkouts of one project whose files are alike give each of them
    /// twice.
    #[test]
    fn the_definitions_of_a_run_are_those_of_its_project_and_above_in_their_order_each_once() {
        const ROLE: &str = "---\ntier: fast\n---\nYou review a change.\n";
        let home = TestHome::new("definitions").expect("a home of the test");
        let hive = home.folder().join("hive-home");
        let kept = |path: &str, n: u8| {
            let text = format!("id = \"{}\"\n", project_id(n));
            write(&hive, &format!("projects/{path}/project.toml"), &text);
            text
        };
        let clients = kept("clients", 3);
        let acme = kept("clients/acme", 4);
        kept("lab", 5);
        write(&hive, "roles/reviewer.md", ROLE);
        write(&hive, "projects/clients/roles/reviewer.md", ROLE);
        write(&hive, "projects/clients/acme/roles/writer.md", ROLE);
        write(&hive, "projects/clients/acme/roles/alpha.md", ROLE);
        write(&hive, "projects/lab/roles/alpha.md", ROLE);
        let clone = format!("id = \"{}\"\nname = \"clone\"\n", project_id(6));
        for checkout in ["clone-a", "clone-b"] {
            let checkout = home.folder().join(checkout);
            write(&checkout, ".hive/project.toml", &clone);
            write(&checkout, ".hive/roles/reviewer.md", ROLE);
        }
        let clock = Arc::new(SimulatedClock::new(start()));
        let watching = watching(&hive, &clock);
        let declarations = watching.defined().declarations;
        let id = |n: u8| -> ProjectId { project_id(n).parse().expect("an id") };
        let version = |text: &str| hive_registry::version::version_of(text);
        let in_project = |n: u8| DefinitionOrigin::Project { project: id(n) };
        let role = |origin: DefinitionOrigin, name: &str| Definition::Role {
            origin,
            role: name.parse().expect("a role"),
            version: version(ROLE),
        };
        let of_files = |project: ProjectId, declarations: &dyn Declarations| -> Vec<Definition> {
            let defined = declarations
                .defined(project)
                .expect("the daemon gives the definitions of a run");
            assert!(
                defined.definitions.windows(2).all(|pair| pair[0] < pair[1]),
                "the definitions of a run come in the order of Definition, each once, or the core refuses their record and the batch that opens the run: {defined:?}. Definitions::for_run_of in crates/hive/src/daemon/defined.rs"
            );
            let shipped: Vec<&Definition> = defined
                .definitions
                .iter()
                .filter(|definition| {
                    matches!(
                        definition,
                        Definition::Router {
                            origin: DefinitionOrigin::Shipped {},
                            ..
                        } | Definition::Prices {
                            origin: DefinitionOrigin::Shipped {},
                            ..
                        }
                    )
                })
                .collect();
            assert_eq!(
                shipped.len(),
                2,
                "the router and the prices that Hive ships: {defined:?}"
            );
            defined
                .definitions
                .into_iter()
                .filter(|definition| !shipped_origin(definition))
                .collect()
        };
        assert_eq!(
            of_files(id(4), declarations.as_ref()),
            [
                Definition::Project {
                    origin: in_project(3),
                    version: version(&clients),
                },
                Definition::Project {
                    origin: in_project(4),
                    version: version(&acme),
                },
                role(DefinitionOrigin::Installation {}, "reviewer"),
                role(in_project(3), "reviewer"),
                role(in_project(4), "alpha"),
                role(in_project(4), "writer"),
            ],
            "a run of acme names the files of the installation, of acme and of clients above it, and none of lab"
        );
        assert_eq!(
            of_files(ids().unfiled, declarations.as_ref()),
            [role(DefinitionOrigin::Installation {}, "reviewer")],
            "a run that no project files names the files of the installation alone"
        );
        let checkouts = watching.checkouts(std::env::home_dir());
        let folder = |name: &str| {
            Folder::new(home.folder().join(name).display().to_string()).expect("a folder")
        };
        checkouts.below(&folder("clone-a")).expect("a checkout");
        let declarations = checkouts.below(&folder("clone-b")).expect("a checkout");
        assert_eq!(
            of_files(id(6), declarations.as_ref()),
            [
                Definition::Project {
                    origin: in_project(6),
                    version: version(&clone),
                },
                role(DefinitionOrigin::Installation {}, "reviewer"),
                role(in_project(6), "reviewer"),
            ],
            "two checkouts of one project whose files are alike name each file once"
        );
    }

    /// Whether a definition is of a file that Hive ships.
    fn shipped_origin(definition: &Definition) -> bool {
        let (Definition::Project { origin, .. }
        | Definition::Router { origin, .. }
        | Definition::Role { origin, .. }
        | Definition::Prices { origin, .. }) = definition;
        *origin == DefinitionOrigin::Shipped {}
    }

    /// The files of the disk on which a link to another machine stands where the places say so. They write down each path
    /// that the system resolves for them.
    struct Resolves(
        Mutex<Vec<PathBuf>>,
        Arc<crate::daemon::inbox::place::tests::Watched>,
    );

    impl Files for Resolves {
        fn items(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
            FilesOnDisk.items(folder)
        }

        fn stamp(&self, file: &Path) -> std::io::Result<Option<hive_registry::file::Stamp>> {
            FilesOnDisk.stamp(file)
        }

        fn read(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            FilesOnDisk.read(file)
        }

        fn canonical(&self, path: &Path) -> std::io::Result<PathBuf> {
            let mut asked = self.0.lock().expect("no test failed");
            asked.push(path.to_owned());
            FilesOnDisk.canonical(path)
        }

        fn entries(&self, folder: &Path) -> std::io::Result<Vec<hive_registry::file::Item>> {
            FilesOnDisk.entries(folder)
        }

        fn standing(&self, path: &Path) -> std::io::Result<Standing> {
            match self.1.stands(path.to_str().expect("a text")) {
                links::Stands::Link(text) => Ok(Standing::Link(text.into())),
                _ => FilesOnDisk.standing(path),
            }
        }

        fn read_here(&self, file: &Path) -> std::io::Result<Vec<u8>> {
            FilesOnDisk.read_here(file)
        }
    }

    /// The daemon has the registry read the folders that the person confirmed. A session can put a link to another
    /// machine in the place of one, so the way there is walked before the system is asked for the folder.
    #[test]
    fn nobody_asks_for_a_confirmed_folder_that_is_a_link_to_another_machine_by_now() {
        use crate::daemon::inbox::place::tests::Watched;
        let home = TestHome::new("defined-confirmed-away").expect("a home of the test");
        let at = place::real(&Disk, home.folder()).expect("a folder of the test");
        let (away, near) = (at.join("away"), at.join("near"));
        for (n, folder) in [(1, &away), (2, &near)] {
            let text = format!("id = \"{}\"\nname = \"shop\"\n", project_id(n));
            write(folder, ".hive/project.toml", &text);
        }
        let clock = Arc::new(SimulatedClock::new(start()));
        let watched = Arc::new(Watched::with_links_away(std::slice::from_ref(&away)));
        let files = Arc::new(Resolves(Mutex::default(), Arc::clone(&watched)));
        let watching = Watching::load(
            &at.join("hive-home"),
            ids(),
            clock,
            Arc::clone(&files) as _,
            Arc::clone(&watched) as _,
            None,
        );
        watching.read_folders(&[away.clone(), away.join("part"), near.clone()]);
        let asked = std::mem::take(&mut *files.0.lock().expect("no test failed"));
        assert!(asked.contains(&near), "the premise: {asked:?}");
        // By its name, since Windows spells a path that it resolved in another way.
        let is_there = |path: &&PathBuf| path.iter().any(|name| name == "away");
        let there = asked.iter().find(is_there);
        assert_eq!(there, None);
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
        let read = watching.registry().repositories();
        let names: Vec<_> = read.iter().map(|checkout| checkout.file_name()).collect();
        assert_eq!(names, [near.file_name()]);
    }

    /// A file system of a test that resolves no folder, on a node of the system `0`.
    struct On(System);

    impl Resolve for On {
        fn system(&self) -> System {
            self.0
        }

        fn resolve(&self, _: &Folder) -> hive_store::ingest::places::Resolution {
            hive_store::ingest::places::Resolution::default()
        }
    }

    /// A session of the harness that Hive ships dials for, in a project, with no role.
    fn facts_of(project: ProjectId) -> Facts {
        use hive_core::id::{AgentId, RunId, SessionId, WorkspaceId};
        use hive_core::placement::{Placement, PlacementFields};

        Facts {
            session: SessionId::new(start(), [0x21; RANDOM_BYTES]),
            agent: AgentId::new(start(), [0x22; RANDOM_BYTES]),
            run: RunId::new(start(), [0x23; RANDOM_BYTES]),
            project,
            started_at: start(),
            role: None,
            found: Placement::new(PlacementFields::Observed {
                harness: "claude-code".parse().expect("a harness"),
                node: ids().node,
                workspace: WorkspaceId::new(start(), [0x24; RANDOM_BYTES]),
                model: None,
                effort: None,
                account: None,
            })
            .expect("an observed placement"),
        }
    }

    fn policy_of(given: OfRoutes) -> hive_router::contract::Policy {
        match given {
            OfRoutes::By(policy) => policy,
            other => panic!("{other:?} and no policy"),
        }
    }

    /// While files disagree about a project, each session is decided by its own request: by the way
    /// that gives it the lowest tier (`hive_router::rules::ways`). The home keeps `clients` and
    /// `play`, and a worktree of the shop says that its parent is `play`. A router file that never
    /// loaded in the checkout of the session makes it wait, and the reason names the file.
    #[test]
    fn a_session_whose_files_disagree_is_decided_by_its_own_request_or_waits_with_the_reason() {
        use hive_core::id::ReportedName;
        use hive_core::placement::Tier;
        use hive_core::spine::AgentRole;
        use hive_registry::file::Memory;
        use hive_router::rules::ways::Why;

        let [clients, play, shop] =
            [7, 8, 9].map(|number| project_id(number).parse::<ProjectId>().expect("an id"));
        let (memory, home) = (Memory::new(), Path::new("/home/hive"));
        let write = |file: PathBuf, text: String| memory.write(&file, text.as_bytes());
        let rules = |session: &str, worker: &str| {
            format!(
                "[default]\ntier = \"{session}\"\n\n[[rule]]\nname = \"look\"\n\
                 match = {{ kind = \"explore\" }}\ntier = \"{worker}\"\n"
            )
        };
        for (name, id, rules) in [
            ("clients", clients, rules("fast", "deep")),
            ("play", play, rules("max", "standard")),
        ] {
            let folder = home.join("projects").join(name);
            write(folder.join("project.toml"), format!("id = \"{id}\"\n"));
            write(folder.join("router.toml"), rules);
        }
        let declare = |checkout: &str, parent: &str| {
            let text = format!("id = \"{shop}\"\nname = \"shop\"\nparent = \"{parent}\"\n");
            let file = Path::new(checkout).join(".hive").join("project.toml");
            write(file, text);
        };
        let git = |checkout: &str| Path::new(checkout).join(".git");
        write(
            git("/work/shop").join("HEAD"),
            "ref: refs/heads/main\n".to_owned(),
        );
        write(
            git("/work/tree"),
            "gitdir: /work/shop/.git/worktrees/tree\n".to_owned(),
        );
        declare("/work/shop", "clients");
        declare("/work/tree", "clients");

        let unfiled = ids().unfiled;
        let session = facts_of(shop);
        let mut worker = session.clone();
        worker.role = Some(AgentRole::Reported {
            name: ReportedName::from_reported("Explore").expect("a name"),
        });
        let given = |facts: &Facts, checkout: &str| {
            let roots = [
                Root::Home(home.to_owned()),
                Root::Repository("/work/shop".into()),
                Root::Repository("/work/tree".into()),
            ];
            let snapshot = hive_registry::registry::load(&kinds::every(), &roots, &memory);
            let policies = Held::of(&Arc::new(snapshot), unfiled, &On(System::Linux));
            let folder = Folder::new(checkout.to_owned()).expect("a folder");
            policies.policy(facts, Some(&folder))
        };
        let tier = |facts: &Facts| {
            let policy = policy_of(given(facts, "/work/tree"));
            let tiered = hive_router::rules::matcher::matched(&policy, &request(facts));
            tiered.tier
        };
        assert_eq!((tier(&session), tier(&worker)), (Tier::Fast, Tier::Deep));
        declare("/work/tree", "play");
        assert_eq!(
            (tier(&session), tier(&worker)),
            (Tier::Fast, Tier::Standard),
            "the session by the way of clients, and the worker by the one of play"
        );

        let broken = Path::new("/work/tree").join(".hive").join("router.toml");
        write(broken.clone(), "[[rule]\n".to_owned());
        let why = Why::NeverLoaded {
            file: broken.display().to_string(),
        };
        assert_eq!(given(&session, "/work/tree"), OfRoutes::Waits(why));

        // A session that started before the folder had a project file is placed as before.
        let before = facts_of(unfiled);
        let policy = policy_of(given(&before, "/work/shop"));
        assert_eq!(policy.default, Tier::Standard, "the shipped file's");
        // Where that file does not load it waits, as does the session of the shop.
        let file = Path::new("/work/shop").join(".hive").join("project.toml");
        write(file.clone(), "id = \n".to_owned());
        let why = Why::Unknown {
            file: file.display().to_string(),
        };
        for facts in [&before, &session] {
            assert_eq!(given(facts, "/work/shop"), OfRoutes::Waits(why.clone()));
        }
    }

    /// The policies of a snapshot decide a session of a project by the router file of the checkout
    /// of its workspace alone, where the snapshot holds that checkout as a root (D15 of B19): the
    /// project `shop` has two checkouts, whose files name two default tiers, and a session in the
    /// second is placed by the second's. A checkout is known by the key of its spelling on the node
    /// of the home, so on Windows a checkout spelled in another case and with the other separator
    /// is the same checkout, and on Linux it is none. Where no checkout of the snapshot is named,
    /// the files of every checkout make one level, and the first checkout's default stands.
    #[test]
    fn the_policies_of_a_snapshot_take_the_router_file_of_the_checkout_of_the_workspace() {
        use hive_core::placement::Tier;
        use hive_registry::file::Memory;

        let shop: ProjectId = project_id(5).parse().expect("an id");
        let facts = facts_of(shop);
        let cases = [
            (
                System::Windows,
                ["C:\\work\\first", "C:\\work\\second"],
                [
                    ("C:\\work\\second", Tier::Deep),
                    ("c:/WORK/Second", Tier::Deep),
                    ("C:\\work\\first", Tier::Fast),
                    ("C:\\work\\third", Tier::Fast),
                ],
            ),
            (
                System::Linux,
                ["/work/first", "/work/second"],
                [
                    ("/work/second", Tier::Deep),
                    ("/work/Second", Tier::Fast),
                    ("/work/first", Tier::Fast),
                    ("/work/third", Tier::Fast),
                ],
            ),
        ];
        for (system, roots, asked) in cases {
            let memory = Memory::new();
            for (root, tier) in roots.iter().zip(["fast", "deep"]) {
                let checkout = Path::new(root);
                memory.write(
                    &checkout.join(".hive").join("project.toml"),
                    format!("id = \"{shop}\"\nname = \"shop\"\n").as_bytes(),
                );
                memory.write(
                    &checkout.join(".hive").join("router.toml"),
                    format!("[default]\ntier = \"{tier}\"\n").as_bytes(),
                );
            }
            let roots: Vec<Root> = roots
                .iter()
                .map(|root| Root::Repository(PathBuf::from(root)))
                .collect();
            let snapshot = Arc::new(hive_registry::registry::load(
                &kinds::every(),
                &roots,
                &memory,
            ));
            assert_eq!(snapshot.problems(), &[], "the files of the test load");
            let policies = Held::of(&snapshot, ids().unfiled, &On(system));
            for (checkout, tier) in asked {
                let folder = Folder::new(checkout.to_owned()).expect("a folder");
                let policy = policy_of(policies.policy(&facts, Some(&folder)));
                assert_eq!(policy.default, tier, "on {system:?}, in {checkout}");
                let own = (tier == Tier::Deep).then(|| Origin::Root(roots[1].clone()));
                assert_eq!(
                    Some(policy),
                    files::policy(&snapshot, shop, own.as_ref(), start()),
                    "the policy is the one that the files of the snapshot give"
                );
            }
            let policy = policy_of(policies.policy(&facts, None));
            assert_eq!(
                policy.default,
                Tier::Fast,
                "on {system:?}, with no checkout named, the first checkout's default stands"
            );
        }
    }
}
