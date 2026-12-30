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
//! folder of each checkout, the time since which it is one, the id of the project that its file declared last, when its
//! folder went where it did, and nothing else of its files. It is no event: the log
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
//! A checkout leaves the file only some time after its folder is surely gone: nothing stands there, and the folder above
//! it is there. What was seen to go so stays gone where the folder above it goes later, as an emptied folder of worktrees
//! does. A drive that is away, a folder that nobody may read and any other fault keep it. A mount whose
//! folder stays behind when it goes looks like a checkout that is gone, and is one again with the first scan that finds
//! its project file. So one on a share, or on a drive that never comes back, stays in the file for good, and where the
//! file would pass its bound no other checkout is kept any more, which the daemon says.
//!
//! # A checkout whose folder is gone
//!
//! It holds no work of a project from the next scan on (`super::gone_in`): what waited for its files is asked again
//! without it. It holds the sessions alone that are filed under no project and began while it was a checkout
//! ([`Times::hold`]): before its folder went, by the time of the scan that saw it, and after it came. Nobody knows the
//! pins above their work, and each could move the folder away to end its own wait.
//!
//! It holds them after a restart as well, since a session that has the token of the daemon can have it stop. So the
//! file still names the checkout, with the time at which a scan found it gone, and a start makes it a root as it was one
//! before. What the file says does not name the sessions: the log does, by the folder and by the time at which each
//! began.
//!
//! - **Until when.** While one of these sessions lives, and then for thirty days ([`RESUMED_WITHIN_MS`]): one that
//!   ended goes on where it is resumed. The hub is asked for them, at most once a minute and only where a checkout is
//!   gone. It forgets a session a day after its end, so a checkout stays for thirty days after its folder went, whether
//!   it knows one or not. Where the hub cannot say it, as before it read the log, everything stays: not known is not
//!   gone. Nor does the start alone forget one.
//! - **How many.** Where more than [`GONE_MOST`] are gone, those leave the file first whose sessions ended first, and
//!   the daemon says so. One with a session that lives stays whatever their number, until the file is full, which the
//!   daemon says as well.
//! - **A plain folder in its place**, one without a project file, is none of the checkout: a session that begins there
//!   after the folder went does not wait for that. What began before goes on as while nothing stood there. Where the
//!   folder goes and comes between two scans, nobody saw it gone, and the checkout is one that lost its project file.
//! - **A project file in its place** makes it a checkout again, since the same time as before, whether the file loads or
//!   not. A session that began in a plain folder there before the file came waits from then on. A file that nobody may read
//!   does not, since nobody knows then what stands there, and nor does something else by the name of the file or of a
//!   folder above it. The project that it declared before stays kept, so where the new file names another one the person
//!   is asked for their word ([`super::moves`]).
//! - **The word of the person** that its project is gone ends it at once ([`super::moves`]).
//!
//! The daemon says it of each such checkout that holds a session which lives. Whoever can write the files of the home
//! can take the entry out, or the session out of the log, and nothing here holds against that.
//!
//! # A link in its place
//!
//! A session can put a link in the place of its folder, to another checkout or to a copy of its own. The registry and
//! each of its snapshots hold two roots that lead to one folder for one, by the name that came first. So the gone checkout
//! does not depend on being a root: what is noted of it ([`Since`]) is written to the file, and asked by the door by the
//! checkout's own name, whether the registry has it or not ([`displaced`]).
//!
//! A start makes no checkout a root by the name of a link. It reads what the link leads to by its own name, where that
//! has a project file, so the roots are the same in whichever order the threads come to them. That one is a checkout
//! since the earlier time of the two. Where the link leads to no checkout, the one in whose place it stands is gone
//! since then, as where nothing stands there. A scan looks at each such place again, and makes the checkout a root
//! once no link is there any more. Of a link to another machine nothing is asked, and nothing of one that a repository
//! holds, as where a pull put it there: `hive_registry::file::Whose` says which those are. The checkout is gone while
//! such a link is there, and the first scan that sees it says so, with the link and the repository
//! ([`Watching::behind_links`]). That holds of a root on another machine as well, which the registry reads there.
//!
//! Work of a project in the place of a checkout goes by the one to which a link of the person there leads
//! (`super::Held::holder`). Each of the two is known by its own name, whichever the registry has: one that is no root and is
//! not gone, or that gave no answer yet, has work wait for its file. Where the link leads, each look at a checkout notes
//! ([`Moves::notes`]), at a start and in a scan, and the file keeps it. The policies go by the note and ask nothing
//! themselves. Where nobody knows it for a moment, as where a mark of a repository gives no answer or the drive of the link
//! is away, it leads where it led: work that waits for a file there goes on waiting, over a start as well. After a start,
//! and while the drive behind the link is away, the other work there may wait too, until the file system answers. Each scan
//! asks again, and what it finds is news.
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
//! beside the home alone, by the way on which no link of a repository is followed ([`reached`]), and so is a folder
//! that the log records. A checkout on a share stays in the file, and is a root again with its next session, whose
//! program works there already. Until then a project whose parent it declares waits.
//!
//! A checkout that did not answer, or of which nobody can say whether it is there, is asked for again a minute
//! after its last answer ([`AGAIN`]), on threads of their own. So a drive that comes back brings its checkouts
//! back. A checkout that never answers keeps its thread. Each scan asks for [`SIDE_BY_SIDE`] more, so with forty of
//! them on a dead mount the one behind them is known after ten scans.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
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
use hive_core::place::{Folder, Spelling, System};
use hive_core::time::{Duration as Span, Timestamp};
use hive_registry::file::{
    Files, Item, LinkOf, MARKS, Reached, Root, Stamp, Standing, repository_of,
};
use hive_registry::kinds::project::{self, ProjectPath};
use hive_registry::problem::printable;
use hive_registry::registry::{CheckoutRead, Origin, ReadCheckout, Registry, Snapshot};
use hive_router::rules::stood::Stood;
use hive_store::contract::{Entry, Reader};
use hive_store::ingest::places::Resolve;
use serde::{Deserialize, Serialize};

