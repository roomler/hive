//! The checkouts of the registry over a restart: the home keeps which checkouts are roots, so that a
//! start of the daemon reads the project files that the daemon before it read.
//!
//! A checkout becomes a root where a session starts in it, and only where it has a project file then. A
//! daemon that started again would so know less than the one before it, and place work otherwise:
//!
//! - a checkout that lost its project file while the daemon ran leaves the project of its sessions unknown,
//!   and their launches wait (`hive_router::rules::files`). After a restart it would be no root, and the
//!   installation's file alone would place them, without the pins of the projects above;
//! - a project whose parent is declared in another checkout would wait until a session starts there, though
//!   every file is right.
//!
//! # Where it is kept
//!
//! In [`CHECKOUTS_FILE`], a file of the home beside `daemon.json`, readable by its owner alone. It holds the
//! folder of each checkout, the time since which it is one, the id of the project that its file declared last, and
//! nothing else of its files. It is no event: the log
//! says in which folder a session started and the top of its git checkout, and neither is always the folder whose
//! `.hive/` was read.
//!
//! The scan writes it, on its own thread, where the checkouts are others than the file says. While it does, and
//! while a confirmation of the person is written, a lock of the writes alone is held (`moves::Moves::writing`): each
//! worker and each launch asks for the places, and none waits for the disk. It is written whole beside its place and
//! then moved onto it. So a checkout is kept from the scan after its first session on, and a write that failed is tried again
//! by each scan and said once. A daemon that ends before that scan keeps the checkout by its next session, and does
//! not know that its file had not loaded. A file that goes while the daemon runs is written again by the next scan. Where
//! the home itself went, or another stands at its path, nothing is written: the daemon stops then
//! (`listen/standing.rs`), and the file there is another daemon's.
//!
//! A checkout leaves the file only where its folder is surely gone: nothing stands there, and the folder above
//! it is there. A drive that is away, a folder that nobody may read and any other fault keep it. A mount whose
//! folder stays behind when it goes looks like a checkout that is gone: it comes back with the first scan that
//! finds it again, and after a restart with its next session. So one on a share, or on a drive that never comes back,
//! stays in the file for good, and where the file would pass its bound no other checkout is kept any more, which the
//! daemon says.
//!
//! What waited for the files of a checkout that is gone is asked again without it: after a restart its project is
//! one that no file declares. A checkout whose folder goes while the daemon runs is a root until that ends, and holds
//! no work from the next scan on either (`super::gone_in`), as after a restart.
//!
//! # Since when
//!
//! A session that started in a folder without a project file stays in the project for unfiled work, and is
//! placed as before once a file comes ([`super::Policied`]). One that started in a checkout whose file did not
//! load at that moment is filed there too, but the pins above its project are lost, so it waits. The time since
//! which a folder is a checkout tells the two apart ([`noted`]). A checkout whose file did not load when it
//! came is one since ever: a session may have broken it before. So is one whose project had no place in the tree then,
//! as where its file disagrees with another one: the session that brought it is filed as unfiled work as well, and the
//! pins above its project would be lost.
//!
//! # The start
//!
//! The start gives the registry each kept checkout, a few side by side, and with a worktree its main checkout, to
//! whose file the one of the worktree gives way: the two come in one snapshot, so that no project is given the place
//! that the worktree alone says. It binds its port first, so that a hook
//! that comes meanwhile is held and not lost, and then waits [`WITHIN`] for them at the most. One that did not
//! answer by then is added when it does. It holds up neither the start nor a scan, since it is no root yet. A
//! session that starts below a kept checkout has it added before its run is filed, whether its project file is
//! still there or not.
//!
//! Until a kept checkout is a root its files are not known, and nobody takes that for a folder without a checkout.
//! Work in it waits, and so does work whose project no file declares and which it declared last ([`awaited`]). The
//! reason names its project file. The start says how many such checkouts it could not read. A project whose parent
//! it declares waits as one whose parent nobody declares. Other work does not wait for it, so a session that
//! starts meanwhile in a folder that only the file of such a checkout names is filed as unfiled work, and stays
//! there.
//!
//! Where the home has no such file, as at the first start of this build, or it does not read, the first turn of
//! the scans asks for the checkout of each folder that the log records on this node (`workspace.recorded`), on the
//! same threads, and waits [`WITHIN`] once. The file is written once each folder was asked for, whether it
//! answered or not. A checkout of one that answers later is kept from the next scan on, and that of one that never
//! does comes with its next session. The daemon says so where the log has folders and the file is missing. A
//! folder that never answers keeps its thread too, so a dead mount with many of them holds a thread for each, and
//! the file is written after a quarter as many scans. Where the log does not read either, that is said once, and
//! work whose project no file declares waits until it does. The log fills the file as well where that is not of
//! its form, too long, or not the person's own: that is said and stops no start, and the file is set aside as
//! [`ASIDE_FILE`] and not written over. The log does not know a checkout that lost its project file, nor which
//! project one declared, nor where the projects stood, so what waited for one of these waits no more.
//!
//! A file that the system does not let the daemon read, as one that another program holds for a moment, may
//! still name such a checkout. So nothing is written: the daemon says it once, and each scan reads the file
//! again until it reads or is gone. Until then all work waits, since nobody knows
//! whether the file of a checkout is lost ([`super::Policied`]).
//!
//! # What the file may name
//!
//! The file names folders, and the daemon asks for none on another machine because of it: each is asked for
//! beside the home alone, through the links on its way (`hive_core::place::links`), and so is a folder that the
//! log records. A checkout on a share stays in the file, and is a root again with its next session, whose
//! program works there already. Until then a project whose parent it declares waits.
//!
//! A checkout that did not answer, or of which nobody can say whether it is there, is asked for again a minute
//! after its last answer ([`AGAIN`]), on threads of their own. So a drive that comes back brings its checkouts
//! back. A checkout that never answers keeps its thread. Each scan asks for [`SIDE_BY_SIDE`] more, so with forty of
//! them on a dead mount the one behind them is known after ten scans.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError, mpsc};
use std::time::Duration;

