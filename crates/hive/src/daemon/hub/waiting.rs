//! What the jobs of the hub do with a session whose folder gives no answer (`waits.rs`).
//!
//! A job of the writer asks no disk. It goes by what was read last (`picture.rs`), and where nobody knows the folder of a
//! session whose run it would open, or the checkouts by which that run is filed (`defined/below.rs`), the input waits in the
//! place of the log. What is decided of it is decided before, as
//! ever, so whoever asked has an answer. A session that the log holds already waits for nothing: its run has its project,
//! and only the record of a folder that nobody knows is left to a later input, where one comes.
//!
//! Each line of a transcript names the folder of its session as well. Where nobody knows it, the lines are left where they are,
//! and the part that read them hands them again.
//!
//! **The first file of a session that is left opens its run.** The transcripts of the workers of a session name it too, and each
//! its own folder, and the run is filed by the folder of whichever is taken first. So while something of a session is left that
//! the log does not hold, every file of it that came later is left as well ([`AllLeft::stands_before`]). A file keeps its place
//! until the log holds what stood in it ([`InItsJob`]). No job that fails takes it away, for whatever reason, since the importer
//! hands the lines again.
//!
//! **An answer counts from the moment on at which the session began.** A repository may be cloned, or a worktree added, and a
//! session begins there at once, where a look a moment before found nothing. So its folder and its checkouts are looked at
//! once more: before the job of its first hook, or behind the first look of the importer. A hook says when its session
//! began by its stamp, and a transcript by its first line.
//!
//! A job that met such a folder in any other way fails, and the store takes back what it wrote ([`JobDoor::is_known`]).
//! So nothing in the log rests on a folder of which nobody knows.
//!
//! **A folder that answers holds nothing up for a tick.** The first look at a new transcript leaves it, as nobody asked for its
//! folder before. So the importer waits a moment for the disk after a tick that left something, on its own thread, and ticks
//! once more where that was enough ([`Leaving::takes_soon`]). Such a look counts for none of the looks by which something is
//! forgotten, as those stand for time.
//!
//! **What was left is asked for in each pass of the drain** ([`Leaving::asks_again`]). An answer counts for a minute, and the
//! importer asks for a transcript that rests once in twelve of its ticks, which take a minute and what each of them did. If
//! nobody asked in between, the answer to its last look would be too old at each look, and the transcript would never be read. So
//! what is known of the folder and its checkouts is no older than a pass whenever the importer comes. That ends once the lines were taken. It
//! ends too where no look of the importer came to them for [`FORGOTTEN_AFTER`] looks, as their file is gone or is not read any
//! more. Where it comes back, the first look asks anew.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hive_api::contract::views::{SessionThatWaits, SessionsThatWait, WAIT_MOST};
use hive_core::event::Event;
use hive_core::event::workspace::Folder;
use hive_core::id::{NodeId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;
use hive_rules::sanitizer::rules::seen_in;
use hive_store::contract::StoreError;
use hive_store::ingest::Seen;
use hive_store::projections::tree::Tree;

use super::super::diagnostics::Diagnostics;
use super::super::picture::{EndsWith, NotRead, Picture, Reported, Unread, WITHIN, Why};
use super::super::router::{Writing, knows_more};
use super::super::stamp::Stamp;
use super::super::through::JobDoor;
use super::super::waits::{Input, Kept, Life, Waits};
use super::{Checkouts, Viewed, lock};
use crate::import::importer::HEAD_TICKS;
use crate::sanitizer::Known;

/// After how many looks of the importer nothing is known any more of lines to which none of them came. It comes to each
/// transcript of which something is left once in [`HEAD_TICKS`], and may miss it three times in a row, as where another program
/// holds the file. One that was forgotten has lost its place before the other files of its session.
const FORGOTTEN_AFTER: u64 = 5 * HEAD_TICKS;

/// How many looks that were cut short count as one. A tick ends at a part that the store does not keep, so it says nothing of the
/// transcripts behind that. It counts for a little all the same: a part may be refused for good, and nobody waits behind a file
/// that is gone for longer than an hour of such ticks.
const CUT_SHORT: u64 = 12;

/// The sessions that wait, as the jobs hold them, and what they know of the disk.
#[derive(Clone)]
pub(super) struct Folders {
    pub(super) picture: Picture,
    pub(super) waits: Arc<Mutex<Waits>>,
    pub(super) said: Diagnostics,
    /// What was left of the files that the parts read ([`InItsJob::leaves`]).
    left: Arc<Mutex<AllLeft>>,
    /// The sessions of which the person was told that what comes of them is not kept now.
    unkept: Arc<Mutex<BTreeSet<SessionId>>>,
}

/// All that was left, and what the looks of the importer count.
#[derive(Default)]
struct AllLeft {
    /// One for a look that was cut short, none for one that follows another at once, and [`CUT_SHORT`] for any other.
    looks: u64,
    /// Whether the next look follows the last one at once ([`Leaving::takes_soon`]).
    is_next_at_once: bool,
    /// What they counted before the last one, which is the `looked` of each file that it came to.
    last: u64,
    /// By the number of its first line, with which the files of several may begin.
    of: HashMap<u64, Vec<Left>>,
    /// How many files were left so far.
    count: u64,
    /// The places of the files that name a session in the order in which they were left first.
    naming: HashMap<SessionId, BTreeSet<u64>>,
}

/// What a job found in lines of a file that it left.
#[derive(Clone)]
struct Left {
    /// How many bytes it read, and their number. A file that grew begins with them still.
    read: (usize, u64),
    seen: Vec<Seen>,
    runs: Runs,
    /// Those of `seen` that the log held as the job looked, which brings back what folded (`fold.rs`).
    filed: Vec<SessionId>,
    /// Its place among all that were left ([`AllLeft::naming`]).
    place: u64,
    /// The door by which it asked, so that whoever asks again asks the same.
    through: JobDoor,
    /// What the looks counted as the importer came to it last.
    looked: u64,
}

impl AllLeft {
    /// What was left of `lines`, or of the file that they are of before it grew.
    fn of(&mut self, lines: &[u8]) -> Option<&mut Left> {
        let of_one = self.of.get_mut(&number_of_the_first(lines))?;
        of_one.iter_mut().find(|left| left.begins(lines))
    }

    /// The place of the file that `lines`, which name the sessions `seen`, are of, or of what stood in it before. It may have
    /// grown since, or have been written anew: one with the same first line that names one of the sessions is taken for it.
    fn place_of(&self, lines: &[u8], seen: &[Seen]) -> Option<u64> {
        let of_one = self.of.get(&number_of_the_first(lines))?;
        let own = of_one.iter().filter(|left| left.names_one_of(seen));
        own.map(|left| left.place).min()
    }

    /// Forgets what was left of that file, and gives its place.
    fn takes(&mut self, lines: &[u8], seen: &[Seen]) -> Option<u64> {
        self.forgets(number_of_the_first(lines), |left| left.names_one_of(seen))
    }

    /// Forgets the files that `is_it` finds among those whose first line has the number `first`, and gives the first place of them.
    fn forgets(&mut self, first: u64, is_it: impl Fn(&Left) -> bool) -> Option<u64> {
        let of_one = self.of.get_mut(&first)?;
        let taken: Vec<Left> = of_one.extract_if(.., |left| is_it(left)).collect();
        if of_one.is_empty() {
            self.of.remove(&first);
        }
        for left in &taken {
            self.names_no_more(left);
        }
        taken.iter().map(|left| left.place).min()
    }

    /// Notes what was left of `lines`, the sessions `seen` among it, in the place of what was before, and gives the number of the
    /// first line with that place.
    fn leaves(&mut self, lines: &[u8], seen: &[Seen], of: &Of<'_>) -> (u64, u64) {
        let place = self.takes(lines, seen).unwrap_or_else(|| {
            self.count += 1;
            self.count
        });
        for one in seen {
            self.naming.entry(one.session).or_default().insert(place);
        }
        let left = Left {
            read: (lines.len(), number_of(lines)),
            seen: seen.to_vec(),
            runs: of.runs.clone(),
            filed: (seen.iter().map(|one| one.session))
                .filter(|session| of.is_filed(*session))
                .collect(),
            place,
            through: of.through.clone(),
            looked: self.looks,
        };
        let first = number_of_the_first(lines);
        self.of.entry(first).or_default().push(left);
        (first, place)
    }

    fn names_no_more(&mut self, left: &Left) {
        for one in &left.seen {
            if let Some(places) = self.naming.get_mut(&one.session) {
                places.remove(&left.place);
                if places.is_empty() {
                    self.naming.remove(&one.session);
                }
            }
        }
    }

    /// The sessions among `seen` of which another file was left before the one with the place `own`, or at all where it has none.
    fn stands_before(&self, own: Option<u64>, seen: &[Seen]) -> Vec<SessionId> {
        let own = own.unwrap_or(u64::MAX);
        let sessions = seen.iter().map(|one| one.session);
        let is_named_before = |session: &SessionId| {
            let places = self.naming.get(session);
            places.is_some_and(|places| places.range(..own).next().is_some())
        };
        sessions.filter(is_named_before).collect()
    }

    /// Notes that the importer looked at its transcripts, at all but where the look `is_cut`, and forgets what it did not come to for
    /// long.
    fn looked(&mut self, is_cut: bool) {
        self.last = self.looks;
        self.looks += match (std::mem::take(&mut self.is_next_at_once), is_cut) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) => CUT_SHORT,
        };
        let looks = self.looks;
        let is_forgotten = |left: &mut Left| left.looked + FORGOTTEN_AFTER * CUT_SHORT <= looks;
        let all = self.of.values_mut();
        let forgotten: Vec<Left> = all
            .flat_map(|of_one| of_one.extract_if(.., is_forgotten))
            .collect();
        self.of.retain(|_, of_one| !of_one.is_empty());
        for left in &forgotten {
            self.names_no_more(left);
        }
    }
}