use super::Watching;
use super::moves::{self, Answered, Moves, Places};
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

/// How long the file names a checkout whose folder is gone after the last of its sessions ended, in milliseconds: thirty
/// days. The end of a session says nothing: one can post its end, wait and be resumed, and goes on with the start that
/// it had. Claude Code keeps a conversation for thirty days by default, and nothing resumes one that it no longer has.
/// One that ends `lost`, since nobody saw it for a day, can be resumed as well.
const RESUMED_WITHIN_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The most checkouts whose folder is gone that the file names, but for those that hold a session which lives. Every scan
/// asks for the place of each.
const GONE_MOST: usize = 100;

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
    /// When a scan found its folder gone. A build that does not know it passes over it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gone: Option<Timestamp>,
    /// Until when the file names it then ([`Went::until`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<Timestamp>,
    /// Where a link of the person in its place leads ([`Places::led`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    leads: Option<Folder>,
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
    /// The checkouts, each with its times.
    pub(super) checkouts: BTreeMap<PathBuf, Times>,
    /// Where the projects stood.
    pub(super) places: Arc<Places>,
    /// The last answers to confirmations.
    pub(super) answers: VecDeque<Answered>,
}

impl Contents {
    /// What is written of these parts: no checkout whose project the person let go.
    pub(super) fn of(
        mut checkouts: BTreeMap<PathBuf, Times>,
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
                .filter_map(|(one, times)| {
                    Some(KeptCheckout {
                        folder: folder(one)?,
                        since: times.since,
                        project: self.places.declared.get(one).copied(),
                        gone: times.went.map(|went| went.at),
                        until: times.went.and_then(|went| went.until),
                        leads: self.places.led.get(one).and_then(|to| folder(to)),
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
            if let Some(leads) = one.leads {
                (places.led).insert(checkout.clone(), PathBuf::from(leads.as_str()));
            }
            let until = one.until;
            let times = Times {
                since: one.since,
                went: one.gone.map(|at| Went { at, until }),
            };
            contents.checkouts.insert(checkout, times);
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

/// Since when each checkout is one, and when its folder went, by its canonical folder.
pub(super) type Since = Arc<Mutex<BTreeMap<PathBuf, Times>>>;

/// The times of a checkout.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Times {
    /// Since when it is one.
    pub(super) since: Timestamp,
    /// When its folder went, where it is gone and no project file came back since.
    pub(super) went: Option<Went>,
}

impl From<Timestamp> for Times {
    fn from(since: Timestamp) -> Self {
        Self { since, went: None }
    }
}

impl Times {
    /// Whether a checkout that is gone, or that is no root, holds a session that is filed under no project and began at
    /// `began`: one that began while it was a checkout. One of which nobody knows when it began may have.
    pub(super) fn hold(&self, began: Option<Timestamp>) -> bool {
        let is_before = |began: Timestamp| self.went.is_none_or(|went| began <= went.at);
        began.is_none_or(|began| self.since < began && is_before(began))
    }
}

/// A checkout that is gone with its folder.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) struct Went {
    /// When a scan found it so.
    pub(super) at: Timestamp,
    /// Until when the file names it, or `None` while a session of it lives or nobody asked for them yet.
    pub(super) until: Option<Timestamp>,
}

/// A session that is filed under no project, as the tree of the hub has it.
#[derive(Clone, Debug)]
pub struct Unfiled {
    /// The folders on this node that it was in, or `None` where nobody knows one of them, as where the log leaves a value
    /// out of it.
    pub folders: Option<Vec<Folder>>,
    /// When it began.
    pub began: Timestamp,
    /// When it ended, where it did.
    pub ended: Option<Timestamp>,
}

fn times_of(since: &Since) -> MutexGuard<'_, BTreeMap<PathBuf, Times>> {
    since.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time of a checkout that is one since ever.
pub(super) fn ever() -> Timestamp {
    Timestamp::from_unix_millis(0).expect("the first time")
}

/// The time `millis` after `from`.
fn later(from: Timestamp, millis: u64) -> Timestamp {
    (Span::from_millis(millis).ok())
        .and_then(|span| from.checked_add(span))
        .unwrap_or(Timestamp::MAX)
}

/// When a checkout is asked for again that gave no answer at `now`.
fn after_a_while(now: Timestamp) -> Timestamp {
    later(now, u64::try_from(AGAIN.as_millis()).unwrap_or(u64::MAX))
}

/// Whether what gave no answer is asked for again at `now`, after a clock that was set back as well.
fn is_due(from: Timestamp, now: Timestamp) -> bool {
    from <= now || from > after_a_while(now)
}

/// The times of `checkout`, or `None` where nobody noted it.
pub(super) fn times(since: &Since, checkout: &Path) -> Option<Times> {
    times_of(since).get(checkout).copied()
}

/// Since when `checkout` is one, or `None` where nobody noted it.
pub(super) fn noted(since: &Since, checkout: &Path) -> Option<Timestamp> {
    Some(times(since, checkout)?.since)
}

/// When a scan found that `checkout` is gone with its folder, where no project file came back since.
pub(super) fn went(since: &Since, checkout: &Path) -> Option<Timestamp> {
    Some(times(since, checkout)?.went?.at)
}

/// The home and the folder of the person, whose `.hive` make no checkout.
pub(super) type Not<'a> = (&'a Path, Option<&'a Path>);

/// Whether the folder `at` is a checkout by its project file, and that one reads. It need not load. A file or a link in
/// the place of its folders is none, and of one that nobody may read nobody knows it.
fn has_its_file(files: &dyn Files, (home, person): Not<'_>, at: &Path) -> bool {
    let file = project_file(at);
    let reads = || match files.standing(&file) {
        Ok(Standing::File(_)) => files.read_here(&file).is_ok(),
        // The registry says where it leads, and nobody follows it here.
        Ok(Standing::Link(_)) => true,
        Ok(Standing::Folder) | Err(_) => false,
    };
    repository_of(files, at, home, person).as_deref() == Some(at) && reads()
}

/// Whether `checkout` was gone with its folder and has a project file now ([`has_its_file`]).
pub(super) fn is_back(since: &Since, files: &dyn Files, not: Not<'_>, checkout: &Path) -> bool {
    went(since, checkout).is_some() && has_its_file(files, not, checkout)
}

/// Notes that `checkout` is one again where that is so ([`is_back`]), and says whether it was so.
pub(super) fn came_back(since: &Since, files: &dyn Files, not: Not<'_>, checkout: &Path) -> bool {
    let is_back = is_back(since, files, not, checkout);
    if is_back {
        stands_again(since, checkout);
    }
    is_back
}

fn stands_again(since: &Since, checkout: &Path) {
    if let Some(times) = times_of(since).get_mut(checkout) {
        times.went = None;
    }
}

/// Notes that `checkout` is gone with its folder since `now`, where that was not known before.
fn is_gone_since(since: &Since, checkout: &Path, now: Timestamp) {
    let mut since = times_of(since);
    let times = (since.entry(checkout.to_owned())).or_insert_with(|| Times::from(ever()));
    times.went.get_or_insert(Went {
        at: now,
        until: None,
    });
}

/// The checkouts that are noted and are no roots, by `is_root`, nor among those that gave no answer yet: the folder of
/// each is gone and a link stands in its place, so that the registry has what that leads to (the module doc, A link in
/// its place).
pub(super) fn displaced(
    since: &Since,
    away: &BTreeMap<PathBuf, Away>,
    is_root: impl Fn(&Path) -> bool,
) -> Vec<(PathBuf, Times)> {
    let since = times_of(since);
    let is_one = |checkout: &Path| !is_root(checkout) && !away.contains_key(checkout);
    let displaced = since.iter().filter(|(checkout, _)| is_one(checkout));
    (displaced.map(|(checkout, times)| (checkout.clone(), *times))).collect()
}

/// Notes that `checkout` is one since `now`, where it is not known since before, or since ever where its
/// file did not load in `snapshot`, the one with which it came, or the tree of that one leaves its project out. The
/// registry has it as `root`, by another name where a link leads there.
pub(super) fn came(
    since: &Since,
    checkout: &Path,
    now: Timestamp,
    (root, snapshot): (&Root, &Snapshot),
) {
    let origin = Origin::Root(root.clone());
    // The tree is made of every file, so it is made only for a checkout that nobody noted yet.
    let has_a_place = || {
        project::project_of(snapshot, &origin).is_some_and(|project| {
            let tree = project::tree(snapshot);
            tree.projects.iter().any(|one| one.id == project)
        })
    };
    times_of(since)
        .entry(checkout.to_owned())
        .or_insert_with(|| Times::from(if has_a_place() { now } else { ever() }));
}

/// Notes that `checkout` leads to `root`, which the registry has, as where a session moved its checkout and left a link, or
/// where a folder got another case. The root is one since the earlier time of the two then, or a start would end the wait
/// of that session in the new place, which was no checkout when it began.
fn is_one_with(since: &Since, checkout: &Path, root: &Root) {
    let Root::Repository(root) = root else {
        return;
    };
    let mut since = times_of(since);
    if let Some(known) = since.get(checkout).map(|times| times.since) {
        let times = (since.entry(root.clone())).or_insert_with(|| Times::from(known));
        times.since = times.since.min(known);
    }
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
        let known = times_of(since);
        let checkouts = roots.iter().filter_map(|root| match root {
            Root::Repository(checkout) => Some(checkout),
            _ => None,
        });
        checkouts.filter(|one| !known.contains_key(*one)).collect()
    };
    for checkout in new {
        let root = Root::Repository(checkout.clone());
        came(since, checkout, now, (&root, snapshot));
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

/// The project file of `checkout`, as the reason of a wait names it.
pub(super) fn file_of(checkout: &Path) -> String {
    project_file(checkout).display().to_string()
}

/// The project file of each checkout of `away`, with the project to which `declared` holds it. That is not the one that
/// the file names while the person has yet to say that the project moved. One that is held to none is left out.
pub(super) fn unread(
    away: &BTreeMap<PathBuf, Away>,
    declared: &BTreeMap<PathBuf, ProjectId>,
) -> Vec<(ProjectId, String)> {
    let of_project = |one: &PathBuf| Some((*declared.get(one)?, file_of(one)));
    away.keys().filter_map(of_project).collect()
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
    /// When the hub said last which sessions are filed under no project.
    heard: Option<Timestamp>,
    /// The checkouts that are gone with their folder and that the file names no more, since their time is over.
    over: BTreeSet<PathBuf>,
    /// Those of which it was said that they hold a session which lives.
    told: BTreeSet<PathBuf>,
    /// Whether more are gone with their folder than the file names, which is said once.
    is_full: bool,
    /// How long it waits for the answers: [`WITHIN`], and longer in a test whose disk answers them all.
    within: Duration,
}

/// The folders of the log whose checkouts are asked for, where the home kept none.
#[derive(Default)]
pub(super) struct Recorded {
    /// Those that no thread took yet, each with what the system made of it then.
    left: VecDeque<(Folder, Folder)>,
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
pub(super) fn is_gone(files: &dyn Files, checkout: &Path) -> bool {
    let nothing = |path| matches!(files.standing(path), Err(error) if error.kind() == io::ErrorKind::NotFound);
    let above = |path| matches!(files.standing(path), Ok(Standing::Folder));
    nothing(checkout) && checkout.parent().is_some_and(above)
}

/// Whether the folder of a checkout gives no answer and is not surely gone either, as one whose drive is away. One that is
/// known to have gone is no such one, also where the folder above it went since.
pub(super) fn is_silent(files: &dyn Files, since: &Since, checkout: &Path) -> bool {
    let is_known = || went(since, checkout).is_some() || is_gone(files, checkout);
    !matches!(files.standing(checkout), Ok(Standing::Folder)) && !is_known()
}

/// The checkouts that a link of a repository is on the way to, each with that link.
pub(super) type Linked = BTreeMap<PathBuf, LinkOf>;

/// What [`Near`] says in place of an answer where it asks nobody. The file system says it of nothing.
#[derive(Debug)]
pub(super) struct NotAsked;

impl NotAsked {
    /// Whether an error is this one.
    pub(super) fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

impl fmt::Display for NotAsked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("it may lie on another machine, so nobody asks for it")
    }
}

impl std::error::Error for NotAsked {}

/// The files, of which nothing is asked that may lie on another machine than the home in the folder `beside`, by the
/// text of each path before it is asked (`Spelling::may_be_asked`). The folder of the person is theirs wherever it lies.
struct Near<'a> {
    files: &'a dyn Files,
    person: Option<&'a Path>,
    beside: Spelling,
}

impl Near<'_> {
    fn asked(&self, path: &Path) -> io::Result<&dyn Files> {
        let spelled = folder(path).map(|path| Spelling::of(self.beside.system(), &path));
        let may = spelled.is_some_and(|path| path.may_be_asked(&self.beside));
        may.then_some(self.files)
            .ok_or_else(|| io::Error::other(NotAsked))
    }
}

impl Files for Near<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asked(folder)?.items(folder)
    }
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.asked(file)?.stamp(file)
    }
    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asked(file)?.read(file)
    }
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        if self.person == Some(path) {
            return self.files.canonical(path);
        }
        self.asked(path)?.canonical(path)
    }
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asked(folder)?.entries(folder)
    }
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        // The folder `/net` holds machines alone, so a mark of a repository there would be one by that name, and is none.
        let is_none = || {
            let is_mark = |name| MARKS.iter().any(|mark| name == *mark);
            path.file_name().is_some_and(is_mark)
                && path.parent().is_some_and(|at| self.asked(at).is_ok())
        };
        match self.asked(path) {
            Ok(files) => files.standing(path),
            Err(_) if is_none() => Err(io::ErrorKind::NotFound.into()),
            Err(error) => Err(error),
        }
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asked(file)?.read_here(file)
    }
}