use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::project_moves::{ConfirmMove, MoveAccepted};
use hive_core::clock::Clock;
use hive_core::event::{Data, Kind as _, KindName, ReadEvent, workspace};
use hive_core::id::{NodeId, ProjectId, WorkspaceId};
use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling};
use hive_core::time::{Duration as Span, Timestamp};
use hive_registry::file::{Files, Root, Standing, repository_of};
use hive_registry::kinds::project::{self, ProjectPath};
use hive_registry::registry::{CheckoutRead, Origin, ReadCheckout, Registry, Snapshot};
use hive_router::rules::stood::Stood;
use hive_store::contract::{Entry, Reader};
use hive_store::ingest::places::Resolve;
use serde::{Deserialize, Serialize};

use super::Watching;
use super::moves::{self, Answered, Places};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::home::{NotOwn, held_by_none, read_own, write_in_its_home};
use crate::daemon::placing::files::Worktrees;

/// The name of the file of the home that keeps the checkouts.
pub const CHECKOUTS_FILE: &str = "checkouts.json";

/// The name under which a [`CHECKOUTS_FILE`] that names no checkouts is set aside, in the place of an earlier
/// one.
const ASIDE_FILE: &str = "checkouts.json.broken";

/// The version of the form of [`CHECKOUTS_FILE`].
const VERSION: u32 = 1;

/// The most bytes of [`CHECKOUTS_FILE`] that a start reads and a scan writes: some ten thousand checkouts.
const FILE_MOST: usize = 1024 * 1024;

/// How long a start waits for the kept checkouts.
pub(super) const WITHIN: Duration = Duration::from_secs(2);

/// How many kept checkouts a start or a scan asks for at a time. Each scan asks for as many again, so that
/// those that do not answer hold up the others for a scan each time.
const SIDE_BY_SIDE: usize = 4;

/// How long after its last answer a kept checkout is asked for again, of which nobody could say.
const AGAIN: Duration = Duration::from_secs(60);

/// How many events of the log are read at a time.
const PAGE: NonZeroUsize = NonZeroUsize::new(1_000).expect("a page of events");

/// What [`CHECKOUTS_FILE`] holds.
#[derive(Debug, Serialize, Deserialize)]
struct KeptCheckouts {
    version: u32,
    checkouts: Vec<KeptCheckout>,
    /// The place of each project ([`super::moves`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    projects: Vec<KeptProject>,
    /// The last answers to confirmations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    answers: Vec<KeptAnswer>,
}

/// One checkout of the file.
#[derive(Debug, Serialize, Deserialize)]
struct KeptCheckout {
    folder: Folder,
    since: Timestamp,
    /// The project that its file declared last, where one loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<ProjectId>,
}

/// The place that a project had: its path and the projects above it, nearest first.
#[derive(Debug, Serialize, Deserialize)]
struct KeptProject {
    project: ProjectId,
    path: String,
    above: Vec<ProjectId>,
}

/// A confirmation and its answer.
#[derive(Debug, Serialize, Deserialize)]
struct KeptAnswer {
    command: AnyUuid,
    sent: ConfirmMove,
    path: Option<String>,
}

/// What the file holds.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Contents {
    /// The checkouts, each with the time since which it is one.
    pub(super) checkouts: BTreeMap<PathBuf, Timestamp>,
    /// Where the projects stood.
    pub(super) places: Arc<Places>,
    /// The last answers to confirmations.
    pub(super) answers: VecDeque<Answered>,
}

impl Contents {
    /// What is written of these parts: no checkout whose project the person let go.
    pub(super) fn of(
        mut checkouts: BTreeMap<PathBuf, Timestamp>,
        places: Arc<Places>,
        answers: VecDeque<Answered>,
    ) -> Self {
        checkouts.retain(|checkout, _| !places.let_go(checkout));
        Self {
            checkouts,
            places,
            answers,
        }
    }

    /// The form of the file, which has no checkout whose folder is no text.
    fn form(&self) -> KeptCheckouts {
        KeptCheckouts {
            version: VERSION,
            checkouts: (self.checkouts.iter())
                .filter_map(|(one, since)| {
                    Some(KeptCheckout {
                        folder: folder(one)?,
                        since: *since,
                        project: self.places.declared.get(one).copied(),
                    })
                })
                .collect(),
            projects: (self.places.stood.iter())
                .map(|(project, stood)| KeptProject {
                    project: *project,
                    path: moves::text(&stood.path),
                    above: stood.above.clone(),
                })
                .collect(),
            answers: (self.answers.iter())
                .map(|one| KeptAnswer {
                    command: one.answer.command,
                    sent: one.sent.clone(),
                    path: one.answer.path.clone(),
                })
                .collect(),
        }
    }

    /// What a file of the form says, or `None` where a project has no path.
    fn read(form: KeptCheckouts) -> Option<Self> {
        let mut contents = Self::default();
        let mut places = Places::default();
        for one in form.checkouts {
            let checkout = PathBuf::from(one.folder.as_str());
            if let Some(project) = one.project {
                places.declared.insert(checkout.clone(), project);
            }
            contents.checkouts.insert(checkout, one.since);
        }
        for one in form.projects {
            let path = ProjectPath::new(&one.path)?;
            let above = one.above;
            places.stood.insert(one.project, Stood { path, above });
        }
        contents.places = Arc::new(places);
        contents.answers = (form.answers.into_iter())
            .map(|one| Answered {
                answer: MoveAccepted {
                    command: one.command,
                    project: one.sent.project,
                    path: one.path,
                },
                sent: one.sent,
            })
            .collect();
        Some(contents)
    }
}