impl Left {
    /// Whether `lines` begin with all that was left, and so with every session that it named.
    fn begins(&self, lines: &[u8]) -> bool {
        let (most, number) = self.read;
        lines
            .get(..most)
            .is_some_and(|read| number_of(read) == number)
    }

    fn names_one_of(&self, seen: &[Seen]) -> bool {
        let names = |one: &Seen| self.seen.iter().any(|own| own.session == one.session);
        seen.iter().any(names)
    }
}

fn number_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn number_of_the_first(lines: &[u8]) -> u64 {
    let first = lines.split(|&byte| byte == b'\n').next();
    number_of(first.unwrap_or_default())
}

/// Says whether lines that were left before would be left again, and has their folders asked for. A job of the writer holds
/// its view across its work, so whoever asks holds no lock of the hub (`hub/turn.rs`).
pub struct Leaving {
    pub(super) folders: Folders,
    pub(super) viewed: Arc<Mutex<Viewed>>,
    pub(super) checkouts: Option<Arc<dyn Checkouts>>,
    pub(super) shadow: Arc<Mutex<Writing>>,
    pub(super) node: NodeId,
}

impl Leaving {
    /// Whether `lines`, the next ones of a file, were left before and would be left again. It asks for the folders
    /// as the job did, and waits for the one job that runs at most.
    pub fn leaves(&self, lines: &[u8]) -> bool {
        let mut all = lock(&self.folders.left);
        let looks = all.looks;
        let left = all.of(lines).map(|left| {
            left.looked = looks;
            left.clone()
        });
        drop(all);
        left.is_some_and(|left| self.leaves_again(&left))
    }