/// Where the way to a checkout that the home keeps ends, as the registry says it of its own
/// (`hive_registry::file::Whose`). Nothing is asked for on another machine than that of the home, in the folder
/// `beside` (the module doc, What the file may name), and nobody knows what is there.
pub(super) fn reached(
    files: &dyn Files,
    moves: &Moves,
    (system, beside): (System, &Folder),
    checkout: &Path,
) -> Reached {
    let near = Near {
        files,
        person: moves.person.as_deref(),
        beside: Spelling::of(system, beside),
    };
    moves.whose.checkout_at(&near, checkout)
}

/// What stands in the place of a checkout.
enum InPlace {
    /// Its folder, or another one that is no link.
    Itself,
    /// Nothing, and it is gone: the folder above it is there, or a scan saw it go before.
    Nothing,
    /// The folder with this canonical path, to which a link leads that stands there or above it.
    Another(PathBuf),
    /// Something of which nothing more is asked, and it is known to have gone: a file, a link to another machine, or a
    /// link of a repository (`hive_registry::file::Whose`).
    Something,
    /// Nobody can say it, as where its drive is away, or it may not be asked for (the module doc, What the file may
    /// name).
    Unknown,
}

/// A checkout that was read and is to be added.
struct ToAdd {
    checkout: PathBuf,
    read: CheckoutRead,
    /// The kept checkout in whose place a link to it stands.
    leads: Option<PathBuf>,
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
    nearest_of(&away(remembered), folder)
}