/// Since when each checkout is one, by its canonical folder.
pub(super) type Since = Arc<Mutex<BTreeMap<PathBuf, Timestamp>>>;

/// The time of a checkout that is one since ever.
pub(super) fn ever() -> Timestamp {
    Timestamp::from_unix_millis(0).expect("the first time")
}

/// When a checkout is asked for again that gave no answer at `now`.
fn after_a_while(now: Timestamp) -> Timestamp {
    (u64::try_from(AGAIN.as_millis()).ok())
        .and_then(|while_| Span::from_millis(while_).ok())
        .and_then(|while_| now.checked_add(while_))
        .unwrap_or(Timestamp::MAX)
}

/// Whether what gave no answer is asked for again at `now`, after a clock that was set back as well.
fn is_due(from: Timestamp, now: Timestamp) -> bool {
    from <= now || from > after_a_while(now)
}

/// Since when `checkout` is one, or `None` where nobody noted it.
pub(super) fn noted(since: &Since, checkout: &Path) -> Option<Timestamp> {
    let since = since.lock().unwrap_or_else(PoisonError::into_inner);
    since.get(checkout).copied()
}

/// Notes that `checkout` is one since `now`, where it is not known since before, or since ever where its
/// file did not load in `snapshot`, the one with which it came, or the tree of that one leaves its project out.
pub(super) fn came(since: &Since, checkout: &Path, now: Timestamp, snapshot: &Snapshot) {
    let origin = Origin::Root(Root::Repository(checkout.to_owned()));
    // The tree is made of every file, so it is made only for a checkout that nobody noted yet.
    let has_a_place = || {
        project::project_of(snapshot, &origin).is_some_and(|project| {
            let tree = project::tree(snapshot);
            tree.projects.iter().any(|one| one.id == project)
        })
    };
    (since.lock().unwrap_or_else(PoisonError::into_inner))
        .entry(checkout.to_owned())
        .or_insert_with(|| if has_a_place() { now } else { ever() });
}

/// Notes the checkouts of `snapshot` that nobody noted yet, for whoever added some and does not know which. A call of
/// a worker does, which has the registry read the main checkout and those above (`placing/files.rs`).
pub(super) fn came_unnamed(
    since: &Since,
    remembered: &Remembered,
    now: Timestamp,
    snapshot: &Snapshot,
) {
    let roots = snapshot.roots();
    let is_root = |one: &Path| roots.contains(&Root::Repository(one.to_owned()));
    let new: Vec<&PathBuf> = {
        let known = since.lock().unwrap_or_else(PoisonError::into_inner);
        let checkouts = roots.iter().filter_map(|root| match root {
            Root::Repository(checkout) => Some(checkout),
            _ => None,
        });
        checkouts.filter(|one| !known.contains_key(*one)).collect()
    };
    for checkout in new {
        came(since, checkout, now, snapshot);
    }
    for checkout in away(remembered).keys().filter(|one| is_root(one)) {
        remembered_no_more(remembered, checkout);
    }
}

/// The kept checkouts that the registry does not have yet, by their canonical folders. Whoever takes them has them
/// as they stood then.
pub(super) type Remembered = Arc<Mutex<Arc<BTreeMap<PathBuf, Away>>>>;

/// A kept checkout that the registry does not have yet.
#[derive(Clone, Debug)]
pub(super) struct Away {
    /// The time from which it is asked for, or `None` while it is.
    from: Option<Timestamp>,
    /// The key of its spelling on the node.
    key: String,
}

/// The checkout of `away` with the key `key`.
pub(super) fn away_at<'a>(away: &'a BTreeMap<PathBuf, Away>, key: &str) -> Option<&'a Path> {
    let (checkout, _) = away.iter().find(|(_, one)| one.key == key)?;
    Some(checkout)
}

/// The project file for which work waits: that of the checkout `own` of `away` in which it runs, or of the one that
/// `declared` gives `project`, which no file declares now.
pub(super) fn awaited(
    away: &BTreeMap<PathBuf, Away>,
    declared: &BTreeMap<PathBuf, ProjectId>,
    own: Option<&Path>,
    project: Option<ProjectId>,
) -> Option<String> {
    let declares =
        |checkout: &&Path| project.is_some() && declared.get(*checkout).copied() == project;
    let declared = || away.keys().map(PathBuf::as_path).find(declares);
    let checkout = own.or_else(declared)?;
    Some(file_of(checkout))
}

/// The project file of `checkout`.
fn file_of(checkout: &Path) -> String {
    let folder = Root::Repository(checkout.to_owned()).folder();
    folder.join("project.toml").display().to_string()
}

/// The project file of each checkout of `away`, with the project that `declared` gives it. One to which it gives none is
/// left out.
pub(super) fn unread(
    away: &BTreeMap<PathBuf, Away>,
    declared: &BTreeMap<PathBuf, ProjectId>,
) -> Vec<(ProjectId, String)> {
    let checkouts = away.keys();
    let of_projects = checkouts.filter_map(|one| Some((*declared.get(one)?, file_of(one))));
    of_projects.collect()
}

/// The keeping of the checkouts of a [`Watching`].
pub(super) struct Keeping {
    said: Diagnostics,
    /// What the file holds, or `None` where it is to be written whatever the checkouts are.
    written: Option<Contents>,
    /// Where the checkouts are to come from, while the home gave none that read. Nothing is written until then.
    fill: Option<Filling>,
    /// Whether a file stands in its place that names no checkouts, and is set aside before the next write.
    broken: bool,
    /// Whether the last write failed, which is said once.
    failed: bool,
    /// What closes with the last answer that the start asked for.
    asked: Mutex<Option<mpsc::Receiver<()>>>,
    /// How long it waits for the answers: [`WITHIN`], and longer in a test whose disk answers them all.
    within: Duration,
}