    fn leaves_again(&self, left: &Left) -> bool {
        let all = lock(&self.folders.left);
        let before = all.stands_before(Some(left.place), &left.seen);
        drop(all);
        let viewed = lock(&self.viewed);
        let of = Of {
            tree: &viewed.tree,
            through: &left.through,
            checkouts: self.checkouts.as_deref(),
            node: self.node,
            runs: &left.runs,
        };
        self.folders
            .wait_for_one(&left.seen, &before, &of, &left.filed)
    }

    /// Whether something that the last look of the importer left would be taken now. It waits for the disk until each folder of
    /// that answered, for as long as `within` says at most, and not at all for one that is known to give no answer. Where it is so,
    /// the importer looks again at once.
    pub fn takes_soon(&self, within: Duration) -> bool {
        let all = lock(&self.folders.left);
        let of_the_last = |left: &&Left| left.looked == all.last;
        let left: Vec<Left> = all
            .of
            .values()
            .flatten()
            .filter(of_the_last)
            .cloned()
            .collect();
        drop(all);
        // Many sessions work in one folder. What was read before the last of them began counts for none, as in a job.
        let mut folders: HashMap<Reported, Option<Timestamp>> = HashMap::new();
        for left in &left {
            for folder in left.seen.iter().filter_map(|seen| here(seen, self.node)) {
                let since = folders.entry(left.through.as_reported(folder)).or_default();
                *since = (*since).max(left.through.began(folder));
            }
        }
        let picture = &self.folders.picture;
        let folders = RefCell::new(folders);
        picture.until((picture.now(), within), || {
            let mut awaited = None;
            // Each is asked for, as its checkouts are looked for only once it is known itself. One that is known is asked for once.
            folders.borrow_mut().retain(|folder, since| {
                let known = picture.reported_or_not(folder, *since).map(drop);
                let known = known.and_then(|()| match &self.checkouts {
                    Some(checkouts) => checkouts.is_known(folder, *since),
                    None => Ok(()),
                });
                let Err(unread) = known else {
                    return false;
                };
                // One of which none may come is handed on as well: its reading may have ended since it was asked for, and the
                // picture asks once more then.
                if unread.may_come() || awaited.is_none() {
                    awaited = Some(unread);
                }
                true
            });
            awaited.map_or(Ok(()), Err)
        });
        let takes = left.iter().any(|left| !self.leaves_again(left));
        lock(&self.folders.left).is_next_at_once = takes;
        takes
    }