/// The same of those in `kept`.
pub(super) fn nearest_of(kept: &BTreeMap<PathBuf, Away>, folder: &Path) -> Option<PathBuf> {
    let mut above = folder.ancestors();
    above
        .find(|above| kept.contains_key(*above))
        .map(Path::to_owned)
}

/// Notes that the registry has `checkout`.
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
    /// Where the projects stood, and which one each checkout declared.
    moves: Moves,
    /// The checkouts that were read and are to be added.
    read: Arc<Mutex<Vec<ToAdd>>>,
    /// Held by the thread that adds them.
    adding: Arc<Mutex<()>>,
    /// The checkouts that were looked at and that a link of a repository is on the way to.
    linked: Arc<Mutex<Linked>>,
}

/// What became of a kept checkout that was asked for.
enum Looked {
    /// The registry has it, or what the link in its place leads to.
    Settled,
    /// It was read, or what the link in its place leads to, behind its main checkouts, and all are to be added.
    Read(Vec<ToAdd>),
    /// It is asked for again later.
    Later,
}

impl Looking {
    /// Asks for each remembered checkout whose time came, one after the other, and then for the folders of the
    /// log.
    fn go(&self) {
        while let Some(checkout) = self.next_kept() {
            match self.look(&checkout) {
                Looked::Settled => {
                    if went(&self.since, &checkout).is_some() {
                        self.gone.fetch_add(1, Ordering::SeqCst);
                    }
                    remembered_no_more(&self.remembered, &checkout);
                }
                Looked::Read(read) => {
                    self.those_read().extend(read);
                    self.add_those_read();
                }
                Looked::Later => self.again(&checkout, after_a_while(self.clock.now())),
            }
        }
        while let Some((folder, was)) = self.next_recorded() {
            self.look_above([&folder, &was]);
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

    fn next_recorded(&self) -> Option<(Folder, Folder)> {
        let mut recorded = asked_of(&self.recorded);
        let folder = recorded.left.pop_front()?;
        recorded.silent += 1;
        Some(folder)
    }

    /// Asks for the checkout that holds a folder of the log, and reads it. That one is asked for by its first name in
    /// `named` on whose way no link of a repository is: as the session named it, and as the system resolved it then. A
    /// session may have come there by a link that the repository always had.
    fn look_above(&self, named: [&Folder; 2]) {
        let (files, system) = (self.files.as_ref(), self.places.system());
        let above = || {
            let mut named = named.into_iter();
            let folder = named.find(|one| self.moves.reaches(system, one, &self.beside))?;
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
        if let Some(read) = self.read(&checkout, None) {
            self.those_read().extend(read);
            self.add_those_read();
        }
    }

    /// Reads a checkout that stands behind the main checkouts of its worktree, or gives `None` where it is a root. `leads`
    /// is the kept checkout in whose place a link to it stands.
    fn read(&self, checkout: &Path, leads: Option<&Path>) -> Option<Vec<ToAdd>> {
        let files = self.files.as_ref();
        let reads = |one: &Path, leads: Option<&Path>| match Registry::read_repository(
            &self.registry,
            one,
            files,
        ) {
            ReadCheckout::New(read) => Some(ToAdd {
                checkout: one.to_owned(),
                read: *read,
                leads: leads.map(Path::to_owned),
            }),
            ReadCheckout::Root(added) => {
                for one in [one].into_iter().chain(leads) {
                    is_one_with(&self.since, one, &added.root);
                }
                // Where the registry has it by the name of the link that its old place holds, nobody noted a project of it.
                if let Root::Repository(root) = &added.root
                    && root != one
                {
                    self.moves.hands_over(root, one);
                }
                None
            }
        };
        let own = reads(checkout, leads)?;
        let by = (files, self.places.as_ref());
        let mains = super::mains_at(by, checkout, &self.home, self.person.as_deref());
        let read = mains.iter().filter_map(|main| reads(main, None));
        Some(read.chain([own]).collect())
    }

    fn those_read(&self) -> MutexGuard<'_, Vec<ToAdd>> {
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
            let (checkouts, read): (Vec<_>, Vec<_>) = (read.into_iter())
                .map(|one| ((one.checkout, one.leads), one.read))
                .unzip();
            let added = Registry::add_read(&self.registry, read, self.files.as_ref());
            let now = self.clock.now();
            for ((checkout, leads), added) in checkouts.iter().zip(&added) {
                if added.new {
                    let is_gone = went(&self.since, checkout).is_some();
                    let count = if is_gone { &self.gone } else { &self.added };
                    count.fetch_add(1, Ordering::SeqCst);
                }
                let of = (&added.root, added.snapshot.as_ref());
                came(&self.since, checkout, now, of);
                for one in [checkout].into_iter().chain(leads) {
                    is_one_with(&self.since, one, &added.root);
                    remembered_no_more(&self.remembered, one);
                }
                came_back(&self.since, self.files.as_ref(), self.not(), checkout);
                // The first call of a worker then asks for none of them.
                self.known.meets(self.files.as_ref(), checkout);
            }
        }
    }

    fn not(&self) -> Not<'_> {
        (&self.home, self.person.as_deref())
    }