/// The folders of the log whose checkouts are asked for, where the home kept none.
#[derive(Default)]
pub(super) struct Recorded {
    /// Those that no thread took yet.
    left: VecDeque<Folder>,
    /// How many were taken and gave no answer yet.
    silent: usize,
    /// The checkouts that hold those that were taken.
    met: BTreeSet<PathBuf>,
}

/// The log that fills the file.
struct Filling {
    reader: Mutex<Box<dyn Reader>>,
    /// Whether the home has no file, which is said where the log records a folder.
    missing: bool,
    /// Whether a file stands there that could not be read, which each scan reads again first.
    unread: bool,
    /// Whether the log did not say the folders, which is said once.
    failed: bool,
}

/// What stands in the place of the file.
enum Found {
    Kept(Contents),
    Nothing,
    /// It is no file of this form, or not the person's own.
    Broken(String),
    /// It could not be read, and may name any checkout.
    Unread(String),
}

fn read(home: &Path) -> Found {
    let bytes = match read_own(&home.join(CHECKOUTS_FILE), FILE_MOST) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Found::Nothing,
        Err(error) if NotOwn::of(&error).is_some() => return Found::Broken(error.to_string()),
        Err(error) => return Found::Unread(error.to_string()),
    };
    match serde_json::from_slice::<KeptCheckouts>(&bytes) {
        Ok(kept) if kept.version == VERSION => Contents::read(kept).map_or_else(
            || Found::Broken("a project has no path".to_owned()),
            Found::Kept,
        ),
        Ok(kept) => Found::Broken(format!("it has the form {}", kept.version)),
        // The words of the reader may repeat what the file holds.
        Err(error) => Found::Broken(format!("line {} is not of its form", error.line())),
    }
}

/// Whether a checkout is surely gone (the module doc).
fn is_gone(files: &dyn Files, checkout: &Path) -> bool {
    let nothing = |path| matches!(files.standing(path), Err(error) if error.kind() == io::ErrorKind::NotFound);
    let above = |path| matches!(files.standing(path), Ok(Standing::Folder));
    nothing(checkout) && checkout.parent().is_some_and(above)
}

/// Whether the folder of a checkout gives no answer and is not surely gone either, as one whose drive is away.
pub(super) fn is_silent(files: &dyn Files, checkout: &Path) -> bool {
    !matches!(files.standing(checkout), Ok(Standing::Folder)) && !is_gone(files, checkout)
}

fn locked(remembered: &Remembered) -> MutexGuard<'_, Arc<BTreeMap<PathBuf, Away>>> {
    remembered.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The kept checkouts that the registry does not have yet, as they stand now.
pub(super) fn away(remembered: &Remembered) -> Arc<BTreeMap<PathBuf, Away>> {
    Arc::clone(&locked(remembered))
}

/// The kept checkout nearest above `folder` that the registry was not given yet.
pub(super) fn nearest(remembered: &Remembered, folder: &Path) -> Option<PathBuf> {
    let kept = locked(remembered);
    let mut above = folder.ancestors();
    above
        .find(|above| kept.contains_key(*above))
        .map(Path::to_owned)
}

/// Notes that the registry has `checkout`, or that it is gone.
pub(super) fn remembered_no_more(remembered: &Remembered, checkout: &Path) {
    let mut remembered = locked(remembered);
    if remembered.contains_key(checkout) {
        Arc::make_mut(&mut remembered).remove(checkout);
    }
}

/// What gives the registry the kept checkouts and those of the log, on threads of its own.
#[derive(Clone)]
struct Looking {
    registry: Arc<Mutex<Registry>>,
    files: Arc<dyn Files>,
    places: Arc<dyn Resolve>,
    clock: Arc<dyn Clock>,
    /// The folder of the file that names the checkouts, as the system resolves it.
    beside: Folder,
    remembered: Remembered,
    recorded: Arc<Mutex<Recorded>>,
    since: Since,
    home: PathBuf,
    person: Option<PathBuf>,
    added: Arc<AtomicU64>,
    gone: Arc<AtomicU64>,
    known: Arc<Worktrees>,
    /// The checkouts that were read and are to be added.
    read: Arc<Mutex<Vec<(PathBuf, CheckoutRead)>>>,
    /// Held by the thread that adds them.
    adding: Arc<Mutex<()>>,
}

/// What became of a remembered checkout that was asked for.
enum Looked {
    /// It is a root.
    Settled,
    /// It is surely gone.
    Gone,
    /// It was read, behind its main checkouts, and all are to be added.
    Read(Vec<(PathBuf, CheckoutRead)>),
    /// It is asked for again later.
    Later,
}

impl Looking {
    /// Asks for each remembered checkout whose time came, one after the other, and then for the folders of the
    /// log.
    fn go(&self) {
        while let Some(checkout) = self.next_kept() {
            match self.look(&checkout) {
                Looked::Settled => remembered_no_more(&self.remembered, &checkout),
                Looked::Gone => {
                    remembered_no_more(&self.remembered, &checkout);
                    self.gone.fetch_add(1, Ordering::SeqCst);
                }
                Looked::Read(read) => {
                    self.those_read().extend(read);
                    self.add_those_read();
                }
                Looked::Later => self.again(&checkout, after_a_while(self.clock.now())),
            }
        }
        while let Some(folder) = self.next_recorded() {
            self.look_above(&folder);
            asked_of(&self.recorded).silent -= 1;
        }
    }