    /// Begins a pass of the picture, as no scan goes by it: what the last pass was asked is read anew, and what nobody asks for
    /// any more is forgotten. Each folder of what was left is asked for in it, and its checkouts (the module doc). It waits
    /// for no disk.
    pub fn asks_again(&self) {
        self.folders.picture.asks_again();
        let all = lock(&self.folders.left);
        let left: Vec<Left> = all.of.values().flatten().cloned().collect();
        drop(all);
        for left in left {
            for folder in left.seen.iter().filter_map(|seen| here(seen, self.node)) {
                let _ = left.through.placed(folder);
                let _ = knows(self.checkouts.as_deref(), &left.through, folder);
            }
        }
    }

    /// Whether the disk answered since for something that kept the last pass of the writer of shadow mode from a decision
    /// ([`knows_more`]).
    pub fn has_shadow_know_more(&self) -> bool {
        let checkouts = self.checkouts.as_deref();
        checkouts.is_some_and(|checkouts| knows_more(&self.shadow, checkouts))
    }

    /// Whether everything is known by which the run of a session is filed that waits in `folder` since `since`. What nobody
    /// knows yet is waited for, for as long as the picture waits for an answer.
    ///
    /// # Errors
    ///
    /// The first thing of which nobody knows.
    pub fn is_known(&self, folder: &Reported, since: Timestamp) -> Result<(), Unread> {
        let Some(checkouts) = &self.checkouts else {
            return Ok(());
        };
        let picture = &self.folders.picture;
        let known = || checkouts.is_known(folder, Some(since));
        picture.until((picture.now(), WITHIN), known);
        known()
    }
}

/// Whether the checkouts that hold `folder`, a folder as the log holds it, are known, for a session whose run is opened.
fn knows(
    checkouts: Option<&dyn Checkouts>,
    through: &JobDoor,
    folder: &Folder,
) -> Result<(), NotRead> {
    let (Some(checkouts), Some(asked)) = (checkouts, through.asked(folder)?) else {
        return Ok(());
    };
    let known = checkouts.is_known(&asked, through.began(folder));
    known.map_err(|unread| unread.not)
}

/// The folder of a session, where it is one of the node `node`. That of another is asked about by nobody.
fn here(seen: &Seen, node: NodeId) -> Option<&Folder> {
    let (folder, workspace) = seen.folder.as_ref()?;
    (*workspace == folder.workspace(node)).then_some(folder)
}