    fn linked(&self) -> MutexGuard<'_, Linked> {
        self.linked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What stands in the place of a checkout, the way to which ends at `reached`. What is known to have gone is on no
    /// drive that is away, whatever stands above it by now.
    fn in_place(&self, files: &dyn Files, checkout: &Path, reached: &Reached) -> InPlace {
        let has_gone = went(&self.since, checkout).is_some();
        // Below a distribution of WSL nobody says what a link of the person is, which the system follows.
        let is_file = |at: &Path| matches!(files.standing(at), Ok(Standing::File(_)));
        match reached {
            Reached::At(at) if !is_file(at) => match self.is_one(at, checkout) {
                true => InPlace::Itself,
                false => InPlace::Another(at.clone()),
            },
            Reached::Linked(link) => self.behind(checkout, link.clone()),
            Reached::Nothing if has_gone || is_gone(files, checkout) => InPlace::Nothing,
            // A link on this machine leads there, so the folder is not here.
            Reached::Unknown(error) if NotAsked::is(error) && !self.is_elsewhere(checkout) => {
                InPlace::Something
            }
            _ if has_gone => InPlace::Something,
            _ => InPlace::Unknown,
        }
    }

    /// Where the way to a checkout ends ([`reached`]).
    fn reached(&self, files: &dyn Files, checkout: &Path) -> Reached {
        let by = (self.places.system(), &self.beside);
        reached(files, &self.moves, by, checkout)
    }