    /// The next remembered checkout whose time came, which is asked for from now on.
    fn next_kept(&self) -> Option<PathBuf> {
        let now = self.clock.now();
        let due = |away: &Away| away.from.is_some_and(|from| is_due(from, now));
        let mut remembered = locked(&self.remembered);
        let checkout = (remembered.iter().find(|(_, away)| due(away)))?.0.clone();
        if let Some(away) = Arc::make_mut(&mut remembered).get_mut(&checkout) {
            away.from = None;
        }
        Some(checkout)
    }

    /// Notes from when a remembered checkout is asked for again.
    fn again(&self, checkout: &Path, from: Timestamp) {
        if let Some(away) = Arc::make_mut(&mut locked(&self.remembered)).get_mut(checkout) {
            away.from = Some(from);
        }
    }

    fn next_recorded(&self) -> Option<Folder> {
        let mut recorded = asked_of(&self.recorded);
        let folder = recorded.left.pop_front()?;
        recorded.silent += 1;
        Some(folder)
    }

    /// Asks for the checkout that holds a folder of the log, and reads it.
    fn look_above(&self, folder: &Folder) {
        let files = self.files.as_ref();
        let above = || {
            let there = self.places.resolve_named(folder, &self.beside).resolved?;
            let canonical = files.canonical(Path::new(there.as_str())).ok()?;
            matches!(files.standing(&canonical), Ok(Standing::Folder)).then_some(())?;
            repository_of(files, &canonical, &self.home, self.person.as_deref())
        };
        let Some(checkout) = above() else {
            return;
        };
        if !asked_of(&self.recorded).met.insert(checkout.clone()) {
            return;
        }
        if let Some(read) = self.read(&checkout) {
            self.those_read().extend(read);
            self.add_those_read();
        }
    }

    /// Reads a checkout that stands behind the main checkouts of its worktree, or gives `None` where it is a root.
    fn read(&self, checkout: &Path) -> Option<Vec<(PathBuf, CheckoutRead)>> {
        let files = self.files.as_ref();
        let reads = |one: &Path| match Registry::read_repository(&self.registry, one, files) {
            ReadCheckout::New(read) => Some((one.to_owned(), *read)),
            ReadCheckout::Root(_) => None,
        };
        let own = reads(checkout)?;
        let by = (files, self.places.as_ref());
        let mains = super::mains_at(by, checkout, &self.home, self.person.as_deref());
        let read = mains.iter().filter_map(|main| reads(main)).chain([own]);
        Some(read.collect())
    }

    fn those_read(&self) -> MutexGuard<'_, Vec<(PathBuf, CheckoutRead)>> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds the checkouts that were read to the registry, all together, since each add makes one snapshot of
    /// every file. While one thread adds, the others go on reading, and it takes what they read as well.
    fn add_those_read(&self) {
        while !self.those_read().is_empty() {
            let _adding = match self.adding.try_lock() {
                Ok(adding) => adding,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                // That thread looks again once it added.
                Err(TryLockError::WouldBlock) => return,
            };
            let read = std::mem::take(&mut *self.those_read());
            let (checkouts, read): (Vec<_>, Vec<_>) = read.into_iter().unzip();
            let added = Registry::add_read(&self.registry, read, self.files.as_ref());
            let now = self.clock.now();
            for (checkout, added) in checkouts.iter().zip(&added) {
                if added.new {
                    self.added.fetch_add(1, Ordering::SeqCst);
                }
                came(&self.since, checkout, now, &added.snapshot);
                remembered_no_more(&self.remembered, checkout);
                // The first call of a worker then asks for none of them.
                self.known.meets(self.files.as_ref(), checkout);
            }
        }
    }

    /// Asks for one kept checkout, and reads it where its folder is there. Nothing on another machine is asked
    /// for (the module doc, What the file may name).
    fn look(&self, checkout: &Path) -> Looked {
        let system = self.places.system();
        let Some(named) = folder(checkout) else {
            return Looked::Later;
        };
        let way = Spelling::of(system, &named).way(&Spelling::of(system, &self.beside), &|path| {
            self.places.stands(path)
        });
        match way {
            Way::To(_, Stands::Folder) => self.read(checkout).map_or(Looked::Settled, Looked::Read),
            Way::Nothing if is_gone(self.files.as_ref(), checkout) => Looked::Gone,
            Way::Nothing | Way::To(..) | Way::Elsewhere => Looked::Later,
        }
    }
}

fn asked_of(recorded: &Mutex<Recorded>) -> MutexGuard<'_, Recorded> {
    recorded.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder of the home as the system resolves it, or `None` where it is no text.
fn beside(files: &dyn Files, home: &Path) -> Option<Folder> {
    let resolved = files.canonical(home);
    folder(resolved.as_deref().unwrap_or(home))
}

/// The folder to which the one leads now that the log records with the id `named` on the node `here`, asked for
/// beside the home as every folder of the log is (the module doc, What the file may name). `None` where it does
/// not resolve, and where a link took the place of the folder since: the key of the spelling was that of the folder
/// itself, so no link was on the way then, and it leads to a folder with another key now. A person who was shown the
/// folder did not mean that one. The key and not the text says it, so that a harness which wrote `/` or another case
/// is no link, and a folder whose name got another case is the same one.
///
/// So a folder that moved, with a link left at its old place, is not reached by its old spelling, also for a session
/// that started through that link: the log keeps the first record of each spelling alone.
///
/// A log that does not read is one without the record, so a launch there is refused.
pub(super) fn led(
    log: &dyn Reader,
    (named, here): (WorkspaceId, NodeId),
    (files, home): (&dyn Files, &Path),
    places: &dyn Resolve,
) -> Option<Folder> {
    let mut recorded = recorded(log, here).ok()?.into_iter();
    let (folder, was) = recorded.find(|(folder, _)| folder.workspace(here) == named)?;
    let beside = beside(files, home)?;
    let now = places.resolve_named(&folder, &beside).resolved?;
    let key = |one: &Folder| Spelling::of(places.system(), one).key().to_owned();
    (key(&folder) != key(&was) || key(&now) == key(&was)).then_some(now)
}

