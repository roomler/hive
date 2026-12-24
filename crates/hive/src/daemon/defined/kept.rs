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
//! folder of each checkout, the time since which it is one, and nothing of its files. It is no event: the log
//! says in which folder a session started and the top of its git checkout, and neither is always the folder whose
//! `.hive/` was read.
//!
//! The scan writes it, on its own thread and with no lock held, where the checkouts are others than the file
//! says, whole beside its place and then moved onto it. So a checkout is kept from the scan after its first
//! session on, and a write that failed is tried again by each scan and said once. A daemon that ends before
//! that scan keeps the checkout by its next session, and does not know that its file had not loaded.
//!
//! A checkout leaves the file only where its folder is surely gone: nothing stands there, and the folder above
//! it is there. A drive that is away, a folder that nobody may read and any other fault keep it. A mount whose
//! folder stays behind when it goes looks like a checkout that is gone: it comes back with the first scan that
//! finds it again, and after a restart with its next session.
//!
//! # Since when
//!
//! A session that started in a folder without a project file stays in the project for unfiled work, and is
//! placed as before once a file comes ([`super::Policied`]). One that started in a checkout whose file did not
//! load at that moment is filed there too, but the pins above its project are lost, so it waits. The time since
//! which a folder is a checkout tells the two apart ([`before`]). A checkout whose file did not load when it
//! came is one since ever: a session may have broken it before.
//!
//! # The start
//!
//! The start gives the registry each kept checkout, a few side by side, and waits [`WITHIN`] for them at the
//! most. One that did not answer by then is added when it does, and until then its files are not known: a
//! parent that it declares is declared by nobody, for which a launch waits. It holds up neither the start nor
//! a scan, since it is no root yet. A session that starts below a kept checkout has it added before its run is
//! filed, whether its project file is still there or not.
//!
//! Where the home has no such file, as at the first start of this build, or it does not read, the first turn of
//! the scans asks for the checkout of each folder that the log records on this node (`workspace.recorded`), and
//! the file is written then. So it is where the file is not of its form, too long, or not the person's own: that
//! is said and stops no start, and the file is set aside as [`ASIDE_FILE`] and not written over. The log does not
//! know a checkout that lost its project file, so what waited for that file waits no more.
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
//! back, and places that never answer hold up no other checkout for longer than a few scans.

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
use hive_core::id::{NodeId, ProjectId};
use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling};
use hive_core::time::{Duration as Span, Timestamp};
use hive_registry::file::{Files, Root, Standing};
use hive_registry::kinds::project::{self, ProjectPath};
use hive_registry::registry::{CheckoutRead, Origin, ReadCheckout, Registry, Snapshot};
use hive_router::rules::stood::Stood;
use hive_store::contract::{Entry, Reader};
use hive_store::ingest::places::Resolve;
use serde::{Deserialize, Serialize};

use super::Watching;
use super::moves::{self, Answered, Places};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::home::{NotOwn, held_by_none, read_own, write_own_file};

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
const WITHIN: Duration = Duration::from_secs(2);

/// How many kept checkouts a start or a scan asks for at a time. Each scan asks for as many again, so that
/// those that do not answer hold up the others for no longer than a few scans.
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
    /// The project that its file declared.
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
fn ever() -> Timestamp {
    Timestamp::from_unix_millis(0).expect("the first time")
}

/// When a checkout is asked for again that gave no answer at `now`.
fn after_a_while(now: Timestamp) -> Timestamp {
    (u64::try_from(AGAIN.as_millis()).ok())
        .and_then(|while_| Span::from_millis(while_).ok())
        .and_then(|while_| now.checked_add(while_))
        .unwrap_or(Timestamp::MAX)
}

/// Whether `checkout` was one before `started`.
pub(super) fn before(since: &Since, checkout: &Path, started: Timestamp) -> bool {
    let since = since.lock().unwrap_or_else(PoisonError::into_inner);
    since.get(checkout).is_some_and(|since| *since < started)
}

/// Notes that `checkout` is one since `now`, where it is not known since before, or since ever where its
/// file did not load in `snapshot`, the one with which it came.
pub(super) fn came(since: &Since, checkout: &Path, now: Timestamp, snapshot: &Snapshot) {
    let origin = Origin::Root(Root::Repository(checkout.to_owned()));
    let loads = project::project_of(snapshot, &origin).is_some();
    (since.lock().unwrap_or_else(PoisonError::into_inner))
        .entry(checkout.to_owned())
        .or_insert_with(|| if loads { now } else { ever() });
}

/// The kept checkouts that the registry does not have yet, by their canonical folders, each with the time
/// from which it is asked for, or `None` while it is.
pub(super) type Remembered = Arc<Mutex<BTreeMap<PathBuf, Option<Timestamp>>>>;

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
}