    /// Whether a checkout lies on another machine than the home, so that nothing is asked for there because the file names
    /// it.
    fn is_elsewhere(&self, checkout: &Path) -> bool {
        let system = self.places.system();
        let beside = Spelling::of(system, &self.beside);
        let spelled = folder(checkout).map(|one| Spelling::of(system, &one));
        spelled.is_some_and(|one| !one.may_be_asked(&beside))
    }

    /// Whether two paths name one folder by the rules of the system.
    fn is_one(&self, one: &Path, other: &Path) -> bool {
        let key = |path: &Path| {
            let spelled = Spelling::of(self.places.system(), &folder(path)?);
            Some(spelled.key().to_owned())
        };
        key(one).is_some_and(|one| key(other) == Some(one))
    }

    /// Notes the link of a repository behind which `checkout` is.
    fn behind(&self, checkout: &Path, link: LinkOf) -> InPlace {
        self.linked().insert(checkout.to_owned(), link);
        InPlace::Something
    }

    /// Asks for one kept checkout, notes whether it is gone, and reads it where its folder is there. One that is surely
    /// gone is read as well, and has no file (the module doc, A checkout whose folder is gone). Where a link stands in its
    /// place, what that leads to is read by its own name, and never by that of the link (A link in its place).
    fn look(&self, checkout: &Path) -> Looked {
        let files = self.files.as_ref();
        let reached = self.reached(files, checkout);
        let place = self.in_place(files, checkout, &reached);
        self.look_at(files, checkout, (&place, &reached))
    }

    /// The same for a checkout of which it is known where the way to it ends, and what stands in its place.
    fn look_at(
        &self,
        files: &dyn Files,
        checkout: &Path,
        (place, reached): (&InPlace, &Reached),
    ) -> Looked {
        let at = match place {
            InPlace::Itself => Some(checkout),
            InPlace::Another(to) => Some(to.as_path()),
            InPlace::Nothing | InPlace::Something => None,
            InPlace::Unknown => return Looked::Later,
        };
        let has_file = at.is_some_and(|at| has_its_file(self.files.as_ref(), self.not(), at));
        if has_file {
            stands_again(&self.since, checkout);
        } else if !matches!(place, InPlace::Itself) {
            is_gone_since(&self.since, checkout, self.clock.now());
        }
        // Noted once it is known whether the checkout is one: whoever asks meanwhile goes by where the link led, and then by
        // the checkout itself, whose files nobody read yet.
        self.moves.notes(files, checkout, reached);
        let read = match place {
            InPlace::Another(to) if has_file => {
                self.moves.hands_over(checkout, to);
                self.read(to, Some(checkout))
            }
            InPlace::Itself | InPlace::Nothing => self.read(checkout, None),
            _ => None,
        };
        read.map_or(Looked::Settled, Looked::Read)
    }
}

fn asked_of(recorded: &Mutex<Recorded>) -> MutexGuard<'_, Recorded> {
    recorded.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folder of the home as the system resolves it, or `None` where it is no text.