/// The folders of the node `node` that the log records and that resolved then, each once, with what the system
/// made of it.
fn recorded(reader: &dyn Reader, node: NodeId) -> io::Result<BTreeMap<Folder, Folder>> {
    let kind =
        KindName::try_from(workspace::Recorded::NAME.to_owned()).map_err(io::Error::other)?;
    let mut folders = BTreeMap::new();
    let mut after = None;
    loop {
        let page = reader
            .of_kind(&kind, after.as_ref(), PAGE)
            .map_err(io::Error::other)?;
        for entry in page.entries {
            if let Entry::Event(stored) = entry
                && let ReadEvent::Read(event) = &stored.event
                && event.node == node
                && let Data::WorkspaceRecorded(recorded) = &event.data
                && let Some(resolved) = &recorded.resolved
            {
                folders.insert(recorded.folder.clone(), resolved.clone());
            }
        }
        if !page.more {
            return Ok(folders);
        }
        after = page.until;
    }
}

impl Watching {
    /// Keeps the checkouts of the registry in the home, and asks for those that the home kept (the module
    /// doc), for which [`Watching::known`] waits. Where the home has none that read, the scans fill the file from
    /// the log of `reader`.
    pub fn keeping(mut self, said: &Diagnostics, reader: impl FnOnce() -> Box<dyn Reader>) -> Self {
        let found = read(&self.home);
        let place = self.home.join(CHECKOUTS_FILE);
        match &found {
            Found::Kept(_) | Found::Nothing => {}
            Found::Broken(why) => said.say(broken_line(&place, why)),
            Found::Unread(why) => said.say(format!(
                "hive daemon: {} cannot be read, so the checkouts of the start before are not known yet. All work waits until then, since nobody knows where its project stood. Nothing is written over the file, and each scan reads it again: {why}",
                place.display()
            )),
        }
        let unread = matches!(found, Found::Unread(_));
        self.unread.store(unread, Ordering::SeqCst);
        let broken = matches!(found, Found::Broken(_));
        let missing = matches!(found, Found::Nothing);
        let kept = match found {
            Found::Kept(kept) => Some(kept),
            _ => None,
        };
        self.keeping = Some(Keeping {
            said: said.clone(),
            fill: kept.is_none().then(|| Filling {
                reader: Mutex::new(reader()),
                missing,
                unread,
                failed: false,
            }),
            written: None,
            broken,
            failed: false,
            asked: Mutex::default(),
            within: WITHIN,
        });
        if let Some(kept) = kept {
            self.remember(kept);
        }
        let asked = self.ask_for_the_kept();
        if let Some(keeping) = &mut self.keeping {
            keeping.asked = Mutex::new(Some(asked));
        }
        self
    }

    /// Takes what the home keeps, for a command line, which writes nothing there, and waits `within` at the most until
    /// each kept checkout gave an answer. While the file cannot be read all work waits, as in the daemon. Where there
    /// is none of its form, nothing is taken from the log.
    pub(super) fn recall(&mut self, within: Duration) {
        match read(&self.home) {
            Found::Kept(kept) => {
                self.remember(kept);
                let _ = self.ask_for_the_kept().recv_timeout(within);
            }
            Found::Unread(_) => self.unread.store(true, Ordering::SeqCst),
            Found::Nothing | Found::Broken(_) => {}
        }
    }

    /// Waits [`WITHIN`] at the most until each kept checkout gave an answer that the start asked for. What the
    /// files define is asked for after it.
    pub fn known(&mut self) {
        let asked = (self.keeping.as_mut()).and_then(|keeping| {
            let asked = keeping.asked.get_mut();
            asked.unwrap_or_else(PoisonError::into_inner).take()
        });
        if let Some(asked) = asked {
            self.wait_for(&asked);
        }
        self.say_away();
        // What the start gave is in the world that the hub is made with.
        self.given = self.added.load(Ordering::SeqCst);
        self.gone.store(0, Ordering::SeqCst);
    }

    /// Says how many kept checkouts were asked for and could not be read, and names the first.
    fn say_away(&self) {
        let (now, kept) = (self.clock.now(), away(&self.remembered));
        let later = |away: &Away| away.from.is_some_and(|from| !is_due(from, now));
        let mut later = kept.iter().filter(|(_, away)| later(away));
        if let Some((first, _)) = later.next() {
            self.say(format!(
                "hive daemon: {} kept checkouts cannot be read, as on a drive that is away or on another machine, the first of them {}. Work in one of them waits until it is read, and so does the work of a project that no other file declares",
                1 + later.count(),
                first.display()
            ));
        }
    }

    /// Waits for the answers that were asked for, [`WITHIN`] at the most outside a test, and says how many
    /// did not come.
    fn wait_for(&self, asked: &mpsc::Receiver<()>) {
        // Nobody sends: the channel closes with the last look.
        let within = (self.keeping.as_ref()).map_or(WITHIN, |keeping| keeping.within);
        if asked.recv_timeout(within) == Err(mpsc::RecvTimeoutError::Disconnected) {
            return;
        }
        let kept = away(&self.remembered);
        let silent = kept.values().filter(|away| away.from.is_none()).count();
        let (folders, left) = {
            let recorded = asked_of(&self.recorded);
            (recorded.silent, recorded.left.len())
        };
        let left = left + (kept.len() - silent);
        let mut line = if folders > 0 {
            format!(
                "hive daemon: {folders} folders of the log did not answer yet, and the checkout of each is read once it does"
            )
        } else {
            format!(
                "hive daemon: {silent} kept checkouts did not answer yet, and the files of each are read once it does. Work in one of them waits until then, and so does the work of a project that one of them declared"
            )
        };
        if left > 0 {
            line += &format!("; still to be asked: {left}");
        }
        self.say(line);
    }