/// The run in which each session of an input works, as the adapter was told it.
pub(super) type Runs = BTreeMap<SessionId, RunId>;

/// The runs that `events` name, those of one input.
pub(super) fn runs_of(events: &[Event]) -> Runs {
    let named = events
        .iter()
        .filter_map(|event| event.session.zip(event.run));
    named.collect()
}

/// What a job knows of the sessions of its input.
pub(super) struct Of<'a> {
    pub(super) tree: &'a Tree,
    pub(super) through: &'a JobDoor,
    pub(super) checkouts: Option<&'a dyn Checkouts>,
    pub(super) node: NodeId,
    pub(super) runs: &'a Runs,
}

impl Of<'_> {
    /// Says to the door when each session of `seen` began whose run the log does not hold ([`JobDoor::begin`]). `since` says it
    /// of a session. Where two begin in one folder, what was read before the later one counts for neither.
    pub(super) fn begin(&self, seen: &[Seen], since: impl Fn(SessionId) -> Option<Timestamp>) {
        let mut begun = BTreeMap::new();
        for one in seen.iter().filter(|one| !self.is_filed(one.session)) {
            if let Some(((folder, _), since)) = one.folder.as_ref().zip(since(one.session)) {
                let known = begun.entry(folder.clone()).or_insert(since);
                *known = since.max(*known);
            }
        }
        self.through.begin(begun);
    }

    /// Says to the door which sessions of `seen` have a run that the log holds, or gets with the events of this input.
    pub(super) fn files(&self, seen: &[Seen]) {
        let is_filed =
            |one: &&Seen| self.is_filed(one.session) || self.runs.contains_key(&one.session);
        for one in seen.iter().filter(is_filed) {
            self.through.filed(one.harness_id.as_str());
        }
    }

    /// Why nobody knows the folder of a session, where nobody does, or for one whose run the job opens the checkouts by which
    /// that is filed.
    fn unknown(&self, seen: &Seen) -> Option<NotRead> {
        self.unknown_of(seen, self.is_filed(seen.session))
    }

    /// The same of a session whose run the log holds, or held, where `is_filed`.
    fn unknown_of(&self, seen: &Seen, is_filed: bool) -> Option<NotRead> {
        let folder = here(seen, self.node)?;
        let known = self.through.placed(folder).map(drop);
        let known = known.and_then(|()| match is_filed {
            true => Ok(()),
            false => knows(self.checkouts, self.through, folder),
        });
        known.err()
    }

    /// The folder of a session as its input named it.
    fn named(&self, seen: &Seen) -> Option<String> {
        let folder = self.through.real(here(seen, self.node)?);
        Some(folder.as_str().to_owned())
    }

    /// Whether the log holds what the disk said of the folder of the session, which it is told once.
    fn is_recorded(&self, seen: &Seen) -> bool {
        let workspace = seen.folder.as_ref().map(|(_, workspace)| *workspace);
        workspace.is_none_or(|workspace| self.tree.recorded(workspace))
    }

    /// Whether the log holds the run of the session: the one that the input names, or that the ingest opens around it. Where no event
    /// is made of the input it names none, and Hive may have launched the session into one of another id. A launch alone says
    /// nothing where the input names a run: that of a session which never began holds none.
    pub(super) fn is_filed(&self, session: SessionId) -> bool {
        match self.runs.get(&session) {
            Some(run) => self.tree.run(*run).is_some(),
            None => self.tree.run(RunId::derived(session)).is_some() || self.tree.launched(session),
        }
    }

    /// Whether the folder of the session gives no answer now, and not only none yet.
    fn is_silent(&self, seen: &Seen) -> bool {
        here(seen, self.node).is_some_and(|folder| self.through.is_silent(folder))
    }
}

/// Why what a part read in a file is not taken now (`InItsJob::leaves`). The part hands it again.
#[derive(Clone, Copy, Debug)]
pub(in crate::daemon) struct Later;

impl std::fmt::Display for Later {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a session in it waits for its folder, or no answer came yet for that one")
    }
}

impl std::error::Error for Later {}

