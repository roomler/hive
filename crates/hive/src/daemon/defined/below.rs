//! The checkouts that sessions start in, over the registry of a [`Watching`](super::Watching): what adds them, by the disk
//! ([`ByDisk`]) or by the picture of it ([`Below`]).
//!
//! The scan asks the disk itself. The writer of the log asks none (`picture.rs`): a drive or a
//! share that is away would stop every session. So a reader makes the search ([`Looks`]), and the writer makes it once more
//! over what that one met. It has two phases:
//!
//! - **The first changes nothing.** The folder, the checkouts that hold it, the main checkouts of a worktree and the files of
//!   each that is new are looked for, and so is each folder that these files declare and those that stood before
//!   ([`Below::known`]). Where one of them is not known, nothing was done, and the session waits.
//! - **The second adds them and reads nothing** ([`Adds::adds`]), under the lock of the registry, and only where that holds
//!   what it held in the first phase. All that it asks was asked there.
//!
//! **A folder that a file declares** and that gives no answer holds up no session but one that starts there. It counts as
//! it was known last, and where nobody knew it, by its spelling, as on the disk. What is made of the files so is kept for
//! one pass of the picture at most, and no longer than such a folder gives no answer
//! ([`Silence`](super::super::picture::Silence)): the next question asks for all of them again then ([`Told`]). It is waited
//! for only while nobody asked yet, or its first answer is on the way, for as long as the picture waits for one
//! ([`WITHIN`](super::super::picture::WITHIN)): no answer to a hook and no other session waits for that. **The price:** where
//! a link lies on a drive that is away, and leads from there to a folder that answers, and nobody knew the link before, a
//! session in that folder is filed as if the file that names the link did not name it, and keeps that. On the disk it is so
//! too once the drive is gone. A session whose own folder lies behind such a link waits, and is never filed by the spelling.
//!
//! **A checkout that was gone and is back** has files that nobody read. By the disk whoever finds it reads the files of every
//! root at once. By the picture the session waits for the next scan, which does so, and which is woken for it ([`Rounds`]).
//! So it waits for what is left of a scan under way and for one more, and then for the next pass of the drain. The scan asks
//! the disk itself, so where the drive of another checkout hangs, this wait is as long as the scan stands there, also longer
//! than a day: a drive gives no answer here too. A scan may find something else there, as where the system refused it the
//! folder for a moment: the next one is waited for then, which comes in its own time, as the disk may refuse it for a second.
//! Behind [`SCANS`] of them the session goes on by the files as they stand. It is counted and told of as each other one that
//! waits (`hub/waiting.rs`). After a scan that panicked none comes until the daemon starts again, which it says
//! (`listen.rs`). The session is filed then, or after a day without a project.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::clock::Clock;
use hive_core::id::NodeId;
use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_core::time::Timestamp;
use hive_registry::file::{Files, Root, Standing};
use hive_registry::kinds::{self, project};
use hive_registry::registry::{ReadCheckout, Registry, Snapshot};
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::{Resolution, Resolve};
use tokio::sync::Notify;

use super::super::hub::Checkouts;
use super::super::inbox::place;
use super::super::picture::{
    NotRead, Picture, Reported, Search, Searches, Silence, Tape, Unread, What,
};
use super::super::router::{NoPolicies, Policies};
use super::{
    Declared, Holds, Lasts, Named, Of, OfPlaces, Once, Tried, checkouts_at, kept, mains_at, moves,
    root_of, roots_of,
};

/// How many scans a session waits for at most in a checkout that is back.
pub(super) const SCANS: u32 = 3;

pub(super) fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Which checkouts hold a folder, by the files and the registry.
#[derive(Clone)]
pub(super) struct Looks {
    pub(super) registry: Arc<Mutex<Registry>>,
    pub(super) holds: Holds,
    pub(super) home: PathBuf,
    pub(super) person: Option<PathBuf>,
}

