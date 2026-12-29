//! What the jobs of the hub do with a file whose folder gives no answer.
//!
//! Each line of a transcript names the folder of its session. The job that takes the lines asks no disk for it: it goes by what
//! was read last (`picture.rs`). Where nobody knows the folder of a session whose run it would open, the lines are left where
//! they are, and the part that read them hands them again. A session that the log holds already waits for no folder that gives no
//! answer: its run has its project, and only the record of that folder is left to a later line, where one comes.
//!
//! **The first file of a session that is left opens its run.** The transcripts of the workers of a session name it too, and each
//! its own folder, and the run is filed by the folder of whichever is taken first. So while something of a session is left that
//! the log does not hold, every file of it that came later is left as well ([`AllLeft::stands_before`]). A file keeps its place
//! until the log holds what stood in it ([`InItsJob`]). No job that fails takes it away, for whatever reason, since the importer
//! hands the lines again.
//!
//! A job that met such a folder in any other way fails, and the store takes back what it wrote ([`JobDoor::is_known`]).
//! So nothing in the log rests on a folder of which nobody knows.
//!
//! **What was left is asked for in each pass of the drain** ([`Leaving::asks_again`]). An answer counts for a minute, and the
//! importer asks for a transcript that rests once in twelve of its ticks, which take a minute and what each of them did. If
//! nobody asked in between, the answer to its last look would be too old at each look, and the transcript would never be read. So
//! what is known of the folder is no older than a pass whenever the importer comes. That ends once the lines were taken. It
//! ends too where no look of the importer came to them for [`FORGOTTEN_AFTER`] looks, as their file is gone or is not read any
//! more. Where it comes back, the first look asks anew.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::{Arc, Mutex};

use hive_core::event::Event;
use hive_core::event::workspace::Folder;
use hive_core::id::{NodeId, RunId, SessionId};
use hive_store::contract::StoreError;
use hive_store::ingest::Seen;
use hive_store::projections::tree::Tree;

use super::super::picture::{NotRead, Picture};
use super::super::through::JobDoor;
use super::{Viewed, lock};
use crate::import::importer::HEAD_TICKS;

/// After how many looks of the importer nothing is known any more of lines to which none of them came. It comes to each
/// transcript of which something is left once in [`HEAD_TICKS`], and may miss it three times in a row, as where another program
/// holds the file. One that was forgotten has lost its place before the other files of its session.
const FORGOTTEN_AFTER: u64 = 5 * HEAD_TICKS;

/// How many looks that were cut short count as one. A tick ends at a part that the store does not keep, so it says nothing of the
/// transcripts behind that. It counts for a little all the same: a part may be refused for good, and nobody waits behind a file
/// that is gone for longer than an hour of such ticks.
const CUT_SHORT: u64 = 12;

/// What the jobs know of the disk in the place of asking it, and what was left for it.
#[derive(Clone)]
pub(super) struct Folders {
    pub(super) picture: Picture,
    /// What was left of the files that the parts read ([`InItsJob::leaves`]).
    left: Arc<Mutex<AllLeft>>,
}

/// All that was left, and what the looks of the importer count.
#[derive(Default)]
struct AllLeft {
    /// One for a look that was cut short, and [`CUT_SHORT`] for any other.
    looks: u64,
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
        self.looks += if is_cut { 1 } else { CUT_SHORT };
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
        let Some(left) = left else {
            return false;
        };
        let before = all.stands_before(Some(left.place), &left.seen);
        drop(all);
        let viewed = lock(&self.viewed);
        let of = Of {
            tree: &viewed.tree,
            through: &left.through,
            node: self.node,
            runs: &left.runs,
        };
        self.folders
            .wait_for_one(&left.seen, &before, &of, &left.filed)
    }

    /// Begins a pass of the picture, as no scan goes by it: what the last pass was asked is read anew, and what nobody asks for
    /// any more is forgotten. Each folder of what was left is asked for in it (the module doc). It waits for no disk.
    pub fn asks_again(&self) {
        self.folders.picture.asks_again();
        let all = lock(&self.folders.left);
        let left: Vec<Left> = all.of.values().flatten().cloned().collect();
        drop(all);
        for left in left {
            for folder in left.seen.iter().filter_map(|seen| here(seen, self.node)) {
                let _ = left.through.placed(folder);
            }
        }
    }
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
    pub(super) node: NodeId,
    pub(super) runs: &'a Runs,
}

impl Of<'_> {
    /// Why nobody knows the folder of a session, where nobody does.
    fn unknown(&self, seen: &Seen) -> Option<NotRead> {
        self.through.placed(here(seen, self.node)?).err()
    }

    /// Whether the log holds what the disk said of the folder of the session, which it is told once.
    fn is_recorded(&self, seen: &Seen) -> bool {
        let workspace = seen.folder.as_ref().map(|(_, workspace)| *workspace);
        workspace.is_none_or(|workspace| self.tree.recorded(workspace))
    }

    /// Whether the log holds the run of the session: the one that the input names, or that the ingest opens around it. Where no event
    /// is made of the input it names none, and Hive may have launched the session into one of another id. A launch alone says
    /// nothing where the input names a run: that of a session which never began holds none.
    fn is_filed(&self, session: SessionId) -> bool {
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
        f.write_str("no answer came yet for the folder of a session in it")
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

    /// Makes `seen`, the sessions of what a part read in a file, fit for the ingest.
    ///
    /// # Errors
    ///
    /// [`Later`], where no answer came yet for the folder of one that the log does not hold. A folder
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

impl Folders {
    pub(super) fn new(picture: Picture) -> Self {
        Self {
            picture,
            left: Arc::default(),
        }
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
        let is_left = |one: &&Seen| {
            let is_known = of.unknown(one).is_none();
            if of.is_filed(one.session) || filed.contains(&one.session) {
                !is_known && !of.is_recorded(one) && !of.is_silent(one)
            } else {
                !is_known || before.contains(&one.session)
            }
        };
        seen.iter().filter(is_left).count() > 0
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