/// A part that was read in a file, in the job that takes it. What was left of the file is forgotten once the store keeps the job,
/// and at no other time: where it does not, the part is handed again, and until then no other file of its session goes before it.
#[derive(Clone)]
pub(super) struct InItsJob {
    folders: Folders,
    /// Where the file stands among what was left ([`AllLeft::leaves`]).
    noted: Arc<Mutex<Option<(u64, u64)>>>,
}

impl InItsJob {
    pub(super) fn new(folders: Folders) -> Self {
        Self {
            folders,
            noted: Arc::default(),
        }
    }

    /// The log holds the part.
    pub(super) fn is_taken(&self) {
        let noted = lock(&self.noted).take();
        if let Some((first, place)) = noted {
            lock(&self.folders.left).forgets(first, |left| left.place == place);
        }
    }

    /// Makes `seen`, the sessions of what a part read in a file, fit for the ingest. A session that waits keeps its file waiting
    /// too: taken before its hooks, the lines would open its run without a project.
    ///
    /// # Errors
    ///
    /// [`Later`], where one of them waits, or no answer came yet for the folder of one that the log does not hold. A folder
    /// that the log does not hold is waited for too, but only while it may answer at once: that of a session which goes on
    /// may be named by no later line. Or another file was left before which opens the run of one.
    pub(super) fn leaves(
        &self,
        lines: &[u8],
        seen: &mut [Seen],
        of: &Of<'_>,
    ) -> Result<(), StoreError> {
        let folders = &self.folders;
        let left = lock(&folders.left);
        let before = left.stands_before(left.place_of(lines, seen), seen);
        drop(left);
        if folders.wait_for_one(seen, &before, of, &[]) {
            lock(&folders.left).leaves(lines, seen, of);
            return Err(StoreError::new(Later));
        }
        let mut left = lock(&folders.left);
        // A job before this one may have opened the run, and the store may keep neither.
        let was_left = left.place_of(lines, seen).is_some();
        if was_left || !seen.iter().all(|one| of.is_filed(one.session)) {
            *lock(&self.noted) = Some(left.leaves(lines, seen, of));
        }
        drop(left);
        goes_on(seen, of);
        Ok(())
    }
}

/// Why what came of a session that waits could not be kept now, as its file does not read or is not written. Whoever brought it
/// brings it again, and no other session waits for that.
#[derive(Debug)]
pub(in crate::daemon) struct NotKept(io::Error);

impl std::fmt::Display for NotKept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "what comes of a session that waits is not kept now: {}",
            self.0
        )
    }
}

impl std::error::Error for NotKept {}

/// Whether `error` is that of a job which could not keep what came of a session that waits.
pub(super) fn is_not_kept(error: &StoreError) -> bool {
    use std::error::Error as _;
    error.source().is_some_and(|why| why.is::<NotKept>())
}

impl Folders {
    /// The sessions that wait, as the person is told of them, and `None` where none does. Where the folder of what is
    /// kept does not list, nobody knows whether one waits, and it is `None` too: the log of the daemon and the doctor
    /// say that. A folder is named where its name passes as it is, by the values of the vault and by the patterns that are
    /// `known` now. Where nobody can say so, as while the sanitizer is closed, the name is left out.
    pub(super) fn to_the_person(&self, known: Option<&Known>) -> Option<SessionsThatWait> {
        let waits = lock(&self.waits);
        let (count, mut waiting) = (waits.count(), waits.waiting());
        drop(waits);
        if count == 0 {
            return None;
        }
        let values = known.and_then(|known| match known {
            Known::Now(values) => Some(values),
            Known::Before { .. } => None,
        });
        let passes = |folder: &Folder| {
            values.is_some_and(|values| {
                let seen = seen_in(folder.as_str(), &**values);
                seen.unsearched().is_none() && seen.stands().is_none()
            })
        };
        waiting.sort_by_key(|one| (one.first, one.session));
        let first = waiting.into_iter().filter_map(|one| {
            Some(SessionThatWaits {
                session: one.session,
                // The daemon named the folder of the file after it.
                harness: HarnessName::try_from(one.harness).ok()?,
                folder: Some(one.folder).filter(passes),
                since: one.first,
                kept: u32::try_from(one.inputs).unwrap_or(u32::MAX),
                lost: (one.lost > 0).then(|| u32::try_from(one.lost).unwrap_or(u32::MAX)),
            })
        });
        Some(SessionsThatWait {
            count: u32::try_from(count).unwrap_or(u32::MAX),
            first: first.take(WAIT_MOST).collect(),
        })
    }