/// What the first phase found.
pub(super) struct First {
    /// The snapshot that stood.
    pub(super) snapshot: Arc<Snapshot>,
    /// The kept checkouts that the registry did not have.
    away: Arc<BTreeMap<PathBuf, kept::Away>>,
    /// The checkouts that count for the folder, in the order in which they are added: the main checkouts, one that is kept,
    /// and those that hold the folder.
    pub(super) all: Vec<PathBuf>,
    /// Whether one holds the folder.
    is_in_one: bool,
    /// Those that are roots by another name, each with that.
    others: BTreeMap<PathBuf, Root>,
    /// What the files of the new ones say, alone.
    new: Option<Arc<Snapshot>>,
}

/// One checkout that the second phase added, or did not.
struct Added {
    checkout: PathBuf,
    root: Option<Root>,
    is_new: bool,
    snapshot: Arc<Snapshot>,
}

pub(super) fn is_root(snapshot: &Snapshot, checkout: &Path) -> bool {
    let one = Root::Repository(checkout.to_owned());
    snapshot.roots().contains(&one)
}

impl Looks {
    fn current(&self) -> Arc<Snapshot> {
        lock(&self.registry).current()
    }

    fn not(&self) -> kept::Not<'_> {
        (&self.home, self.person.as_deref())
    }

    /// The folder for which the checkouts are looked for, as `of` has it.
    fn folder(&self, of: &Search, files: &dyn Files, places: &dyn Resolve) -> Option<Folder> {
        let folder = of.folder();
        let Some(beside) = of.beside() else {
            return Some(folder.clone());
        };
        if of.what() == What::OfTheLog {
            let moves = &self.holds.moves;
            if !moves.reaches_by(files, (places.system(), beside), folder) {
                return None;
            }
        }
        places.resolve_named(folder, beside).resolved
    }

    /// The first phase, over `files` and `places`. `None` where no folder is there.
    fn first(&self, of: &Search, files: &dyn Files, places: &dyn Resolve) -> Option<First> {
        let folder = self.folder(of, files, places)?;
        let canonical = (files.canonical(Path::new(folder.as_str())).ok())
            .filter(|canonical| matches!(files.standing(canonical), Ok(Standing::Folder)))?;
        let person = self.person.as_deref();
        let checkouts = checkouts_at(files, &canonical, &self.home, person);
        // A kept checkout that lost its project file is a root as it was before the restart, and declares nothing.
        let away = kept::away(&self.holds.remembered);
        let kept = kept::nearest_of(&away, &canonical);
        let snapshot = self.current();
        let is_new = !checkouts.iter().all(|one| is_root(&snapshot, one));
        let is_in_one = !checkouts.is_empty();
        let mut all = Vec::new();
        if kept.is_some() || is_new {
            all.extend(mains_at((files, places), &canonical, &self.home, person));
        }
        all.extend(kept);
        all.extend(checkouts);
        let (mut others, mut new) = (BTreeMap::new(), None);
        for checkout in &all {
            // It is asked for a root that was gone, and for a new one that was, once that is added.
            let _ = self.is_back(files, checkout);
            if is_root(&snapshot, checkout) {
                continue;
            }
            match Registry::read_repository(&self.registry, checkout, files) {
                ReadCheckout::Root(known) => {
                    others.insert(checkout.clone(), known.root);
                }
                ReadCheckout::New(_) => {
                    let alone = new.get_or_insert_with(|| {
                        let alone = Registry::new(kinds::every(), &self.home);
                        alone.of_the_person(self.person.clone())
                    });
                    alone.add_repository(checkout, files);
                }
            }
        }
        Some(First {
            snapshot,
            away,
            all,
            is_in_one,
            others,
            new: new.map(|alone| alone.current()),
        })
    }

    /// Whether `checkout` was gone with its folder and has its file again, which nobody read yet.
    fn is_back(&self, files: &dyn Files, checkout: &Path) -> bool {
        kept::is_back(&self.holds.since, files, self.not(), checkout)
    }
}

impl Searches for Looks {
    fn search(&self, of: &Search, files: &dyn Files, places: &dyn Resolve) {
        match of.what() {
            What::Checkouts | What::OfTheLog => drop(self.first(of, files, places)),
            _ => place::OfAPlace.search(of, files, places),
        }
    }
}