pub(super) fn beside(files: &dyn Files, home: &Path) -> Option<Folder> {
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
/// Whose a link on the way is does not count here ([`reached`]). The person names the folder in this moment, and a session
/// may have started there by a link that its repository always had. One that took the place of the folder is refused as
/// any other is, once the system said where it leads.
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
            heard: None,
            over: BTreeSet::new(),
            told: BTreeSet::new(),
            is_full: false,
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
            let mut since = times_of(&self.since);
            for (checkout, kept) in kept {
                let times = since.entry(checkout.clone()).or_insert(*kept);
                times.since = times.since.min(kept.since);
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
        self.led = self.moves.places().led.clone();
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
            moves: self.moves.clone(),
            read: Arc::default(),
            adding: Arc::default(),
            linked: Arc::default(),
        })
    }

    /// The line for the kept checkouts that turned out to be gone since the scan before. The work of a project that
    /// waited for them is asked for again.
    pub(super) fn gone(&self) -> Option<String> {
        let gone = self.gone.swap(0, Ordering::SeqCst);
        (gone > 0).then(|| {
            format!("hive daemon: {gone} kept checkouts are gone, and the work of a project does not wait for their files any more")
        })
    }

    /// Notes which checkouts are gone with their folder, and which of those are checkouts again. A scan does so before it
    /// reads the files: one that comes in between is read by it, or else noted by the next. A root is asked for the way to
    /// it and for its project file, and where it has that, for no more. One that is no root becomes one here once no link
    /// stands in its place. Those behind a link of a repository are returned.
    ///
    /// The registry reads a root wherever that lies, so what it says of the way there counts on another machine too:
    /// that a link of a repository is on it, or that the folder stands. So it does of one there that is a root no more,
    /// since the word of the person had the files read between two scans ([`Moves::reads_again`]): no start asks for
    /// such a one, so where nobody knows that it is gone, it was a root of this daemon.
    pub(super) fn note_the_gone(&mut self, files: &dyn Files) -> Linked {
        let Some(looking) = self.looking() else {
            return Linked::new();
        };
        let roots = self.registry().repositories();
        let displaced = self.displaced(&roots);
        let of_a_root = |root: PathBuf| {
            let reached = looking.moves.whose.checkout_at(files, &root);
            let stands = |at: &Path| files.standing(&project_file(at));
            let has_its_file = matches!(&reached, Reached::At(at)
                if matches!(stands(at), Ok(Standing::File(_) | Standing::Link(_))));
            let is_itself = matches!(&reached, Reached::At(at) if looking.is_one(at, &root));
            // A link of the person is followed for work, and so noted, to no other machine.
            let reached = match reached {
                Reached::At(at) if at == root => Reached::At(at),
                Reached::Linked(link) => Reached::Linked(link),
                _ => looking.reached(files, &root),
            };
            if has_its_file && went(&self.since, &root).is_none() {
                looking.moves.notes(files, &root, &reached);
                return None;
            }
            let place = match is_itself {
                true => InPlace::Itself,
                false => looking.in_place(files, &root, &reached),
            };
            Some((root, place, reached))
        };
        let was_a_root =
            |one: &PathBuf| went(&self.since, one).is_none() && looking.is_elsewhere(one);
        let (dropped, displaced): (Vec<_>, Vec<_>) = displaced.into_keys().partition(was_a_root);
        let asked = roots.into_iter().chain(dropped).filter_map(of_a_root);
        let displaced = displaced.into_iter().map(|one| {
            let reached = looking.reached(files, &one);
            let place = looking.in_place(files, &one, &reached);
            (one, place, reached)
        });
        for (checkout, place, reached) in asked.chain(displaced) {
            let was_there = went(&self.since, &checkout).is_none();
            let looked = looking.look_at(files, &checkout, (&place, &reached));
            if let Looked::Read(read) = looked {
                looking.those_read().extend(read);
                looking.add_those_read();
            }
            let goes = was_there && went(&self.since, &checkout).is_some();
            if let Some(keeping) = (self.keeping.as_mut()).filter(|_| goes) {
                keeping.over.remove(&checkout);
                keeping.told.remove(&checkout);
            }
        }
        std::mem::take(&mut *looking.linked())
    }

    /// The line for the checkouts behind a link of a repository, `linked`, once for each such link of each: the person
    /// learns why the files of a checkout count for nothing any more.
    pub(super) fn behind_links(&mut self, linked: Linked) -> Option<String> {
        let told = std::mem::replace(&mut self.linked, linked);
        let mut new = (self.linked.iter()).filter(|(one, link)| told.get(*one) != Some(*link));
        let (checkout, LinkOf { link, repository }) = new.next()?;
        let printed = |path: &Path| printable(&path.display().to_string());
        Some(format!(
            "hive daemon: {} checkouts are not read while a link of a repository is on the way to them, since Hive follows no such link. The first of them is {}, behind the link {} in the repository {}",
            1 + new.count(),
            printed(checkout),
            printed(link),
            printed(repository)
        ))
    }

    /// The checkouts that are noted and are none of `roots` ([`displaced`]), but for one that is a root by another
    /// spelling of its name.
    fn displaced(&self, roots: &[PathBuf]) -> BTreeMap<PathBuf, Times> {
        let known: BTreeSet<&Path> = roots.iter().map(PathBuf::as_path).collect();
        let is_root = |one: &Path| known.contains(one);
        let displaced = displaced(&self.since, &away(&self.remembered), is_root);
        if displaced.is_empty() {
            return BTreeMap::new();
        }
        let system = self.places.system();
        let key = |one: &Path| Some(Spelling::of(system, &folder(one)?).key().to_owned());
        let keys: BTreeSet<Option<String>> = roots.iter().map(|root| key(root)).collect();
        let is_another = |one: &Path| !keys.contains(&key(one));
        (displaced.into_iter())
            .filter(|(one, _)| is_another(one))
            .collect()
    }

    /// Whether the hub is to say now which sessions are filed under no project ([`Watching::hears`]): where a checkout is
    /// gone with its folder, and at most once a minute.
    pub fn asks_for_the_unfiled(&self) -> bool {
        let now = self.clock.now();
        let is_due = |keeping: &Keeping| {
            let heard = keeping.heard;
            heard.is_none_or(|heard| is_due(after_a_while(heard), now))
        };
        self.keeping.as_ref().is_some_and(is_due)
            && (times_of(&self.since).values()).any(|times| times.went.is_some())
    }

    /// Takes which sessions are filed under no project, as the hub has them: until when the file names each checkout that
    /// is gone with its folder hangs on them (the module doc, A checkout whose folder is gone).
    pub fn hears(&mut self, unfiled: &[Unfiled]) {
        let Some(keeping) = &mut self.keeping else {
            return;
        };
        let now = self.clock.now();
        keeping.heard = Some(now);
        let system = self.places.system();
        let above = |folders: &Vec<Folder>| -> BTreeSet<String> {
            let above = (folders.iter()).flat_map(|one| Spelling::of(system, one).ancestors());
            above.map(|one| one.key().to_owned()).collect()
        };
        let unfiled: Vec<_> = (unfiled.iter())
            .map(|one| (one, one.folders.as_ref().map(above)))
            .collect();
        for (checkout, times) in times_of(&self.since).iter_mut() {
            let known = *times;
            let (Some(went), Some(folder)) = (&mut times.went, folder(checkout)) else {
                continue;
            };
            let key = Spelling::of(system, &folder).key().to_owned();
            let is_its = |(one, above): &&(&Unfiled, Option<BTreeSet<String>>)| {
                let is_in = above.as_ref().is_none_or(|above| above.contains(&key));
                is_in && known.hold(Some(one.began))
            };
            let its: Vec<&Unfiled> = (unfiled.iter().filter(is_its))
                .map(|(one, _)| *one)
                .collect();
            let lives = its.iter().filter(|one| one.ended.is_none());
            // One whose folder nobody knows may be in it.
            let living = (lives.clone()).filter(|one| one.folders.is_some()).count();
            if lives.count() > 0 {
                went.until = None;
                keeping.over.remove(checkout);
                if living > 0 && keeping.told.insert(checkout.clone()) {
                    keeping.said.say(format!(
                        "hive daemon: the checkout {} is gone with its folder, and {living} sessions that began in it are filed under no project. Their work waits until they end, also after a new start of the daemon, since nobody knows which rules held it. A new session does not wait for it",
                        checkout.display()
                    ));
                }
                continue;
            }
            let most = later(now, RESUMED_WITHIN_MS);
            let ends = its.iter().filter_map(|one| one.ended);
            let last = ends.map(|ended| later(ended, RESUMED_WITHIN_MS)).max();
            // One that a clock which was ahead put off is not put off for longer than from now on.
            let until = went.until.unwrap_or(most).max(last.unwrap_or(ever()));
            let until = until.min(most);
            went.until = Some(until);
            if until <= now {
                keeping.over.insert(checkout.clone());
            } else {
                keeping.over.remove(checkout);
            }
        }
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
                    asked_of(&self.recorded).left.extend(folders);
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
        if !asked_of(&self.recorded).left.is_empty() {
            return;
        }
        // The remembered ones are asked for on their own threads alone, since one may not answer.
        let mut held: BTreeSet<PathBuf> = away(&self.remembered).keys().cloned().collect();
        let roots = self.registry().repositories();
        held.extend(self.displaced(&roots).into_keys());
        held.extend(roots);
        let Some(keeping) = (self.keeping.as_mut()).filter(|keeping| keeping.fill.is_none()) else {
            return;
        };
        // A folder that is no text cannot be written, and comes with its next session.
        held.retain(|checkout| folder(checkout).is_some());
        let mut held: BTreeMap<PathBuf, Times> = {
            let since = times_of(&self.since);
            let of = |checkout: &PathBuf| since.get(checkout).copied();
            held.into_iter()
                .map(|one| (one.clone(), of(&one).unwrap_or_else(|| Times::from(ever()))))
                .collect()
        };
        held.retain(|checkout, times| times.went.is_none() || !keeping.over.contains(checkout));
        let too_many = within_the_most(&mut held);
        if !std::mem::replace(&mut keeping.is_full, too_many > 0) && too_many > 0 {
            keeping.said.say(format!(
                "hive daemon: more than {GONE_MOST} checkouts are gone with their folder, so {CHECKOUTS_FILE} does not name {too_many} of them any more, those whose sessions ended first. A session of one of these that is resumed after a new start of the daemon does not wait for it"
            ));
        }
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

/// Takes those out of `held` whose sessions ended first, where more than [`GONE_MOST`] are gone with their folder, and
/// says how many.
fn within_the_most(held: &mut BTreeMap<PathBuf, Times>) -> usize {
    let gone = held.values().filter(|times| times.went.is_some()).count();
    let until = |times: &Times| times.went.and_then(|went| went.until);
    let mut ended: Vec<(Timestamp, PathBuf)> = (held.iter())
        .filter_map(|(checkout, times)| Some((until(times)?, checkout.clone())))
        .collect();
    ended.sort();
    ended.truncate(gone.saturating_sub(GONE_MOST));
    for (_, checkout) in &ended {
        held.remove(checkout);
    }
    ended.len()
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