    pub(super) fn new(picture: Picture, waits: Waits, said: Diagnostics) -> Self {
        Self {
            picture,
            waits: Arc::new(Mutex::new(waits)),
            said,
            left: Arc::default(),
            unkept: Arc::default(),
        }
    }

    /// Why a session waits that began at `since` in `folder`: that of the folder, or of the checkouts that hold it. It waits for
    /// neither where both are known by now.
    fn waits_for(
        &self,
        checkouts: Option<&dyn Checkouts>,
        folder: &str,
        since: Timestamp,
    ) -> Option<Unread> {
        let folder = Folder::new(folder.to_owned()).map(Reported::by_a_hook);
        let (folder, since) = (folder.ok()?, Some(since));
        let known = self.picture.reported_or_not(&folder, since).map(drop);
        let known = known.and_then(|()| {
            checkouts.map_or(Ok(()), |checkouts| checkouts.is_known(&folder, since))
        });
        known.err()
    }

    /// Whether the folder for which a session waits answers, so that it waits for the checkouts that hold it.
    fn is_there(&self, folder: &str) -> bool {
        let folder = Folder::new(folder.to_owned()).map(Reported::by_a_hook);
        matches!(
            folder.map(|folder| self.picture.reported(&folder)),
            Ok(Ok(_))
        )
    }

    /// Keeps an input of a session that waits. One whose wait has an end loses nothing, and one that is posted goes behind what waits
    /// already, as it would in the log. One that comes again keeps its place.
    fn keeps_one(
        &self,
        waits: &mut Waits,
        (harness, session): (&str, SessionId),
        mut input: Input,
        checkouts: Option<&dyn Checkouts>,
    ) -> Result<Kept, StoreError> {
        let behind = |own| {
            let behind = waits.behind(session);
            behind.map_or(own, |behind| behind.max(own))
        };
        let kept = waits.order_of(session, &input.stamp);
        input.said.order = kept.or(input.said.order.map(behind));
        let input = &input;
        let waits_for = waits.folder_of(session);
        let folder = waits_for.as_ref().unwrap_or(&input.said.folder);
        let since = waits.since(session).unwrap_or(input.stamp.at);
        let unread = self.waits_for(checkouts, folder, since);
        let is_told = |unread: &Unread| unread.not.why.as_ref().is_some_and(Why::is_gone_or_broken);
        let is_nowhere = unread.as_ref().is_some_and(is_told);
        let is_for_a_day = unread.is_some_and(|unread| unread.ends() == EndsWith::WithADay);
        let kept = if is_for_a_day {
            waits.keep_past_the_bound((harness, session), input)
        } else {
            waits.keep((harness, session), input)
        };
        if waits_for.is_none() && matches!(kept, Ok(Kept::Waits)) {
            self.said.say(if is_nowhere {
                format!(
                    "hive daemon: nothing is at the folder of session {session}, or its disk is broken. It may come back, so what comes of it waits for a day at most"
                )
            } else if self.is_there(&input.said.folder) {
                let at_most = if is_for_a_day { ", or after a day" } else { "" };
                format!(
                    "hive daemon: nobody knows yet which checkout the folder of session {session} is in, so what comes of it waits and goes to the log once that is known{at_most}"
                )
            } else {
                format!(
                    "hive daemon: the folder of session {session} gives no answer, so what comes of it waits and goes to the log once the folder answers"
                )
            });
        }
        let mut unkept = lock(&self.unkept);
        let Err(error) = kept else {
            unkept.remove(&session);
            return kept.map_err(StoreError::new);
        };
        if unkept.insert(session) {
            self.said.say(format!(
                "hive daemon: what comes of session {session}, which waits for its folder, is not kept now and is brought again: {error}"
            ));
        }
        Err(StoreError::new(NotKept(error)))
    }