/// What adds the checkouts that sessions start in to the registry of a [`Watching`](super::Watching).
pub(super) struct Adds {
    pub(super) looks: Looks,
    pub(super) added: Arc<AtomicU64>,
    pub(super) node: NodeId,
    pub(super) clock: Arc<dyn Clock>,
    /// The declarations of the last snapshot that a question gave, by that snapshot.
    pub(super) declared: Mutex<Option<Of<dyn Declarations>>>,
}

impl Adds {
    /// The second phase: the registry takes the checkouts of `first`. It gives the snapshot that stands then where one of them
    /// holds the folder, or `None` where the registry holds something else than in the first phase, and then nothing was done.
    pub(super) fn adds(&self, first: &First, files: &dyn Files) -> Option<Option<Arc<Snapshot>>> {
        let mut all = Vec::new();
        let stands = {
            let mut registry = lock(&self.looks.registry);
            if !Arc::ptr_eq(&registry.current(), &first.snapshot) {
                return None;
            }
            for checkout in &first.all {
                let before = registry.current();
                // One that is back was read by a scan before, which noted it (`Below::waits_for_a_scan`).
                if is_root(&before, checkout) {
                    continue;
                }
                let another = first.others.get(checkout);
                let snapshot = match another {
                    Some(_) => Arc::clone(&before),
                    None => registry.add_repository(checkout, files),
                };
                // Where nothing was added, it is a root by the name of one that was a moment ago.
                let is_added = !Arc::ptr_eq(&before, &snapshot);
                all.push(Added {
                    checkout: checkout.clone(),
                    root: (another.cloned())
                        .or_else(|| is_added.then(|| Root::Repository(checkout.clone()))),
                    is_new: is_added && is_root(&snapshot, checkout),
                    snapshot,
                });
            }
            registry.current()
        };
        let now = self.clock.now();
        for one in all {
            // The checkout is counted once the snapshot that stands holds it, so a scan that reads the
            // count and then the snapshot finds it there (`Watching::scan`).
            if one.is_new {
                self.added.fetch_add(1, Ordering::SeqCst);
            }
            let root = one.root.or_else(|| {
                let read = Registry::read_repository(&self.looks.registry, &one.checkout, files);
                match read {
                    ReadCheckout::Root(known) => Some(known.root),
                    ReadCheckout::New(_) => None,
                }
            });
            let root = root.unwrap_or_else(|| Root::Repository(one.checkout.clone()));
            self.notes(&one.checkout, now, (&root, &one.snapshot), files);
        }
        Some(first.is_in_one.then_some(stands))
    }

    /// Notes that the registry was given `checkout`, which it has as `root`.
    fn notes(&self, checkout: &Path, now: Timestamp, of: (&Root, &Snapshot), files: &dyn Files) {
        let holds = &self.looks.holds;
        kept::came(&holds.since, checkout, now, of);
        kept::came_back(&holds.since, files, self.looks.not(), checkout);
        kept::remembered_no_more(&holds.remembered, checkout);
    }
}

/// The checkouts that sessions start in, by the disk, which the thread that asks reads itself (the module doc of
/// `defined.rs`, A checkout that a session starts in).
pub(super) struct ByDisk {
    pub(super) of: Adds,
    pub(super) files: Arc<dyn Files>,
    pub(super) places: Arc<dyn Resolve>,
}