/// The log that fills the file, and the person's folder.
struct Filling {
    reader: Mutex<Box<dyn Reader>>,
    person: Option<PathBuf>,
    /// Whether a file stands there that could not be read, which each scan reads again first.
    unread: bool,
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

fn locked(remembered: &Remembered) -> MutexGuard<'_, BTreeMap<PathBuf, Option<Timestamp>>> {
    remembered.lock().unwrap_or_else(PoisonError::into_inner)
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
    locked(remembered).remove(checkout);
}

/// What gives the registry the kept checkouts, on threads of its own.
#[derive(Clone)]
struct Looking {
    registry: Arc<Mutex<Registry>>,
    files: Arc<dyn Files>,
    places: Arc<dyn Resolve>,
    clock: Arc<dyn Clock>,
    /// The folder of the file that names the checkouts, as the system resolves it.
    beside: Folder,
    remembered: Remembered,
    added: Arc<AtomicU64>,
    /// The checkouts that were read and are to be added.
    read: Arc<Mutex<Vec<(PathBuf, CheckoutRead)>>>,
    /// Held by the thread that adds them.
    adding: Arc<Mutex<()>>,
}

/// What became of a remembered checkout that was asked for.
enum Looked {
    /// It is a root, or it is surely gone.
    Settled,
    /// It was read, and is to be added.
    Read(Box<CheckoutRead>),
    /// It is asked for again later.
    Later,
}

impl Looking {
    /// Asks for each remembered checkout whose time came, one after the other.
    fn go(&self) {
        let now = self.clock.now();
        let next = || {
            let mut remembered = locked(&self.remembered);
            let due = |from: &Option<Timestamp>| from.is_some_and(|from| from <= now);
            let (checkout, from) = remembered.iter_mut().find(|(_, from)| due(from))?;
            *from = None;
            Some(checkout.clone())
        };
        while let Some(checkout) = next() {
            match self.look(&checkout) {
                Looked::Settled => remembered_no_more(&self.remembered, &checkout),
                Looked::Read(read) => {
                    self.those_read().push((checkout, *read));
                    self.add_those_read();
                }
                Looked::Later => {
                    if let Some(from) = locked(&self.remembered).get_mut(&checkout) {
                        *from = Some(after_a_while(self.clock.now()));
                    }
                }
            }
        }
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
            for _ in added.iter().filter(|added| added.new) {
                self.added.fetch_add(1, Ordering::SeqCst);
            }
            for checkout in checkouts {
                remembered_no_more(&self.remembered, &checkout);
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
            Way::To(_, Stands::Folder) => {
                match Registry::read_repository(&self.registry, checkout, self.files.as_ref()) {
                    ReadCheckout::New(read) => Looked::Read(read),
                    ReadCheckout::Root(_) => Looked::Settled,
                }
            }
            Way::Nothing if is_gone(self.files.as_ref(), checkout) => Looked::Settled,
            Way::Nothing | Way::To(..) | Way::Elsewhere => Looked::Later,
        }
    }
}

/// The folders of the node `node` that the log records and that resolved then, each once.
fn recorded(reader: &dyn Reader, node: NodeId) -> io::Result<Vec<Folder>> {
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
                && recorded.resolved.is_some()
            {
                folders.insert(recorded.folder.as_str().to_owned(), recorded.folder.clone());
            }
        }
        if !page.more {
            return Ok(folders.into_values().collect());
        }
        after = page.until;
    }
}

impl Watching {
    /// Keeps the checkouts of the registry in the home, and gives it those that the home kept (the module
    /// doc). Where the home has none that read, the scans fill the file from the log of `reader`, for the
    /// person whose folder is `person`.
    pub fn keeping(
        mut self,
        said: &Diagnostics,
        reader: impl FnOnce() -> Box<dyn Reader>,
        person: Option<PathBuf>,
    ) -> Self {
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
        let kept = match found {
            Found::Kept(kept) => Some(kept),
            _ => None,
        };
        self.keeping = Some(Keeping {
            said: said.clone(),
            fill: kept.is_none().then(|| Filling {
                reader: Mutex::new(reader()),
                person,
                unread,
            }),
            written: None,
            broken,
            failed: false,
        });
        if let Some(kept) = kept {
            self.remember(kept);
        }
        self.ask_and_wait();
        // What the start gave is in the world that the hub is made with.
        self.given = self.added.load(Ordering::SeqCst);
        self
    }

    /// Asks for the remembered checkouts, and waits [`WITHIN`] at the most until each gave an answer.
    fn ask_and_wait(&self) {
        // Nobody sends: the channel closes with the last look.
        if self.ask_for_the_kept().recv_timeout(WITHIN) != Err(mpsc::RecvTimeoutError::Disconnected)
        {
            let (all, silent) = {
                let remembered = locked(&self.remembered);
                let asked = remembered.values().filter(|from| from.is_none());
                (remembered.len(), asked.count())
            };
            let mut line = format!(
                "hive daemon: {silent} kept checkouts did not answer yet, and the files of each are read once it does"
            );
            if all > silent {
                line += &format!("; still to be asked: {}", all - silent);
            }
            self.say(line);
        }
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
        locked(&self.remembered).extend(kept.keys().map(|one| (one.clone(), Some(ever()))));
        if let Some(keeping) = &mut self.keeping {
            keeping.written = Some(contents.clone());
        }
        (self.moves).take(Places::clone(&contents.places), contents.answers);
    }