    /// Takes what the file held. A checkout that came since is one since the earlier time.
    fn remember(&mut self, contents: Contents) {
        let kept = &contents.checkouts;
        {
            let mut since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
            for (checkout, kept) in kept {
                let since = since.entry(checkout.clone()).or_insert(*kept);
                *since = (*since).min(*kept);
            }
        }
        let system = self.places.system();
        let away = kept.keys().filter_map(|checkout| {
            let away = Away {
                from: Some(ever()),
                key: Spelling::of(system, &folder(checkout)?).key().to_owned(),
            };
            Some((checkout.clone(), away))
        });
        Arc::make_mut(&mut locked(&self.remembered)).extend(away);
        if let Some(keeping) = &mut self.keeping {
            keeping.written = Some(contents.clone());
        }
        (self.moves).take(Places::clone(&contents.places), contents.answers);
    }

    /// The home as the system resolves it, beside which what its file names is asked for.
    fn beside(&self) -> Option<Folder> {
        beside(self.files.as_ref(), &self.home)
    }

    /// Asks for the remembered checkouts whose time came and for the folders of the log, a few side by side, each
    /// on a thread of its own. What it gives closes with the last answer.
    pub(super) fn ask_for_the_kept(&self) -> mpsc::Receiver<()> {
        let (looks, all) = mpsc::channel();
        let now = self.clock.now();
        let due = |away: &&Away| away.from.is_some_and(|from| is_due(from, now));
        let kept = locked(&self.remembered).values().filter(due).count();
        let waiting = kept + asked_of(&self.recorded).left.len();
        if waiting == 0 {
            return all;
        }
        let Some(looking) = self.looking() else {
            return all;
        };
        for _ in 0..waiting.min(SIDE_BY_SIDE) {
            let (looking, looks) = (looking.clone(), looks.clone());
            let look = move || {
                let _looks = looks;
                looking.go();
            };
            // A thread that does not start leaves its part to the others and to the next scan.
            let _ = std::thread::Builder::new()
                .name("hive-checkouts".to_owned())
                .spawn(look);
        }
        all
    }

    /// What asks for the checkouts, or `None` where the folder of the home is no text, beside which nothing can be
    /// named.
    fn looking(&self) -> Option<Looking> {
        Some(Looking {
            registry: Arc::clone(&self.registry),
            files: Arc::clone(&self.files),
            places: Arc::clone(&self.places),
            clock: Arc::clone(&self.clock),
            beside: self.beside()?,
            remembered: Arc::clone(&self.remembered),
            recorded: Arc::clone(&self.recorded),
            since: Arc::clone(&self.since),
            home: self.home.clone(),
            person: self.person.clone(),
            added: Arc::clone(&self.added),
            gone: Arc::clone(&self.gone),
            known: Arc::clone(&self.known),
            read: Arc::default(),
            adding: Arc::default(),
        })
    }

    /// The line for the kept checkouts that turned out to be gone since the scan before, whose work is asked for
    /// again.
    pub(super) fn gone(&self) -> Option<String> {
        let gone = self.gone.swap(0, Ordering::SeqCst);
        (gone > 0).then(|| {
            format!("hive daemon: {gone} kept checkouts are gone, and work does not wait for their files any more")
        })
    }

    /// Reads the file again where it could not be read, and has the checkouts of the log asked for where the home
    /// kept nothing that reads, before a scan. No folder is asked for on this thread, which waits [`WITHIN`] once at
    /// the most. It gives the line for a file that could not be read until now,
    /// after which work that waited for it is asked for again.
    pub(super) fn fill(&mut self) -> Option<String> {
        let mut filling = (self.keeping.as_mut()).and_then(|keeping| keeping.fill.take())?;
        let mut line = None;
        if filling.unread {
            match read(&self.home) {
                Found::Kept(kept) => {
                    let line = format!(
                        "hive daemon: {CHECKOUTS_FILE} is read now, and names {} checkouts",
                        kept.checkouts.len()
                    );
                    self.remember(kept);
                    // The work that waited is placed once the checkouts are roots.
                    self.wait_for(&self.ask_for_the_kept());
                    self.unread.store(false, Ordering::SeqCst);
                    return Some(line);
                }
                Found::Unread(_) => {
                    self.fill_later(filling);
                    return None;
                }
                Found::Nothing => {
                    line = Some(format!(
                        "hive daemon: {CHECKOUTS_FILE} is gone, so the checkouts are taken from the log"
                    ));
                }
                Found::Broken(why) => {
                    line = Some(broken_line(&self.home.join(CHECKOUTS_FILE), &why));
                    if let Some(keeping) = &mut self.keeping {
                        keeping.broken = true;
                    }
                }
            }
            filling.unread = false;
        }
        let said = {
            let reader = (filling.reader.get_mut()).unwrap_or_else(PoisonError::into_inner);
            recorded(reader.as_ref(), self.ids.node)
        };
        match said {
            Ok(folders) => {
                if filling.failed && line.is_none() {
                    line = Some("hive daemon: the log says the checkouts now".to_owned());
                }
                if filling.missing && !folders.is_empty() {
                    self.say(format!(
                        "hive daemon: the home has no {CHECKOUTS_FILE}, so the checkouts are taken from the folders of the log. A checkout that has no project file any more is not known by the log, and work there does not wait for the file. Nor does the log know where the projects stood, so one that waited for your word waits no more"
                    ));
                }
                // A home whose folder is no text names no folder beside it, and its checkouts come by sessions.
                if self.beside().is_some() {
                    asked_of(&self.recorded).left.extend(folders.into_keys());
                    self.wait_for(&self.ask_for_the_kept());
                }
            }
            Err(error) => {
                if !std::mem::replace(&mut filling.failed, true) {
                    self.say(format!(
                        "hive daemon: the log does not say the checkouts either, and each scan asks it again. Work whose project no file declares waits until then: {error}"
                    ));
                }
                self.fill_later(filling);
                self.unread.store(true, Ordering::SeqCst);
                return line;
            }
        }
        self.unread.store(false, Ordering::SeqCst);
        line
    }