impl ByDisk {
    /// The same for a folder of the search `of`, whose place is asked for on `places`.
    fn found_for(&self, of: &Search, places: &dyn Resolve) -> Option<Arc<dyn Declarations>> {
        let (looks, files) = (&self.of.looks, self.files.as_ref());
        let folder = looks.folder(of, files, places)?;
        let canonical = files
            .canonical(Path::new(folder.as_str()))
            .ok()
            .filter(|canonical| matches!(files.standing(canonical), Ok(Standing::Folder)))?;
        let person = looks.person.as_deref();
        let add = |checkout: &Path| {
            let stands = looks.current();
            // The registry compares a checkout with the canonical path of each root that it has.
            if is_root(&stands, checkout) {
                // One that was gone and is made anew, as a worktree of the same name, has files that no scan read yet, and
                // the session that starts there now is filed by them.
                if kept::came_back(&looks.holds.since, files, looks.not(), checkout) {
                    looks.holds.moves.reads_again();
                    return looks.current();
                }
                return stands;
            }
            let added = Registry::add_repository_shared(&looks.registry, checkout, files);
            // The checkout is counted once the snapshot that stands holds it, so a scan that reads the
            // count and then the snapshot finds it there (`Watching::scan`).
            if added.new {
                self.of.added.fetch_add(1, Ordering::SeqCst);
            }
            let as_it_is = (&added.root, &*added.snapshot);
            (self.of).notes(checkout, self.of.clock.now(), as_it_is, files);
            added.snapshot
        };
        let checkouts = checkouts_at(files, &canonical, &looks.home, person);
        // A kept checkout that lost its project file is a root as it was before the restart, and declares
        // nothing.
        let kept = kept::nearest_of(&kept::away(&looks.holds.remembered), &canonical);
        let is_new = {
            let snapshot = looks.current();
            !checkouts.iter().all(|one| is_root(&snapshot, one))
        };
        if kept.is_some() || is_new {
            let by = (files, looks.holds.places.as_ref() as &dyn Resolve);
            for main in mains_at(by, &canonical, &looks.home, person) {
                add(&main);
            }
        }
        if let Some(checkout) = kept {
            add(&checkout);
        }
        let mut snapshot = None;
        for checkout in &checkouts {
            snapshot = Some(add(checkout));
        }
        let snapshot = snapshot?;
        let places = looks.holds.places.as_ref();
        Some(Of::made(
            &self.of.declared,
            (snapshot, None),
            places,
            |snapshot| Arc::new(Declared::of(snapshot, self.of.node, places)),
        ))
    }
}

impl Checkouts for ByDisk {
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        let of = Search::of_a_session(&Reported::by_a_hook(folder.clone()));
        self.found_for(&of, self.places.as_ref())
    }

    fn policies(&self) -> Arc<dyn Policies> {
        let holds = &self.of.looks.holds;
        // Read before the snapshot: a checkout that comes to be a root meanwhile is in that.
        let away = kept::away(&holds.remembered);
        Arc::new(holds.held(&self.of.looks.current(), away, None))
    }

    fn of_the_log(
        &self,
        folder: &Folder,
        beside: &Folder,
        places: &dyn Resolve,
    ) -> Result<(), NotRead> {
        self.found_for(&Search::of_the_log(folder.clone(), beside.clone()), places);
        Ok(())
    }

    fn moves(&self) -> Option<Arc<moves::Moves>> {
        Some(Arc::new(self.of.looks.holds.moves.clone()))
    }
}

/// The scans, for whoever waits for one.
#[derive(Default)]
pub struct Rounds {
    begun: AtomicU64,
    ended: AtomicU64,
    /// Whether one is at work now.
    is_at_work: AtomicBool,
    wanted: Notify,
}

/// A scan that is at work, until this is gone. So one that panicked is none, and it has no end.
pub(super) struct AtWork(Arc<Rounds>);

impl AtWork {
    /// Counts its end.
    pub(super) fn ends(self) {
        self.0.ended.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        self.0.is_at_work.store(false, Ordering::SeqCst);
    }
}

impl Rounds {
    /// Counts a scan that begins.
    pub(super) fn begins(self: &Arc<Self>) -> AtWork {
        self.begun.fetch_add(1, Ordering::SeqCst);
        self.is_at_work.store(true, Ordering::SeqCst);
        AtWork(Arc::clone(self))
    }

    /// Has the next scan run at once.
    pub fn asks(&self) {
        self.wanted.notify_one();
    }

    /// Returns once somebody waits for the next scan, or did so since it was asked last.
    pub async fn wanted(&self) {
        self.wanted.notified().await;
    }
}

/// The checkouts that sessions start in, for the writer of the log, which asks no disk: by what `picture` knows of it (the
/// module doc).
pub(super) struct Below {
    pub(super) of: Adds,
    pub(super) picture: Picture,
    /// The last first phase, with what the search had met: whoever asks whether it is known has it made right before.
    pub(super) last: Mutex<Option<(Arc<Tape>, Arc<Phase>)>>,
    pub(super) rounds: Arc<Rounds>,
    /// The checkouts that are back.
    pub(super) back: Mutex<BTreeMap<PathBuf, Back>>,
    /// The files as whoever places work has them, for a launch (`tried.rs`).
    pub(super) grounds: OfPlaces,
}