    /// The home as the system resolves it, beside which what its file names is asked for.
    fn beside(&self) -> Option<Folder> {
        let home = self.files.canonical(&self.home);
        folder(home.as_ref().unwrap_or(&self.home))
    }

    /// Asks for the remembered checkouts whose time came, a few side by side, each on a thread of its own.
    /// What it gives closes with the last answer.
    pub(super) fn ask_for_the_kept(&self) -> mpsc::Receiver<()> {
        let (looks, all) = mpsc::channel();
        let now = self.clock.now();
        let due = |from: &&Option<Timestamp>| from.is_some_and(|from| from <= now);
        let waiting = locked(&self.remembered).values().filter(due).count();
        if waiting == 0 {
            return all;
        }
        let Some(beside) = self.beside() else {
            return all;
        };
        let looking = Looking {
            registry: Arc::clone(&self.registry),
            files: Arc::clone(&self.files),
            places: Arc::clone(&self.places),
            clock: Arc::clone(&self.clock),
            beside,
            remembered: Arc::clone(&self.remembered),
            added: Arc::clone(&self.added),
            read: Arc::default(),
            adding: Arc::default(),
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

    /// Reads the file again where it could not be read, and fills the registry from the log where the home
    /// kept nothing that reads, before a scan. It gives the line for a file that could not be read until now,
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
                    self.ask_and_wait();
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
        match (said, self.beside()) {
            (Ok(folders), Some(beside)) => {
                let checkouts = self.checkouts(filling.person);
                for folder in folders {
                    if let Some(folder) = self.places.resolve_named(&folder, &beside).resolved {
                        checkouts.below(&folder);
                    }
                }
            }
            // A home whose folder is no text names no folder beside it, and its checkouts come by sessions.
            (Ok(_), None) => {}
            (Err(error), _) => {
                self.say(format!(
                    "hive daemon: the log does not say the checkouts, and each scan asks it again: {error}"
                ));
                self.fill_later(filling);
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

    /// Writes the file where the checkouts are others than it says, after a scan.
    pub(super) fn keep(&mut self) {
        let Some(keeping) = (self.keeping.as_mut()).filter(|keeping| keeping.fill.is_none()) else {
            return;
        };
        // The remembered ones are asked for on their own threads alone, since one may not answer.
        let mut held: BTreeSet<PathBuf> = locked(&self.remembered).keys().cloned().collect();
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
        // A confirmation writes the file as well.
        let mut shared = (self.moves.held.lock()).unwrap_or_else(PoisonError::into_inner);
        let held = Contents::of(held, Arc::clone(&shared.places), shared.answers.clone());
        shared.checkouts = Some(held.checkouts.clone());
        if keeping.written.as_ref() == Some(&held) {
            return;
        }
        let aside = if keeping.broken {
            set_aside(&self.home)
        } else {
            Ok(())
        };
        keeping.broken = aside.is_err();
        match aside.and_then(|()| write(&self.home, &held)) {
            Ok(()) => {
                keeping.written = Some(held);
                keeping.failed = false;
            }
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
        "hive daemon: {} does not name the checkouts of the start before, so they are taken from the log, and it is set aside as {ASIDE_FILE}. A checkout that has no project file any more is not known by the log, and work there does not wait for the file: {why}",
        place.display()
    )
}

/// The project file of a checkout, wherever it stands.
pub(super) fn project_file(checkout: &Path) -> PathBuf {
    (Root::Repository(checkout.to_owned()).folder()).join("project.toml")
}

/// Sets a file aside that names no checkouts, where it is still there.
fn set_aside(home: &Path) -> io::Result<()> {
    let (place, aside) = (home.join(CHECKOUTS_FILE), home.join(ASIDE_FILE));
    held_by_none(&place)?;
    match std::fs::rename(place, aside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn folder(checkout: &Path) -> Option<Folder> {
    Folder::new(checkout.to_str()?).ok()
}

pub(super) fn write(home: &Path, contents: &Contents) -> io::Result<()> {
    let text = serde_json::to_vec(&contents.form()).map_err(io::Error::other)?;
    if text.len() > FILE_MOST {
        return Err(io::Error::other(format!(
            "{} checkouts are more than the file takes",
            contents.checkouts.len()
        )));
    }
    // On Windows a move onto a file waits for a program that holds it, and the scans with it.
    held_by_none(&home.join(CHECKOUTS_FILE))?;
    write_own_file(home, CHECKOUTS_FILE, &text).map(|_| ())
}

#[cfg(test)]
pub(super) mod tests;