    /// Has the input of the sessions `seen` wait, where one of them does, and gives what became of it. `input` makes it, with the
    /// folder that it names, and that for which its session waits where it names none. Where it is `None` the session goes on, and a
    /// folder that nobody knows is taken out of `seen`.
    ///
    /// # Errors
    ///
    /// Where it could not be kept. Whoever brought it brings it again.
    pub(super) fn keeps(
        &self,
        harness: &str,
        seen: &mut [Seen],
        of: &Of<'_>,
        input: impl FnOnce(String) -> Result<Input, StoreError>,
    ) -> Result<Option<Kept>, StoreError> {
        let mut waits = lock(&self.waits);
        let waits_for = seen.iter().find_map(|one| {
            // What came before it waits still, whatever is known of the folder by now.
            if let Some(folder) = waits.folder_of(one.session) {
                return Some((one.session, of.named(one).unwrap_or(folder)));
            }
            of.unknown(one).filter(|_| !of.is_filed(one.session))?;
            Some((one.session, of.named(one)?))
        });
        let Some((session, folder)) = waits_for else {
            drop(waits);
            goes_on(seen, of);
            return Ok(None);
        };
        let kept = self.keeps_one(&mut waits, (harness, session), input(folder)?, of.checkouts)?;
        let lost = waits.lost(session);
        drop(waits);
        if lost == 1 && kept == Kept::Lost {
            self.said.say(format!(
                "hive daemon: session {session} waits for its folder and has no more room, so what comes of it now is lost"
            ));
        }
        Ok(Some(kept))
    }

    /// Whether an input with this stamp waits.
    pub(super) fn has(&self, stamp: &Stamp) -> bool {
        lock(&self.waits).has(stamp)
    }

    /// Notes that the importer looked at its transcripts, and whether that look was cut short.
    pub(super) fn looked(&self, is_cut: bool) {
        lock(&self.left).looked(is_cut);
    }

    /// Whether lines of a file that name the sessions `seen` are left, where another file was left before these that names those
    /// of `before`. The log held those of `filed`. Each of them is asked for, so that one tick brings them all.
    fn wait_for_one(
        &self,
        seen: &[Seen],
        before: &[SessionId],
        of: &Of<'_>,
        filed: &[SessionId],
    ) -> bool {
        let waits = lock(&self.waits);
        let is_left = |one: &&Seen| {
            let is_filed = of.is_filed(one.session) || filed.contains(&one.session);
            let is_known = of.unknown_of(one, is_filed).is_none();
            if waits.holds(one.session) {
                return true;
            }
            if is_filed {
                !is_known && !of.is_recorded(one) && !of.is_silent(one)
            } else {
                !is_known || before.contains(&one.session)
            }
        };
        seen.iter().filter(is_left).count() > 0
    }

    /// Takes the events of each session that waits out of a body of telemetry, which names no folder and would open its
    /// run without one. `input` makes the body wait with the session, by the folder for which it waits and what the body says of it.
    ///
    /// # Errors
    ///
    /// Where the body could not be kept.
    pub(super) fn keeps_telemetry(
        &self,
        harness: &str,
        events: &mut Vec<Event>,
        input: impl Fn(String, Life) -> Input,
        checkouts: Option<&dyn Checkouts>,
    ) -> Result<(), StoreError> {
        let mut waits = lock(&self.waits);
        let sessions: BTreeSet<_> = events.iter().filter_map(|event| event.session).collect();
        for session in sessions {
            let Some(folder) = waits.folder_of(session) else {
                continue;
            };
            let of_it = events.iter().filter(|event| event.session == Some(session));
            let input = input(folder, Life::of(of_it));
            self.keeps_one(&mut waits, (harness, session), input, checkouts)?;
            events.retain(|event| event.session != Some(session));
        }
        Ok(())
    }
}

/// Makes `seen` fit for the ingest where nobody waits: a folder of which nobody knows is recorded with the first later line that
/// comes once somebody does.
pub(super) fn goes_on(seen: &mut [Seen], of: &Of<'_>) {
    for one in seen {
        if of.unknown(one).is_some() && of.is_filed(one.session) {
            one.folder = None;
        }
    }
}

#[cfg(test)]
mod tests;