/// A checkout that is back, whose files a scan reads.
#[derive(Clone, Copy)]
pub(super) struct Back {
    /// When it had gone.
    went: Timestamp,
    /// The scan that reads them.
    read: u64,
    /// How many were asked for, with that one.
    scans: u32,
}

/// The first phase of a search that found the folder, or that none is there.
pub(super) struct Phase(pub(super) Option<First>);

/// All that the second phase goes by.
pub(super) struct Ready<'a> {
    pub(super) tape: Arc<Tape>,
    pub(super) first: Arc<Phase>,
    told: Told<'a>,
    /// What the files declare, where that was made before and nothing is new. The folders that they name were not asked for then,
    /// so it is not made anew behind this.
    made: Option<Arc<dyn Declarations>>,
}

impl Below {
    /// What is known of the search `of` for a session that began at `since`: the end of the first phase. It changes nothing.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows.
    pub(super) fn known(&self, of: &Search, since: Option<Timestamp>) -> Result<Ready<'_>, Unread> {
        let picture = &self.picture;
        let tape = picture.searched(of, since)?.given;
        let first = self.first(of, &tape)?;
        let told = Told::new(&self.of.looks.holds.places, picture);
        let mut made = None;
        if let Phase(Some(first)) = &*first {
            let waits = tape.made(|files, _| {
                let roots = (first.all.iter()).filter(|one| is_root(&first.snapshot, one));
                let waits = roots.filter(|one| self.waits_for_a_scan(files, one));
                waits.last().cloned()
            });
            if let Some(back) = waits.map_err(|_| picture.again(of))? {
                return Err(Unread::waits(
                    back,
                    self.rounds.is_at_work.load(Ordering::SeqCst),
                ));
            }
            if first.new.is_none() {
                let by = (told.once, &told as &dyn Named);
                made = Of::kept(&self.of.declared, (&first.snapshot, None), by);
            }
            if first.is_in_one && made.is_none() {
                let both = [Some(&first.snapshot), first.new.as_ref()];
                told.asks_for(&both.into_iter().flatten().collect::<Vec<_>>());
            }
        }
        match told.awaited() {
            Some(unread) => Err(unread),
            None => Ok(Ready {
                tape,
                first,
                told,
                made,
            }),
        }
    }

    /// Whether `checkout`, a root, is back and no scan read its files since that was found ([`Rounds`]). A scan that found it
    /// noted so, and it is none that is back then.
    fn waits_for_a_scan(&self, files: &dyn Files, checkout: &Path) -> bool {
        let looks = &self.of.looks;
        let went = kept::went(&looks.holds.since, checkout);
        let went = went.filter(|_| looks.is_back(files, checkout));
        let mut back = lock(&self.back);
        let Some(went) = went else {
            back.remove(checkout);
            return false;
        };
        let known = back.get(checkout).filter(|one| one.went == went);
        if let Some(known) = known
            && self.rounds.ended.load(Ordering::SeqCst) < known.read
        {
            return true;
        }
        let scans = known.map_or(0, |one| one.scans);
        if scans == SCANS {
            return false;
        }
        // One that is under way may have been there already.
        let one = Back {
            went,
            read: self.rounds.begun.load(Ordering::SeqCst) + 1,
            scans: scans + 1,
        };
        back.insert(checkout.to_owned(), one);
        if scans == 0 {
            self.rounds.asks();
        }
        true
    }

    /// The first phase over `tape`, or the last one where nothing changed since.
    fn first(&self, of: &Search, tape: &Arc<Tape>) -> Result<Arc<Phase>, Unread> {
        let looks = &self.of.looks;
        let stands = |phase: &Phase| {
            phase.0.as_ref().is_none_or(|first| {
                Arc::ptr_eq(&first.snapshot, &looks.current())
                    && Arc::ptr_eq(&first.away, &kept::away(&looks.holds.remembered))
            })
        };
        if let Some((known, first)) = &*lock(&self.last)
            && Arc::ptr_eq(known, tape)
            && stands(first)
        {
            return Ok(Arc::clone(first));
        }
        // The registry may ask for something else than as the search was made.
        let first = tape.made(|files, places| looks.first(of, files, places));
        let first = Arc::new(Phase(first.map_err(|_| self.picture.again(of))?));
        *lock(&self.last) = Some((Arc::clone(tape), Arc::clone(&first)));
        Ok(first)
    }

    /// The folders that declare a project once the checkouts of the search `of` are roots, by the picture.
    fn found(
        &self,
        of: &Search,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let ready = self.known(of, since).map_err(|unread| unread.not)?;
        self.takes(of, &ready)
    }

    /// The same behind the first phase.
    fn takes(
        &self,
        of: &Search,
        ready: &Ready<'_>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let Phase(Some(first)) = &*ready.first else {
            return Ok(None);
        };
        let added = ready.tape.made(|files, _| self.of.adds(first, files));
        // Where the registry took another checkout or another scan in the middle, nothing was done, and the session waits.
        let stands = added.map_err(|unsure| unsure.met)?;
        let stands = stands.ok_or_else(|| self.picture.again(of).not)?;
        Ok(stands.map(|snapshot| match &ready.made {
            Some(made) => Arc::clone(made),
            None => self.declares(snapshot, &ready.told),
        }))
    }

    /// What the files of `snapshot` declare, whose folders are all asked for.
    fn declares(&self, snapshot: Arc<Snapshot>, told: &Told<'_>) -> Arc<dyn Declarations> {
        let by = (told.once, told as &dyn Named);
        Of::made_by(&self.of.declared, (snapshot, None), by, |snapshot| {
            Arc::new(Declared::of(snapshot, self.of.node, told))
        })
    }
}