    fn say(&self, line: String) {
        if let Some(keeping) = &self.keeping {
            keeping.said.say(line);
        }
    }

    fn fill_later(&mut self, filling: Filling) {
        if let Some(keeping) = &mut self.keeping {
            keeping.fill = Some(filling);
        }
    }

    /// Writes the file where the checkouts are others than it says or where it is not there, after a scan, once each
    /// folder of the log was asked for.
    pub(super) fn keep(&mut self) {
        let Some(keeping) = (self.keeping.as_mut()).filter(|keeping| keeping.fill.is_none()) else {
            return;
        };
        if !asked_of(&self.recorded).left.is_empty() {
            return;
        }
        // The remembered ones are asked for on their own threads alone, since one may not answer.
        let mut held: BTreeSet<PathBuf> = away(&self.remembered).keys().cloned().collect();
        let roots = (self.registry.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .repositories();
        held.extend((roots.into_iter()).filter(|root| !is_gone(self.files.as_ref(), root)));
        // A folder that is no text cannot be written, and comes with its next session.
        held.retain(|checkout| folder(checkout).is_some());
        let held: BTreeMap<PathBuf, Timestamp> = {
            let since = self.since.lock().unwrap_or_else(PoisonError::into_inner);
            let of = |checkout: &PathBuf| since.get(checkout).copied().unwrap_or_else(ever);
            held.into_iter()
                .map(|one| (one.clone(), of(&one)))
                .collect()
        };
        let place = self.home.join(CHECKOUTS_FILE);
        let missing = matches!(std::fs::symlink_metadata(place), Err(error) if error.kind() == io::ErrorKind::NotFound);
        // A confirmation writes the file as well. The places are held for the copy alone, since each worker and each
        // launch asks for them.
        let _alone = (self.moves.writing.lock()).unwrap_or_else(PoisonError::into_inner);
        let held = {
            let mut shared = (self.moves.held.lock()).unwrap_or_else(PoisonError::into_inner);
            let held = Contents::of(held, Arc::clone(&shared.places), shared.answers.clone());
            shared.checkouts = Some(held.checkouts.clone());
            held
        };
        if keeping.written.as_ref() == Some(&held) && !missing {
            return;
        }
        let stands = self.stands.as_ref();
        let aside = if keeping.broken {
            set_aside(&self.home, stands)
        } else {
            Ok(())
        };
        keeping.broken = aside.is_err();
        match aside.and_then(|()| write(&self.home, &held, stands)) {
            Ok(()) => {
                keeping.written = Some(held);
                keeping.failed = false;
            }
            // The daemon says that its home went, and stops.
            Err(_) if !stands() => {}
            Err(error) if !std::mem::replace(&mut keeping.failed, true) => {
                keeping.said.say(format!(
                    "hive daemon: the checkouts are not kept in {CHECKOUTS_FILE}, and each scan tries again: {error}"
                ));
            }
            Err(_) => {}
        }
    }
}

/// What the daemon says of a file that names no checkouts.
fn broken_line(place: &Path, why: &str) -> String {
    format!(
        "hive daemon: {} does not name the checkouts of the start before, so they are taken from the log, and it is set aside as {ASIDE_FILE}. A checkout that has no project file any more is not known by the log, and work there does not wait for the file. Nor does the log know where the projects stood, so one that waited for your word waits no more: {why}",
        place.display()
    )
}

/// The project file of a checkout, wherever it stands.
pub(super) fn project_file(checkout: &Path) -> PathBuf {
    (Root::Repository(checkout.to_owned()).folder()).join("project.toml")
}

/// Sets a file aside that names no checkouts, where it is still there and `stands` says that the home is the
/// daemon's.
fn set_aside(home: &Path, stands: &dyn Fn() -> bool) -> io::Result<()> {
    let (place, aside) = (home.join(CHECKOUTS_FILE), home.join(ASIDE_FILE));
    held_by_none(&place)?;
    if !stands() {
        return Err(io::ErrorKind::NotFound.into());
    }
    match std::fs::rename(place, aside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn folder(checkout: &Path) -> Option<Folder> {
    Folder::new(checkout.to_str()?).ok()
}

/// Writes the file, where `stands` says that the home is the daemon's.
pub(super) fn write(home: &Path, contents: &Contents, stands: &dyn Fn() -> bool) -> io::Result<()> {
    let text = serde_json::to_vec(&contents.form()).map_err(io::Error::other)?;
    if text.len() > FILE_MOST {
        return Err(io::Error::other(format!(
            "{} checkouts are more than the file takes",
            contents.checkouts.len()
        )));
    }
    // On Windows a move onto a file waits for a program that holds it, and the scans with it.
    held_by_none(&home.join(CHECKOUTS_FILE))?;
    write_in_its_home(home, CHECKOUTS_FILE, &text, stands).map(|_| ())
}

#[cfg(test)]
pub(super) mod tests;