impl Checkouts for Below {
    /// Of what nobody knows there is none.
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        let known = self.known_below(&Reported::by_a_hook(folder.clone()), None);
        known.ok().flatten()
    }

    /// The same.
    fn policies(&self) -> Arc<dyn Policies> {
        self.known_policies()
            .unwrap_or_else(|_| Arc::new(NoPolicies))
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        self.found(&Search::of_a_session(folder), since)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        self.known(&Search::of_a_session(folder), since).map(drop)
    }

    fn of_the_log(&self, folder: &Folder, beside: &Folder, _: &dyn Resolve) -> Result<(), NotRead> {
        let of = Search::of_the_log(folder.clone(), beside.clone());
        self.found(&of, None).map(drop)
    }

    fn knows_of_the_log(&self, folder: &Folder, beside: &Folder) -> bool {
        let of = Search::of_the_log(folder.clone(), beside.clone());
        self.known(&of, None).is_ok()
    }

    fn known_policies(&self) -> Result<Arc<dyn Policies>, NotRead> {
        let looks = &self.of.looks;
        let away = kept::away(&looks.holds.remembered);
        let snapshot = looks.current();
        let told = Told::new(&looks.holds.places, &self.picture);
        let held = looks.holds.held_by(&told, &snapshot, away, None);
        match told.awaited() {
            Some(unread) => Err(unread.not),
            None => Ok(Arc::new(held)),
        }
    }

    fn tried(&self, folder: &Reported) -> Result<Option<Tried>, NotRead> {
        self.tries(folder)
    }

    fn moves(&self) -> Option<Arc<moves::Moves>> {
        Some(Arc::new(self.of.looks.holds.moves.clone()))
    }
}

/// The folders that the files name, as the writer has them: what the disk said since the last scan asked it for all of them
/// ([`Once`]), and else what is known of them now. It asks no disk, and tells one question one thing, however long whoever asks
/// takes.
struct Told<'a> {
    once: &'a Once,
    picture: &'a Picture,
    said: Mutex<BTreeMap<(Folder, Option<Folder>), Resolution>>,
    stood: Mutex<BTreeMap<String, Stands>>,
    /// The first of which nobody knows yet, and will in a moment.
    awaited: Mutex<Option<Unread>>,
    /// Those that give no answer, and count by their spelling or by what was known before.
    silence: Mutex<Silence>,
}

impl<'a> Told<'a> {
    fn new(once: &'a Once, picture: &'a Picture) -> Self {
        Self {
            once,
            picture,
            said: Mutex::default(),
            stood: Mutex::default(),
            awaited: Mutex::default(),
            silence: Mutex::new(picture.silence()),
        }
    }

    fn awaited(&self) -> Option<Unread> {
        lock(&self.awaited).clone()
    }

    /// Asks for each folder for which the declarations of a snapshot may ask that holds the files of all `snapshots`: a
    /// project that is left out of the tree of one may stand in that of all.
    fn asks_for(&self, snapshots: &[&Arc<Snapshot>]) {
        let roots: Vec<Folder> = (snapshots.iter()).flat_map(|one| roots_of(one)).collect();
        for root in &roots {
            self.resolve(root);
        }
        let files = snapshots.iter();
        for file in files.flat_map(|one| one.all::<project::ProjectKind>()) {
            let Some(root) = root_of(&file.origin) else {
                continue;
            };
            let named = file.definition.workspaces.iter();
            let named = named.filter(|one| one.node.is_none() && !roots.contains(&one.path));
            for one in named {
                self.resolve_named(&one.path, &root);
            }
        }
    }

    /// What `makes` makes of the answer to `of`, with whether the disk said it now.
    fn asked<T: Default>(&self, of: &Search, makes: impl FnOnce(&dyn Resolve) -> T) -> (T, bool) {
        let unread = match self.picture.searched(of, None) {
            Ok(known) => match known.given.made(|_, places| makes(places)) {
                Ok(made) => {
                    if known.is_silent {
                        self.picture.is_without(&mut lock(&self.silence), of);
                    }
                    return (made, !known.is_silent);
                }
                Err(_) => self.picture.again(of),
            },
            Err(unread) => unread,
        };
        if unread.is_awaited() {
            lock(&self.awaited).get_or_insert(unread);
        } else {
            self.picture.is_without(&mut lock(&self.silence), of);
        }
        (T::default(), false)
    }

    fn lies(&self, folder: &Folder, beside: Option<&Folder>) -> Resolution {
        let by = (folder.clone(), beside.cloned());
        if let Some(said) = lock(&self.said).get(&by) {
            return said.clone();
        }
        let said = self.once.known(folder, beside).unwrap_or_else(|| {
            let of = Search::lies(folder.clone(), beside.cloned());
            let (said, is_of_now) = self.asked(&of, |places| match beside {
                Some(beside) => places.resolve_named(folder, beside),
                None => places.resolve(folder),
            });
            if is_of_now {
                self.once.hears(folder, beside, &said);
            }
            said
        });
        lock(&self.said).insert(by, said.clone());
        said
    }
}

impl Named for Told<'_> {
    /// What is made while nobody knows one yet is not kept. What is made while one gives no answer is, so that a drive which is away
    /// for days does not have the writer make it anew for each session that begins.
    fn lasts(&self) -> Lasts {
        let silence = lock(&self.silence);
        if self.awaited().is_some() {
            Lasts::NotAtAll
        } else if silence.is_none() {
            Lasts::Always
        } else {
            Lasts::While(silence.clone())
        }
    }

    fn is_still(&self, silence: &Silence) -> bool {
        self.picture.is_still(silence)
    }
}

impl Resolve for Told<'_> {
    fn system(&self) -> System {
        self.once.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.lies(folder, None)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        if may(folder) {
            self.lies(folder, Some(folder))
        } else {
            Resolution::default()
        }
    }

    fn stands(&self, path: &str) -> Stands {
        if let Some(stood) = lock(&self.stood).get(path) {
            return stood.clone();
        }
        let stood = self.once.stood(path).unwrap_or_else(|| {
            let Ok(at) = Folder::new(path.to_owned()) else {
                return Stands::Other;
            };
            let (stood, is_of_now) =
                self.asked(&Search::stands(at), |places| Some(places.stands(path)));
            if let Some(stood) = stood.as_ref().filter(|_| is_of_now) {
                self.once.hears_what_stands(path, stood);
            }
            stood.unwrap_or(Stands::Other)
        });
        lock(&self.stood).insert(path.to_owned(), stood.clone());
        stood
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        self.lies(folder, Some(beside))
    }
}

#[cfg(test)]
mod tests;
