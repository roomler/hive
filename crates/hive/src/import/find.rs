//! Which file a transcript is, for a reader beside the importer, and the read of that file.
//!
//! The importer is the one authority over which file is a session's or a worker's
//! ([`super::importer`], Which file is a transcript's): it judges the names, the first line that
//! names a session, the identity of the file and the rights on every folder over it. So it says
//! which file it bound ([`Places::find`]), by the key of the transcript
//! (`hive_claude::transcript::file::Of::key`), and a reader never makes that judgement again, and
//! never follows a path that a request or a hook names.
//!
//! # The places
//!
//! The places are what the last tick left. The importer makes them after the tick and swaps them
//! whole, so a reader never waits for a tick and a tick never for a reader. They are found by the
//! home and the harness ([`of`]) from the start of the importer until it goes, and are shared by
//! every reader of the process. Once it went, each transcript is [`Finding::NotLooked`]. A tick is
//! whole for the places where it read the list of folders, walked each folder and kept what it
//! marked. Where its reads then end early, as the store stops them or the system has no more open
//! files, what it bound before holds: a session that is bound to no file yet, and of which it found
//! one that it did not get to, is not looked at, and one whose bound file is gone stays gone, though
//! another file of it lies there, until a tick binds that. A tick that does not read the list of folders, or whose walks end early for want of open
//! files, leaves what the tick before found of each transcript. It says of no other that none is
//! listed: the importer is not sure of it where this tick refused a folder or the tick before was
//! not sure, and has not looked at it otherwise.
//!
//! A mark does not wait for the end of its tick. The importer refuses each marked session here as it
//! writes the mark, before it reads any transcript and also where the tick ends early, so a right
//! that is gone again when the tick ends is not missed by the readers either.
//!
//! # Before the first whole tick
//!
//! An importer that starts reads from the whole log how far it read each transcript, and that takes
//! the longer the more the log holds. The readers do not wait for it: the memory in the home names
//! the file that each session was bound to, and until the first whole tick a transcript is that
//! file, where
//!
//! - no mark stands on the file, on its session or on a folder over it, and none that an older build
//!   set and that is doubted still;
//! - the file bore a name of its session where a tick last found it, under a folder that was on the
//!   list as the importer started;
//! - and at the moment when a reader asks that folder is on the list still, and that very file lies
//!   there, under the very folders under which that tick found it, each by its identity, so that no
//!   folder with a mark came over it.
//!
//! Every other transcript is [`Finding::NotLooked`] until then, one that was moved, removed or
//! replaced since the last tick among them, as the tick finds what became of it. What another
//! account may do now, the read sees as at any other time (The read), and what it did while no
//! importer ran, no tick sees either. A mark that a tick sets before one was whole takes the place
//! away. A file with a line that names another session is known to a tick alone, so it is given
//! until the first one.
//!
//! What a [`Finding`] says of a transcript:
//!
//! - the file that it is bound to, where the tick found that file under a name of its session
//!   ([`Finding::At`]);
//! - that the file is not the transcript any more ([`Finding::Gone`]): no tick finds it, or it lies
//!   under the name of another session, or a line of it names another session since, which are the
//!   files that the importer does not read either;
//! - that the file or its session is marked and the importer has not read on
//!   ([`Finding::Refused`]), or that the only files of its name are refused or marked;
//! - and otherwise that the importer took no file for it ([`Finding::NoneListed`]), but where the
//!   tick refused a listed folder or a folder under one, or could not read a listed folder: a file
//!   of the transcript may lie there, so the importer is not sure ([`Finding::NotSure`]).
//!
//! # The read
//!
//! A [`Place`] holds no open file. A read goes down from the listed folder again at each open
//! ([`Place::open`]), as the walk of the importer goes ([`super::walk::down`]): the way to the
//! listed folder and the folder itself are judged, each folder of the path is opened relative to
//! the one above it, as itself, and judged, and so is the file, whose identity must be the one that
//! is bound. The file is judged again after each read, and what was read is dropped where that
//! judgement refuses ([`Reading::read_at`]). So a right that another account gets between two looks
//! is seen, and a file that is put at the path is never read.
//!
//! A look that judges each folder costs its time, above all on Windows. So a reader that looks often
//! may ask first whether the file changed at all ([`Place::glance`]), which judges nothing and gives
//! nothing of the file but its length and its time. A right that another account got since is seen at
//! the next open alone, so such a reader opens the file after a while also where nothing changed.
//!
//! A want of open files or memory, and another program that holds the file or a folder over it, say
//! nothing of who may write it: the read gives nothing now, and a later look asks again
//! ([`Unopened::Wanting`], [`Unopened::Locked`]). The importer marks no file that another program
//! holds either ([`super::importer`], The read), so the file is found meanwhile. What lies under a
//! folder that another program holds is not looked at until that program lets it go, or is refused
//! where another account could be the one that holds it ([`super::importer`], A folder that another
//! program holds).
//!
//! A place holds until the places change ([`Places::ticked`]): a mark moves the byte from which its
//! file may be shown ([`Place::from`]). A reader asks for the place again at each look, and holds
//! none past one. A right that another account had is not seen by a look that lies whole between the
//! end of that right and the write of the mark of the tick that saw it, which is at most the time of
//! the walks of that tick. What a judgement of a reader refuses marks nothing, as the marks are the
//! importer's: a right that comes and goes between two ticks, or on a file that no tick opens while
//! it stands, leaves no mark whether a reader saw it or not.
//!
//! No path and no line of a transcript stands in an error or in the text for debugging of anything
//! here.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use hive_core::id::ExternalId;
use tokio::sync::watch;

use super::folders::{self, Looks};
use super::handle::{Handle, Identity, Opened, held, wanting};
use super::memory::Memory;
use super::walk::{self, Down, Judge, What};

/// The places of the importers that run in this process, by their home and their harness: one for
/// each harness of the daemon, but in a test that runs several.
static RUNNING: Mutex<Vec<Running>> = Mutex::new(Vec::new());

/// The places of one importer that runs.
struct Running {
    /// Its home.
    home: PathBuf,
    /// Its harness.
    harness: &'static str,
    /// Its places.
    places: Arc<Places>,
}

/// The places of the importer of `harness` in `home`, while one runs.
pub fn of(home: &Path, harness: &str) -> Option<Arc<Places>> {
    lock(&RUNNING)
        .iter()
        .find(|running| running.home == home && running.harness == harness)
        .map(|running| Arc::clone(&running.places))
}

/// Which file each transcript is, as the last tick of an importer left it.
pub struct Places {
    /// The home of the importer.
    home: PathBuf,
    /// The harness whose transcripts it reads.
    harness: &'static str,
    /// What the last tick left, swapped whole.
    left: Mutex<Arc<Left>>,
    /// The ticks so far.
    ticked: watch::Sender<u64>,
}

/// What a tick left, or before the first whole one what the memory in the home names.
#[derive(Default)]
struct Left {
    /// Whether a whole tick was made, by an importer that runs.
    looked: bool,
    /// Until one was, the file of each transcript that the memory names, by its key.
    remembered: BTreeMap<String, Remembered>,
    /// What it says of a transcript of which it found nothing: none listed, not sure, as it refused
    /// a folder or could not read one, or not looked at, as it ended before it was through them or
    /// another program held one.
    rest: Finding,
    /// The finding of each transcript of which it found something, by its key.
    of: BTreeMap<String, Finding>,
    /// What it says of each session beside the list whose folder kept something back, by its key, and of
    /// its workers, of whom it found nothing.
    kept_back: BTreeMap<String, Finding>,
}

/// Where the memory in the home says that the file of a transcript lay.
#[derive(Clone)]
struct Remembered {
    /// The place.
    place: Place,
    /// The identities of the folders above the file, from the listed folder to the one that holds it.
    above: Vec<Identity>,
}

/// What the importer says of a transcript.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Finding {
    /// The file that it is bound to.
    At(Place),
    /// No whole tick was made yet and the memory in the home does not name a file of it that is
    /// there (the module doc, Before the first whole tick), the last tick did not get to it, as
    /// another program holds its file or a folder where it lies or may lie, or as the tick ended
    /// early, the daemon left its first lines for later
    /// ([`NotNow`](super::importer::NotNow)), or the importer went.
    #[default]
    NotLooked,
    /// The importer took no file under a listed folder for it: none bears its name, or none that
    /// does holds a line that names its session yet. Each listed folder was read.
    NoneListed,
    /// The importer knows no file of it, and it refused a listed folder or a folder under one, or
    /// could not read a listed folder, so a file of it may lie there. The daemon says which folder
    /// once, and `hive import transcripts` names each that is refused.
    NotSure,
    /// It was bound to a file that is not its transcript any more: the last tick did not find that
    /// file under a name of its session, or its lines name another session since.
    Gone,
    /// Another account may have written its file, or a folder over it, and the importer has not
    /// read on since.
    Refused,
}

/// Where the file of a transcript lies, which file it is, and from where it may be shown. It is
/// cheap to clone and holds no open file: a reader opens, reads and closes on each look.
#[derive(Clone, PartialEq, Eq)]
pub struct Place {
    /// The listed folder.
    pub(super) listed: Arc<Path>,
    /// The path of the file under it.
    pub(super) under: Arc<Path>,
    /// The identity of the file.
    pub(super) identity: Identity,
    /// The byte from which it may be shown.
    pub(super) from: u64,
}

/// What tells that the file of a transcript changed ([`Place::glance`]). It says nothing of who may
/// write the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glance {
    /// How long it is.
    pub length: u64,
    /// When it was last written, where the system tells it.
    pub modified: Option<SystemTime>,
}

/// The file of a transcript, held open under its judgement.
pub struct Reading<'a> {
    /// The file.
    file: Handle,
    /// The judgement of its handle.
    judge: &'a dyn Judge,
    /// Where it was opened.
    path: PathBuf,
}

/// Why a read of a place gives nothing. It names no path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unopened {
    /// No file lies there, or a link, a junction or another thing that is no plain file does.
    Gone,
    /// Another file lies there than the one that is bound.
    Another,
    /// A judgement refused the file, a folder over it or the way to the listed folder, or the
    /// rights of one of them do not let the user open it.
    Refused,
    /// Another program holds the file or a folder over it so that it does not open or read now.
    Locked,
    /// The system had no more open files or memory for this process, which says nothing of the file.
    Wanting,
    /// The system failed to open, to judge or to read it.
    Failed(io::ErrorKind),
}

impl Places {
    /// What the last tick of the importer left of the transcript of `key`, which
    /// `hive_claude::transcript::file::Of::key` gives. Before the first whole tick it looks whether
    /// the file that the memory names lies there, and whether its folder is on the list.
    pub fn find(&self, key: &str) -> Finding {
        let left = self.left();
        if !left.looked {
            let remembered = left.remembered.get(key);
            return remembered
                .filter(|remembered| {
                    self.lists(&remembered.place.listed) && remembered.lies_there()
                })
                .map_or(Finding::NotLooked, |remembered| {
                    Finding::At(remembered.place.clone())
                });
        }
        let session = key.split_once('.').map_or(key, |(session, _)| session);
        let found = left.of.get(key).or_else(|| left.kept_back.get(session));
        found.unwrap_or(&left.rest).clone()
    }

    /// Whether the folder `listed` is on the list now. One that does not read lists none.
    fn lists(&self, listed: &Path) -> bool {
        folders::listed(&self.home, self.harness)
            .is_ok_and(|folders| folders.iter().any(|folder| folder == listed))
    }

    /// The harness's ids of the workers of the session `session`, the harness's id of it, that have
    /// a transcript, in their order: each of whom the importer knows a file by its name, one that is
    /// gone or refused as well, so that a reader learns which of the two it is. Before the first whole
    /// tick they are those whose files the memory in the home names.
    pub fn workers(&self, session: &str) -> Vec<ExternalId> {
        let left = self.left();
        let start = format!("{session}.");
        let found = left.of.range(start.clone()..).map(|(key, _)| key);
        let remembered = left.remembered.range(start.clone()..).map(|(key, _)| key);
        // One of the two holds nothing: the first until a tick was whole, and the second from then on.
        found
            .chain(remembered)
            .map_while(|key| key.strip_prefix(&start))
            .filter_map(|worker| ExternalId::from_reported(worker).ok())
            .collect()
    }

    /// A count that moves after each tick, once the places are those of that tick, and also within
    /// one where it marks a session that was not refused, and once more where the importer goes.
    pub fn ticked(&self) -> watch::Receiver<u64> {
        self.ticked.subscribe()
    }

    /// What the last tick left. The lock is held for the copy of one pointer.
    fn left(&self) -> Arc<Left> {
        Arc::clone(&lock(&self.left))
    }

    /// Puts `left` in the place of what the tick before left, and moves the count.
    fn swap(&self, left: Left) {
        let left = Arc::new(left);
        // What the tick before left is dropped once the lock is free.
        let before = std::mem::replace(&mut *lock(&self.left), left);
        self.moved();
        drop(before);
    }

    /// Moves the count.
    fn moved(&self) {
        self.ticked
            .send_modify(|ticks| *ticks = ticks.wrapping_add(1));
    }
}

impl fmt::Debug for Places {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Places").finish_non_exhaustive()
    }
}

/// The hold of an importer on its places: they are found from [`Hold::new`] until it drops.
pub(super) struct Hold(Arc<Places>);

impl Hold {
    /// The places of an importer of `harness` in `home` that starts with the memory `memory`, with
    /// no tick yet. They take the place of those of an importer before it that did not go yet.
    pub(super) fn new(home: &Path, harness: &'static str, memory: &Memory) -> Self {
        let left = Left {
            remembered: remembered(home, harness, memory),
            ..Left::default()
        };
        let places = Arc::new(Places {
            home: home.to_owned(),
            harness,
            left: Mutex::new(Arc::new(left)),
            ticked: watch::Sender::new(0),
        });
        let mut running = lock(&RUNNING);
        running.retain(|running| !(running.home == home && running.harness == harness));
        running.push(Running {
            home: home.to_owned(),
            harness,
            places: Arc::clone(&places),
        });
        Self(places)
    }

    /// A tick ended: it was whole where `whole` says so, `of` holds the finding of each transcript of
    /// which it found something, by its key, `kept_back` what it says of the sessions beside the list whose
    /// folder kept something back and of their workers, and `rest` what it says of any other. Until one is
    /// whole, what the memory of the home names stays.
    pub(super) fn leave(
        &self,
        whole: bool,
        rest: Finding,
        of: BTreeMap<String, Finding>,
        kept_back: BTreeMap<String, Finding>,
    ) {
        if !whole && !self.0.left().looked {
            self.0.moved();
            return;
        }
        self.0.swap(Left {
            looked: true,
            rest,
            of,
            kept_back,
            ..Left::default()
        });
    }

    /// The sessions of the keys `marked` are marked: each is refused from now on, or not looked at
    /// where no tick was whole yet, and every other transcript stays as the last tick left it.
    pub(super) fn refuse<'a>(&self, marked: impl Iterator<Item = &'a String>) {
        let left = self.0.left();
        if !left.looked {
            let mut remembered = left.remembered.clone();
            for key in marked {
                remembered.remove(key);
            }
            if remembered.len() < left.remembered.len() {
                self.0.swap(Left {
                    remembered,
                    ..Left::default()
                });
            }
            return;
        }
        let new: Vec<&String> = marked
            .filter(|key| left.of.get(*key) != Some(&Finding::Refused))
            .collect();
        if new.is_empty() {
            return;
        }
        let mut of = left.of.clone();
        of.extend(new.into_iter().map(|key| (key.clone(), Finding::Refused)));
        self.0.swap(Left {
            looked: true,
            rest: left.rest.clone(),
            of,
            kept_back: left.kept_back.clone(),
            ..Left::default()
        });
    }

    /// A tick ended before it was through the folders of the list, of which it refused one or could
    /// not read one where `unsure` says so: what the tick before found of each transcript stays, and
    /// any other may lie in what this one did not get to.
    pub(super) fn keep(&self, unsure: bool) {
        let left = self.0.left();
        let rest = if unsure || left.rest == Finding::NotSure {
            Finding::NotSure
        } else {
            Finding::NotLooked
        };
        if !left.looked || left.rest == rest {
            self.0.moved();
            return;
        }
        self.0.swap(Left {
            looked: true,
            rest,
            of: left.of.clone(),
            kept_back: left.kept_back.clone(),
            ..Left::default()
        });
    }
}

impl Drop for Hold {
    /// The importer goes: its places are found no more, and a reader that still holds them learns
    /// that nobody looks.
    fn drop(&mut self) {
        lock(&RUNNING).retain(|running| !Arc::ptr_eq(&running.places, &self.0));
        self.0.swap(Left::default());
    }
}

impl Remembered {
    /// Whether the file lies there now, under the folders of that time, each by its identity. It
    /// judges nothing, as the read does.
    fn lies_there(&self) -> bool {
        self.found().unwrap_or(false)
    }

    /// Goes down from the listed folder to the file, each entry opened relative to the one above it.
    fn found(&self) -> io::Result<bool> {
        let mut handle = Handle::listed(&self.place.listed)?;
        let mut names = self.place.under.iter();
        for (n, folder) in self.above.iter().enumerate() {
            if n > 0 {
                let Some(name) = names.next() else {
                    return Ok(false);
                };
                let Opened::Folder(next) = handle.open(name)? else {
                    return Ok(false);
                };
                handle = next;
            }
            if handle.identity()? != *folder {
                return Ok(false);
            }
        }
        let (Some(name), None) = (names.next(), names.next()) else {
            return Ok(false);
        };
        let Opened::File(file) = handle.open(name)? else {
            return Ok(false);
        };
        Ok(file.identity()? == self.place.identity)
    }
}

/// The place of each transcript that the memory `memory` in `home` binds to a file, by its key, where
/// the module doc says that a reader may have it before the first tick (Before the first whole
/// tick), but whether the file lies there, which is asked when a reader asks. No file of a transcript
/// is opened for it. A list of folders that does not read gives none.
fn remembered(home: &Path, harness: &str, memory: &Memory) -> BTreeMap<String, Remembered> {
    // The files of such a memory are doubted once the log is read.
    if memory.older {
        return BTreeMap::new();
    }
    let Ok(listed) = folders::listed(home, harness) else {
        return BTreeMap::new();
    };
    let listed: Vec<Arc<Path>> = listed.into_iter().map(Arc::from).collect();
    let marked = |of: &Identity| memory.marked.contains(of) || memory.doubted.contains(of);
    let named = |key: &String, path: &Path| {
        let of = walk::transcript_of(path.file_name()?, path.parent()?)?;
        (of.key() == *key).then_some(())
    };
    let bound = memory.bindings.iter().filter_map(|(key, binding)| {
        if binding.marked || marked(&binding.identity) || binding.above.iter().any(marked) {
            return None;
        }
        named(key, &binding.hint)?;
        let (listed, under) = listed
            .iter()
            .find_map(|listed| Some((listed, binding.hint.strip_prefix(listed).ok()?)))?;
        let place = Place {
            listed: Arc::clone(listed),
            under: Arc::from(under),
            identity: binding.identity,
            from: binding.from,
        };
        let above = binding.above.clone();
        Some((key.clone(), Remembered { place, above }))
    });
    bound.collect()
}

impl Place {
    /// The byte of the file from which its lines may be shown, 0 where all of them may: a line that
    /// starts before it may be another account's, and is never shown. It is the start of a line,
    /// but after the file was cut within one: where the byte before it ends no line, the first line
    /// that may be shown is the one after the next end of a line.
    pub fn from(&self) -> u64 {
        self.from
    }

    /// The listed folder under which the file lies, and its path from there. It is for code of the daemon that starts
    /// the harness where the conversation lies, and it is never said to anybody: no answer, no event and no log names
    /// it.
    pub fn lies(&self) -> (&Path, &Path) {
        (&self.listed, &self.under)
    }

    /// Opens the file (the module doc, The read), with the looks over the accounts that `looks`
    /// keeps.
    pub fn open<'a>(&self, looks: &'a Looks) -> Result<Reading<'a>, Unopened> {
        self.open_by(looks)
    }

    /// Looks at the file without a judgement and without a byte of it, which costs a small part of
    /// [`Place::open`]: a reader that looks often opens the file only once this changed, and after a
    /// while whatever it says. `None` where the file that is bound does not open there now, which
    /// says nothing of why: [`Place::open`] says it.
    pub fn glance(&self) -> Option<Glance> {
        let Ok(Opened::File(file)) = Handle::at(&self.listed.join(&self.under)) else {
            return None;
        };
        if file.identity().ok()? != self.identity {
            return None;
        }
        let of = file.file().metadata().ok()?;
        Some(Glance {
            length: of.len(),
            modified: of.modified().ok(),
        })
    }

    /// Opens the file by the judgement that `judge` gives.
    pub(super) fn open_by<'a>(&self, judge: &'a dyn Judge) -> Result<Reading<'a>, Unopened> {
        let file = match walk::down(&self.listed, &self.under, judge) {
            Down::File(file) => file,
            Down::Absent => return Err(Unopened::Gone),
            Down::Unopened(error) => return Err(unopened(&error)),
        };
        if file.identity().map_err(|error| unopened(&error))? != self.identity {
            return Err(Unopened::Another);
        }
        let path = self.listed.join(&self.under);
        judge
            .judge(&file, &path, What::Read)
            .map_err(|error| unopened(&error))?;
        Ok(Reading { file, judge, path })
    }
}

impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Place")
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

impl Reading<'_> {
    /// The length of the file now.
    pub fn length(&self) -> Result<u64, Unopened> {
        self.file.length().map_err(|error| unopened(&error))
    }

    /// At most `most` bytes of the file from the byte `at`, fewer where it ends before. The file is
    /// judged after the read, and what was read is dropped where that judgement fails.
    pub fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, Unopened> {
        let bytes = self
            .file
            .read_at(at, most)
            .map_err(|error| unopened(&error))?;
        self.judge
            .judge(&self.file, &self.path, What::After)
            .map_err(|error| unopened(&error))?;
        Ok(bytes)
    }
}

impl fmt::Debug for Reading<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reading").finish_non_exhaustive()
    }
}

impl fmt::Display for Unopened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => f.write_str("the file of the transcript is not there"),
            Self::Another => f.write_str("another file lies in the place of the transcript"),
            Self::Refused => f.write_str(
                "the transcript is refused: another account may write it or a folder over it, or \
                 its rights do not let the user read it",
            ),
            Self::Locked => f.write_str("another program holds the transcript now"),
            Self::Wanting => f.write_str("the system has no more open files or memory now"),
            Self::Failed(kind) => write!(f, "the transcript does not read: {kind}"),
        }
    }
}

impl std::error::Error for Unopened {}

/// Why a read gives nothing where the system or a judgement gave `error`: a judgement that refuses
/// is the error `PermissionDenied`, and one that does not read any other ([`Judge::judge`]), but
/// where the system had no more open files or memory for it.
fn unopened(error: &io::Error) -> Unopened {
    if wanting(error) {
        return Unopened::Wanting;
    }
    if held(error) {
        return Unopened::Locked;
    }
    match error.kind() {
        io::ErrorKind::NotFound => Unopened::Gone,
        io::ErrorKind::PermissionDenied => Unopened::Refused,
        kind => Unopened::Failed(kind),
    }
}

/// The lock of `mutex`, whatever became of a thread that held it: what it guards is swapped whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::fs;
    use std::io::Write as _;

    use hive_adapter::{Observed, Resume};
    use hive_core::clock::SimulatedClock;
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use serde_json::Value;

    use super::super::folders;
    use super::super::handle::open;
    use super::super::importer::{Importer, Keep, Part, Progressing};
    use super::super::memory;
    use super::*;

    /// The harness of the tests.
    const HARNESS: &str = "claude-code";

    /// The session of most tests.
    const KEY: &str = "10000000-0000-4000-8000-000000000001";

    /// Another session.
    const OTHER: &str = "20000000-0000-4000-8000-000000000002";

    /// A word that stands in every line and in no error.
    const WORD: &str = "a-planted-word";

    /// A keeper that takes every part while `stops` does not say that the store refuses it, and
    /// gives every progress back to a start. While it reads the log for a start it asks as a reader
    /// does for the two sessions of the tests, in the home `home`, and keeps what it was told.
    #[derive(Default)]
    struct Kept {
        bodies: Vec<Value>,
        stops: bool,
        home: PathBuf,
        told: Option<[Finding; 2]>,
        lost: bool,
    }

    impl Keep for Kept {
        fn stored(&mut self, _: &str) -> io::Result<Vec<Value>> {
            self.told =
                of(&self.home, HARNESS).map(|places| [KEY, OTHER].map(|key| places.find(key)));
            if self.lost {
                return Err(io::Error::other("the log does not read"));
            }
            Ok(self.bodies.clone())
        }

        fn take(&mut self, _: Part<'_>, progress: Progressing) -> io::Result<Observed> {
            if self.stops {
                return Err(io::Error::other("the store stopped"));
            }
            let observed = Observed::default();
            self.bodies.extend(progress(&observed));
            Ok(observed)
        }
    }

    fn no_resume(_: Option<&Resume>) -> Option<Resume> {
        None
    }

    /// The line `n` of the transcript of the session `session`.
    fn line(session: &str, n: u32) -> String {
        format!("{{\"sessionId\":\"{session}\",\"n\":{n},\"text\":\"{WORD}\"}}\n")
    }

    /// The lines `ns` of the transcript of the session `session`.
    fn lines(session: &str, ns: &[u32]) -> String {
        ns.iter().map(|n| line(session, *n)).collect()
    }

    /// Makes the file at `path` hold `text`, with the folders above it.
    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Appends `text` to the file at `path`, as the harness does.
    fn append(path: &Path, text: &str) {
        fs::OpenOptions::new()
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// Moves `from` to `to`, with the folders above it.
    fn rename(from: &Path, to: &Path) {
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::rename(from, to).unwrap();
    }

    /// Lets another account write the folder or the file at `path` itself, or the user alone: by
    /// its mode, and on Windows by its DACL.
    fn others_may_write(path: &Path, others: bool) {
        let folder = path.is_dir();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = match (folder, others) {
                (true, true) => 0o777,
                (true, false) => 0o700,
                (false, true) => 0o666,
                (false, false) => 0o600,
            };
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let down = if folder { "OICI" } else { "" };
            let theirs = if others { "(A;;FA;;;BU)" } else { "" };
            acl::set_dacl(
                path,
                &format!(
                    "D:P(A;{down};FA;;;{})(A;{down};FA;;;SY){theirs}",
                    acl::user_text()
                ),
            );
        }
        #[cfg(not(any(unix, windows)))]
        let _ = (folder, others);
    }

    /// A home whose list holds the folder `up/projects` of it, and an importer over it.
    struct World {
        home: Home,
        projects: PathBuf,
        kept: Kept,
        clock: SimulatedClock,
        importer: Option<Importer>,
    }

    impl World {
        /// A world whose folders hold nothing yet, with an importer that made no tick.
        fn new(name: &str) -> Self {
            let home = Home::new(name).unwrap();
            let projects = home.folder().join("up").join("projects");
            fs::create_dir_all(&projects).unwrap();
            assert!(folders::add(home.folder(), HARNESS, &projects).unwrap());
            let kept = Kept {
                home: home.folder().to_owned(),
                ..Kept::default()
            };
            let mut world = Self {
                home,
                projects,
                kept,
                clock: SimulatedClock::new(Timestamp::from_unix_millis(1_000_000_000).unwrap()),
                importer: None,
            };
            world.start();
            world
        }

        /// A world with the transcript of [`KEY`] in the folder `p-one`, of its line 1, after a tick
        /// that read it; and the path of that transcript.
        fn read_once(name: &str) -> (Self, PathBuf) {
            let mut world = Self::new(name);
            let session = world.path("p-one", KEY);
            write(&session, &line(KEY, 1));
            world.tick();
            (world, session)
        }

        /// The path of the transcript of `session` in the folder `project`.
        fn path(&self, project: &str, session: &str) -> PathBuf {
            self.projects.join(project).join(format!("{session}.jsonl"))
        }

        /// A path outside the listed folder.
        fn aside(&self, name: &str) -> PathBuf {
            self.home.folder().join("aside").join(name)
        }

        fn start(&mut self) {
            self.importer = Some(
                Importer::start(self.home.folder(), HARNESS, no_resume, &mut self.kept)
                    .unwrap()
                    .with_clock(Arc::new(self.clock.clone())),
            );
        }

        fn stop(&mut self) {
            if let Some(mut importer) = self.importer.take() {
                importer.stop(&mut self.kept);
            }
        }

        /// A stop of the importer and a start from the home and the log.
        fn restart(&mut self) {
            self.stop();
            self.start();
        }

        /// A tick, by the judgement of the system.
        fn tick(&mut self) -> Vec<String> {
            self.importer.as_mut().unwrap().tick(&mut self.kept).said
        }

        fn places(&self) -> Arc<Places> {
            of(self.home.folder(), HARNESS).expect("an importer runs in the home")
        }

        fn find(&self, key: &str) -> Finding {
            self.places().find(key)
        }

        /// The place of [`KEY`], which the last tick left at the path `path` from the byte `from`.
        fn place(&self, path: &Path, from: usize) -> Place {
            match self.find(KEY) {
                Finding::At(place) => {
                    assert_eq!(place.listed.join(&place.under), path);
                    assert_eq!(place.from(), from as u64, "from where it may be shown");
                    place
                }
                other => panic!(
                    "the last tick found the file at {}: {other:?}",
                    path.display()
                ),
            }
        }

        /// The place of [`KEY`] after a tick that found it at `path`, from the byte `from`.
        fn ticked(&mut self, path: &Path, from: usize) -> Place {
            self.tick();
            self.place(path, from)
        }
    }

    /// Every byte of the file at `place`, as a reader reads it.
    fn read(place: &Place) -> Result<String, Unopened> {
        let looks = Looks::default();
        let reading = place.open(&looks)?;
        let bytes = reading.read_at(0, usize::MAX)?;
        assert_eq!(reading.length()?, bytes.len() as u64);
        Ok(String::from_utf8(bytes).unwrap())
    }

    /// A transcript that no tick looked at is not looked at, and then it is the file that the tick
    /// bound, wherever a later tick finds it: under a renamed folder and in another folder of the
    /// volume. Between the move and the tick the old place is empty. A read gives the bytes from a
    /// place, at most as many as asked for, what was appended among them, and none past the end.
    #[test]
    fn a_transcript_is_the_file_that_the_last_tick_bound() {
        let mut world = World::new("import-find-bound");
        let session = world.path("p-one", KEY);
        write(&session, &line(KEY, 1));
        assert_eq!(world.find(KEY), Finding::NotLooked);
        assert_eq!(world.find(OTHER), Finding::NotLooked);
        let place = world.ticked(&session, 0);
        assert_eq!(world.find(OTHER), Finding::NoneListed);
        assert_eq!(read(&place), Ok(line(KEY, 1)));
        append(&session, &line(KEY, 2));
        assert_eq!(read(&place), Ok(lines(KEY, &[1, 2])));
        let looks = Looks::default();
        let reading = place.open(&looks).unwrap();
        let first = line(KEY, 1).len();
        assert_eq!(
            reading.read_at(first as u64, 5),
            Ok(line(KEY, 2).as_bytes()[..5].to_vec())
        );
        assert_eq!(reading.read_at(9 * first as u64, 5), Ok(Vec::new()));
        drop(reading);

        let renamed = world.path("p-two", KEY);
        fs::rename(session.parent().unwrap(), renamed.parent().unwrap()).unwrap();
        assert_eq!(read(&place), Err(Unopened::Gone));
        let place = world.ticked(&renamed, 0);
        assert_eq!(read(&place), Ok(lines(KEY, &[1, 2])));
        let moved = world.path("p-three", KEY);
        rename(&renamed, &moved);
        assert_eq!(read(&place), Err(Unopened::Gone));
        assert_eq!(read(&world.ticked(&moved, 0)), Ok(lines(KEY, &[1, 2])));
    }

    /// Another file in the place of the bound one is another until a tick binds it; a bound file
    /// that is removed is gone, at the read and then for the tick; and a copy that takes the session
    /// over is its file, from its start.
    #[test]
    fn a_file_that_is_replaced_removed_or_taken_over_by_a_copy() {
        let (mut world, session) = World::read_once("import-find-replaced");
        let place = world.place(&session, 0);
        // The file is kept aside, so that no other takes its identity.
        let aside = world.aside("one");
        rename(&session, &aside);
        write(&session, &lines(KEY, &[7, 8]));
        assert_eq!(read(&place), Err(Unopened::Another));
        let place = world.ticked(&session, 0);
        assert_eq!(read(&place), Ok(lines(KEY, &[7, 8])));

        let copy = world.path("p-two", KEY);
        write(&copy, &lines(KEY, &[7, 8]));
        // The bound file is read on while it is there, and the copy is passed over.
        world.ticked(&session, 0);
        rename(&session, &world.aside("two"));
        assert_eq!(read(&place), Err(Unopened::Gone));
        assert_eq!(read(&world.ticked(&copy, 0)), Ok(lines(KEY, &[7, 8])));

        rename(&copy, &world.aside("three"));
        world.tick();
        assert_eq!(world.find(KEY), Finding::Gone);
    }

    /// A bound file under the name of another session, and one with a later line that names another
    /// session, are not the transcript any more, as the importer reads neither.
    #[test]
    fn a_bound_file_that_is_another_sessions_is_not_shown() {
        let (mut world, session) = World::read_once("import-find-others");
        let other = world.path("p-one", OTHER);
        rename(&session, &other);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Gone);
        assert_eq!(world.find(OTHER), Finding::NoneListed);
        rename(&other, &session);
        world.ticked(&session, 0);
        append(&session, &line(OTHER, 1));
        world.tick();
        assert_eq!(world.find(KEY), Finding::Gone);
    }

    /// The importer takes no file for a session whose only files hold nothing, no line that names a
    /// session, or a line that names another. An only file that another account may write is refused,
    /// and so is one whose mode lets nobody open it; one that another program holds on Windows is not
    /// looked at yet.
    #[test]
    fn a_session_that_no_file_is_bound_to_says_why() {
        let mut world = World::new("import-find-unbound");
        let session = world.path("p-one", KEY);
        for text in ["", "{\"type\":\"snapshot\"}\n", &line(OTHER, 1)] {
            write(&session, text);
            world.tick();
            assert_eq!(world.find(KEY), Finding::NoneListed, "{text}");
        }
        // The new file is there before the old one goes: on Linux it could get the inode of the old
        // one and the time of its birth, and pass for the file whose line named another session.
        let old = session;
        let session = world.path("p-two", KEY);
        write(&session, &line(KEY, 1));
        fs::remove_file(old).unwrap();
        others_may_write(&session, true);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        others_may_write(&session, false);
        let end = line(KEY, 1).len();
        world.ticked(&session, end);

        let other = world.path("p-two", OTHER);
        write(&other, &line(OTHER, 1));
        let shut = Shut::new(&other);
        if shut.holds() {
            world.tick();
            let why = if cfg!(windows) {
                Finding::NotLooked
            } else {
                Finding::Refused
            };
            assert_eq!(world.find(OTHER), why);
        }
        drop(shut);
        world.tick();
        assert!(matches!(world.find(OTHER), Finding::At(_)));
    }

    /// The importer does not say that no file of a transcript is listed where it refused a folder
    /// under a listed one, or the listed folder itself, or did not find that: it is not sure, of a
    /// session whose file lies there as of one that has none, and of a worker. What it is bound to
    /// it says as ever. Once each folder reads again it is sure.
    #[test]
    fn a_transcript_with_no_file_is_not_sure_where_a_folder_was_not_read() {
        let (mut world, session) = World::read_once("import-find-unsure");
        let other = world.path("p-two", OTHER);
        write(&other, &line(OTHER, 1));
        let none = "30000000-0000-4000-8000-000000000003";
        let worker = format!("{KEY}.a0000000000000001");
        let unknown = |world: &World, finding: &Finding| {
            for key in [none, &worker] {
                assert_eq!(&world.find(key), finding, "{key}");
            }
        };
        others_may_write(other.parent().unwrap(), true);
        world.ticked(&session, 0);
        assert_eq!(world.find(OTHER), Finding::NotSure);
        unknown(&world, &Finding::NotSure);
        others_may_write(other.parent().unwrap(), false);
        world.ticked(&session, 0);
        assert!(matches!(world.find(OTHER), Finding::At(_)));
        unknown(&world, &Finding::NoneListed);

        others_may_write(&world.projects, true);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        unknown(&world, &Finding::NotSure);
        others_may_write(&world.projects, false);
        world.tick();
        unknown(&world, &Finding::NoneListed);

        let away = world.aside("projects");
        rename(&world.projects, &away);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Gone);
        unknown(&world, &Finding::NotSure);
        rename(&away, &world.projects);
        world.tick();
        assert!(matches!(world.find(KEY), Finding::At(_)));
        unknown(&world, &Finding::NoneListed);
    }

    /// Holds the file at `path` so that it does not open: on Windows by an open that shares
    /// nothing, and elsewhere by a mode that lets nobody read it. It is let go when it drops.
    struct Shut {
        #[cfg(windows)]
        file: fs::File,
        #[cfg(not(windows))]
        path: PathBuf,
    }

    impl Shut {
        fn new(path: &Path) -> Self {
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt as _;
                use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
                Self {
                    file: fs::OpenOptions::new()
                        .read(true)
                        .share_mode(0)
                        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                        .open(path)
                        .unwrap(),
                }
            }
            #[cfg(not(windows))]
            {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
                }
                Self {
                    path: path.to_owned(),
                }
            }
        }

        /// Whether the file does not open: a user whom no mode holds back opens it all the same.
        fn holds(&self) -> bool {
            #[cfg(windows)]
            {
                self.file.metadata().is_ok()
            }
            #[cfg(not(windows))]
            {
                fs::File::open(&self.path).is_err()
            }
        }
    }

    #[cfg(not(windows))]
    impl Drop for Shut {
        fn drop(&mut self) {
            others_may_write(&self.path, false);
        }
    }

    /// A worker's file is found by its key and read, and the workers of a session are those of
    /// whom the importer knows a file: none, one and three, in their order, one whose file went
    /// or is refused among them, and none of another session. A file of another form of name is no
    /// worker's, and a text that is no id of a session has no worker.
    #[test]
    fn the_workers_of_a_session_are_those_with_a_transcript() {
        let (mut world, session) = World::read_once("import-find-workers");
        let subagents = session.with_extension("").join("subagents");
        let path = |worker: &str| subagents.join(format!("agent-{worker}.jsonl"));
        let ids = |world: &World, session: &str| -> Vec<String> {
            world
                .places()
                .workers(session)
                .iter()
                .map(|worker| worker.as_str().to_owned())
                .collect()
        };
        assert_eq!(ids(&world, KEY), Vec::<String>::new());
        let (one, two, three) = (
            "a0000000000000001",
            "a0000000000000002",
            "a0000000000000003",
        );
        write(&path(two), &line(KEY, 1));
        // No id of a worker of the harness.
        write(&path("w-1"), &line(KEY, 1));
        // The worker of another session, whose id sorts after.
        let beside = world
            .projects
            .join("p-one")
            .join(OTHER)
            .join("subagents")
            .join(format!("agent-{one}.jsonl"));
        write(&beside, &line(OTHER, 1));
        world.tick();
        assert_eq!(ids(&world, KEY), [two]);
        assert_eq!(world.find(&format!("{KEY}.w-1")), Finding::NoneListed);
        match world.find(&format!("{KEY}.{two}")) {
            Finding::At(place) => assert_eq!(read(&place), Ok(line(KEY, 1))),
            other => panic!("the worker has a transcript: {other:?}"),
        }
        write(&path(three), &line(KEY, 1));
        write(&path(one), &line(KEY, 1));
        world.tick();
        assert_eq!(ids(&world, KEY), [one, two, three]);
        rename(&path(one), &world.aside("one"));
        others_may_write(&path(three), true);
        append(&path(three), &line(KEY, 2));
        world.tick();
        assert_eq!(ids(&world, KEY), [one, two, three]);
        assert_eq!(world.find(&format!("{KEY}.{one}")), Finding::Gone);
        assert_eq!(world.find(&format!("{KEY}.{three}")), Finding::Refused);
        assert_eq!(ids(&world, OTHER), [one]);
        for no_session in ["", &KEY[..8], &KEY.replace('-', ""), &format!("{KEY}.")] {
            assert_eq!(
                ids(&world, no_session),
                Vec::<String>::new(),
                "{no_session}"
            );
        }
        // Before the first tick after a start, those whom the memory names and no mark holds back.
        world.restart();
        assert_eq!(ids(&world, KEY), [one, two]);
        assert_eq!(world.find(&format!("{KEY}.{one}")), Finding::NotLooked);
        assert!(matches!(
            world.find(&format!("{KEY}.{two}")),
            Finding::At(_)
        ));
        world.tick();
        assert_eq!(ids(&world, KEY), [one, two, three]);
    }

    /// A place whose file, whose folder, whose listed folder or the folder above that another
    /// account may write is refused at its open, before a byte of it is read and with no tick
    /// between, and opens again once the right is taken back.
    #[test]
    fn a_right_of_another_account_on_the_way_down_refuses_the_read() {
        let (world, session) = World::read_once("import-find-rights");
        let place = world.place(&session, 0);
        for at in [
            session.as_path(),
            session.parent().unwrap(),
            &world.projects,
            world.projects.parent().unwrap(),
        ] {
            others_may_write(at, true);
            let looks = Looks::default();
            let opened = place.open(&looks).err();
            assert_eq!(opened, Some(Unopened::Refused), "{}", at.display());
            others_may_write(at, false);
            assert_eq!(read(&place), Ok(line(KEY, 1)), "{}", at.display());
        }
    }

    /// Each folder over the file of a worker, three under the listed one, is judged at its open: a
    /// right of another account on any one of them alone refuses it, and it opens again once the
    /// right is taken back.
    #[test]
    fn a_right_on_each_folder_over_the_file_of_a_worker_refuses_the_read() {
        let (mut world, session) = World::read_once("import-find-middle");
        let worker = "a0000000000000001";
        let subagents = session.with_extension("").join("subagents");
        write(
            &subagents.join(format!("agent-{worker}.jsonl")),
            &line(KEY, 1),
        );
        world.tick();
        let Finding::At(place) = world.find(&format!("{KEY}.{worker}")) else {
            panic!("the worker has a transcript");
        };
        for at in [
            session.parent().unwrap(),
            subagents.parent().unwrap(),
            &subagents,
        ] {
            others_may_write(at, true);
            assert_eq!(read(&place), Err(Unopened::Refused), "{}", at.display());
            others_may_write(at, false);
            assert_eq!(read(&place), Ok(line(KEY, 1)), "{}", at.display());
        }
    }

    /// The judgement of the system, of which the judgement `of` gives `error`: the one of a kind of
    /// handle, or the one of the way where it is `None`.
    struct Failing {
        looks: Looks,
        of: Option<What>,
        error: fn() -> io::Error,
    }

    impl Judge for Failing {
        fn way(&self, folder: &Path) -> io::Result<()> {
            if self.of.is_none() {
                return Err((self.error)());
            }
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if self.of == Some(what) {
                return Err((self.error)());
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// A judgement that fails gives no byte, at each place of the way and after the read: one that
    /// does not read is a failure of the system, and one for which the system had no more open files
    /// says so and refuses nothing. The same holds for each open of the way.
    #[test]
    fn a_judgement_or_an_open_that_fails_gives_nothing() {
        let (world, session) = World::read_once("import-find-failing");
        let place = world.place(&session, 0);
        let each = [
            None,
            Some(What::Listed),
            Some(What::Folder),
            Some(What::Read),
            Some(What::After),
        ];
        let unread = || io::Error::other("the rights do not read");
        let whys: [(fn() -> io::Error, Unopened); 2] = [
            (unread, Unopened::Failed(io::ErrorKind::Other)),
            (open::no_more, Unopened::Wanting),
        ];
        for (error, why) in whys {
            for of in each {
                let judge = Failing {
                    looks: Looks::default(),
                    of,
                    error,
                };
                let read = place
                    .open_by(&judge)
                    .and_then(|reading| reading.read_at(0, usize::MAX));
                assert_eq!(read, Err(why), "{of:?}");
            }
        }

        let looks = Looks::default();
        let mut opens = 0;
        while let Err(why) = open::but_one(opens, || place.open(&looks).map(|_| ())) {
            assert_eq!(why, Unopened::Wanting, "after {opens} opens");
            opens += 1;
        }
        // The listed folder, once more after the judgement of its way, the folder and the file.
        assert!(opens >= 4, "{opens}");
        assert_eq!(read(&place), Ok(line(KEY, 1)));
    }

    /// Another file that got the number of the bound one, as a file system gives that of a removed
    /// file again, is another file: it is told by the time of its birth.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_that_got_the_number_of_the_bound_one_is_another() {
        use super::super::handle::{given_again, in_rounds};

        in_rounds("import-find-again", |_| {
            let (world, session) = World::read_once("import-find-number");
            let place = world.place(&session, 0);
            if !given_again(&session, &session, line(KEY, 7).as_bytes()) {
                return false;
            }
            let Ok(Opened::File(file)) = Handle::at(&session) else {
                panic!("a file lies there");
            };
            assert_eq!(
                file.identity().unwrap().unborn(),
                place.identity.unborn(),
                "the number is given again"
            );
            assert_eq!(read(&place), Err(Unopened::Another));
            assert_eq!(place.glance(), None);
            true
        });
    }

    /// A look without a judgement tells each change of the file: that it grew, that it was written
    /// at another time, and that it is not there, not the bound one or not to be opened. It says
    /// nothing of a right of another account, which the next open refuses.
    #[test]
    fn a_glance_tells_that_the_file_changed() {
        let (world, session) = World::read_once("import-find-glance");
        let place = world.place(&session, 0);
        let (listed, under) = place.lies();
        assert_eq!(listed.join(under), session);
        let glance = place.glance().unwrap();
        assert_eq!(glance.length, line(KEY, 1).len() as u64);
        assert!(glance.modified.is_some());
        assert_eq!(place.glance(), Some(glance), "nothing changed");
        append(&session, &line(KEY, 2));
        let grown = place.glance().unwrap();
        assert_eq!(grown.length, lines(KEY, &[1, 2]).len() as u64);
        // As a file does that is written again at the same length.
        fs::OpenOptions::new()
            .write(true)
            .open(&session)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH)
            .unwrap();
        let written = place.glance().unwrap();
        assert_eq!(written.length, grown.length);
        assert_eq!(written.modified, Some(SystemTime::UNIX_EPOCH));

        others_may_write(&session, true);
        assert_eq!(place.glance(), Some(written));
        assert_eq!(read(&place), Err(Unopened::Refused));
        others_may_write(&session, false);

        let shut = Shut::new(&session);
        #[cfg(windows)]
        assert_eq!(place.glance(), None, "another program holds it");
        drop(shut);
        assert_eq!(place.glance(), Some(written));

        let aside = world.aside("file");
        rename(&session, &aside);
        assert_eq!(place.glance(), None, "it is not there");
        fs::copy(&aside, &session).unwrap();
        assert_eq!(place.glance(), None, "another file lies there");
        fs::remove_file(&session).unwrap();
        fs::create_dir(&session).unwrap();
        assert_eq!(place.glance(), None, "a folder lies there");
        fs::remove_dir(&session).unwrap();
        rename(&aside, &session);
        assert_eq!(place.glance(), Some(written));
    }

    /// The judgement of the system, where the right of another account on the folder `folder` ends as
    /// the walks of the tick end, or, where `wants` names a folder, the system has no more open files
    /// at the judgement of that. It asks at each judgement of a read what the readers find of
    /// [`KEY`].
    struct Ending<'a> {
        looks: Looks,
        places: Arc<Places>,
        folder: &'a Path,
        wants: Option<PathBuf>,
        found: RefCell<Vec<Finding>>,
    }

    impl Judge for Ending<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if self.wants.as_deref() == Some(path) {
                return Err(open::no_more());
            }
            if what == What::Read {
                self.found.borrow_mut().push(self.places.find(KEY));
            }
            self.looks.judge(handle, path, what)
        }

        fn walked(&self) {
            others_may_write(self.folder, false);
        }
    }

    /// A mark reaches the readers as it is written. A tick whose walk saw a right of another account
    /// refuses the session to them before it reads any transcript, though the right is gone by then,
    /// and so does one that ends early for want of open files, which says nothing of what it did not
    /// reach.
    #[test]
    fn a_mark_reaches_the_readers_before_the_tick_reads_and_where_it_ends_early() {
        for early in [false, true] {
            let (mut world, session) = World::read_once(&format!("import-find-at-once-{early}"));
            let place = world.place(&session, 0);
            let folder = session.parent().unwrap().to_owned();
            others_may_write(&folder, true);
            append(&session, &line(KEY, 2));
            let other = world.path("p-two", OTHER);
            write(&other, &line(OTHER, 1));
            let judge = Ending {
                looks: Looks::default(),
                places: world.places(),
                folder: &folder,
                wants: early.then(|| other.parent().unwrap().to_owned()),
                found: RefCell::default(),
            };
            let mut ticked = world.places().ticked();
            ticked.mark_unchanged();
            let importer = world.importer.as_mut().unwrap();
            let said = importer.tick_by(&mut world.kept, &judge).said;
            assert!(ticked.has_changed().unwrap());
            let found = judge.found.take();
            if early {
                assert!(said.iter().any(|line| line.contains("early")), "{said:?}");
                assert_eq!(found, []);
                assert_eq!(world.find(OTHER), Finding::NotSure);
                others_may_write(&folder, false);
            } else {
                assert!(!found.is_empty());
                assert!(found.iter().all(|found| *found == Finding::Refused));
            }
            assert_eq!(world.find(KEY), Finding::Refused);
            // The judgement of the read alone does not hold the line back.
            assert_eq!(read(&place), Ok(lines(KEY, &[1, 2])));
            world.ticked(&session, lines(KEY, &[1, 2]).len());
            assert!(matches!(world.find(OTHER), Finding::At(_)));
        }
    }

    /// A tick that ends early for want of open files, at whichever open the want comes, refuses
    /// nothing to the readers: what was bound stays, a file that the tick found and did not get to is
    /// not looked at, and the count moves as after any tick.
    #[test]
    fn a_tick_that_ends_early_for_want_of_open_files_refuses_nothing() {
        let (mut world, session) = World::read_once("import-find-want");
        append(&session, &line(KEY, 2));
        let other = world.path("p-two", OTHER);
        write(&other, &line(OTHER, 1));
        let mut ticked = world.places().ticked();
        let mut found = Vec::new();
        for opens in 0.. {
            ticked.mark_unchanged();
            let said = open::but_one(opens, || world.tick());
            assert!(ticked.has_changed().unwrap(), "after {opens} opens");
            world.place(&session, 0);
            if said.is_empty() {
                break;
            }
            assert!(said.iter().all(|line| line.contains("early")), "{said:?}");
            found.push(world.find(OTHER));
        }
        // Not looked at wherever the want came before its read, in a walk as well.
        let read = found.partition_point(|found| *found == Finding::NotLooked);
        assert!(read > 0, "{found:?}");
        assert!(
            found[read..]
                .iter()
                .all(|found| matches!(found, Finding::At(_))),
            "{found:?}"
        );
        assert!(matches!(world.find(OTHER), Finding::At(_)));
        let none = "30000000-0000-4000-8000-000000000003";
        assert_eq!(world.find(none), Finding::NoneListed);
        // A walk that ends early after a tick that refused a folder is not sure still.
        others_may_write(other.parent().unwrap(), true);
        world.tick();
        assert_eq!(world.find(none), Finding::NotSure);
        assert!(!open::but_one(0, || world.tick()).is_empty());
        assert_eq!(world.find(none), Finding::NotSure);
    }

    /// The judgement of the system, which does `then` once before it judges the file after a read:
    /// what another account gets between the read and that judgement.
    struct AfterTheRead<'a> {
        looks: Looks,
        then: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }

    impl Judge for AfterTheRead<'_> {
        fn way(&self, folder: &Path) -> io::Result<()> {
            self.looks.way(folder)
        }

        fn judge(&self, handle: &Handle, path: &Path, what: What) -> io::Result<()> {
            if what == What::After
                && let Some(then) = self.then.borrow_mut().take()
            {
                then();
            }
            self.looks.judge(handle, path, what)
        }
    }

    /// A right on the file that another account gets after the open drops what is read, whether it
    /// comes before the read or between the read and the judgement after it.
    #[test]
    fn a_right_that_comes_after_the_open_drops_what_was_read() {
        let (world, session) = World::read_once("import-find-after");
        let place = world.place(&session, 0);
        let looks = Looks::default();
        let reading = place.open(&looks).unwrap();
        others_may_write(&session, true);
        assert_eq!(reading.read_at(0, usize::MAX), Err(Unopened::Refused));
        others_may_write(&session, false);
        assert_eq!(
            reading.read_at(0, usize::MAX),
            Ok(line(KEY, 1).into_bytes())
        );
        drop(reading);

        let judge = AfterTheRead {
            looks: Looks::default(),
            then: RefCell::new(Some(Box::new(|| others_may_write(&session, true)))),
        };
        let reading = place.open_by(&judge).unwrap();
        assert_eq!(reading.read_at(0, usize::MAX), Err(Unopened::Refused));
        assert!(judge.then.borrow().is_none(), "the right came");
    }

    /// A file that another program holds so that it does not open now is locked, and reads once it
    /// is let go: by an open that shares nothing, of the file and of its folder, by an oplock, and
    /// by a lock on its bytes, which its open passes and its read does not. A tick that finds the
    /// file or a folder over it held marks nothing, so it is shown from its start then, with what was
    /// appended meanwhile. While the folder is held the file is not looked at, and any other
    /// transcript may lie there; a hold of longer than a minute refuses both.
    #[cfg(windows)]
    #[test]
    fn a_file_that_another_program_holds_is_locked_and_comes_back() {
        use hive_core::time::Duration;

        use super::super::importer::HELD_MOST;
        use crate::daemon::home::testing::oplock;

        let (mut world, session) = World::read_once("import-find-locked");
        let place = world.place(&session, 0);
        for at in [session.as_path(), session.parent().unwrap()] {
            let shut = Shut::new(at);
            assert_eq!(read(&place), Err(Unopened::Locked), "{}", at.display());
            drop(shut);
            assert_eq!(read(&place), Ok(line(KEY, 1)), "{}", at.display());
        }
        let held = oplock::hold(&session);
        assert_eq!(read(&place), Err(Unopened::Locked));
        drop(held);
        assert_eq!(read(&place), Ok(line(KEY, 1)));

        let locked = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&session)
            .unwrap();
        locked.lock().unwrap();
        let looks = Looks::default();
        let reading = place.open(&looks).unwrap();
        assert_eq!(reading.read_at(0, usize::MAX), Err(Unopened::Locked));
        locked.unlock().unwrap();
        assert_eq!(
            reading.read_at(0, usize::MAX),
            Ok(line(KEY, 1).into_bytes())
        );
        drop((reading, locked));

        append(&session, &line(KEY, 2));
        let shut = Shut::new(&session);
        let place = world.ticked(&session, 0);
        assert_eq!(read(&place), Err(Unopened::Locked));
        drop(shut);
        assert_eq!(read(&world.ticked(&session, 0)), Ok(lines(KEY, &[1, 2])));

        let folder = session.parent().unwrap();
        others_may_write(folder, false);
        append(&session, &line(KEY, 3));
        let shut = Shut::new(folder);
        world.tick();
        for key in [KEY, OTHER] {
            assert_eq!(world.find(key), Finding::NotLooked);
        }
        drop(shut);
        let whole = lines(KEY, &[1, 2, 3]);
        assert_eq!(read(&world.ticked(&session, 0)), Ok(whole.clone()));
        assert_eq!(world.find(OTHER), Finding::NoneListed);

        let shut = Shut::new(folder);
        world.tick();
        let most = u64::try_from(HELD_MOST.as_millis()).unwrap();
        world
            .clock
            .advance(Duration::from_millis(most + 1).unwrap());
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        assert_eq!(world.find(OTHER), Finding::NotSure);
        drop(shut);
        world.ticked(&session, whole.len());
    }

    /// A file whose mode does not let the user read it is refused, and reads once it does.
    #[cfg(unix)]
    #[test]
    fn a_file_whose_mode_does_not_let_the_user_read_it_is_refused() {
        let (world, session) = World::read_once("import-find-mode");
        let place = world.place(&session, 0);
        let shut = Shut::new(&session);
        if shut.holds() {
            assert_eq!(read(&place), Err(Unopened::Refused));
        }
        drop(shut);
        assert_eq!(read(&place), Ok(line(KEY, 1)));
    }

    /// A folder that a tick saw refused marks the session of the file under it: it is refused, also
    /// once the right is taken back, until a tick read on. Then the file is shown from the byte where
    /// the importer read on, which stays as the file grows and through a stop and a start.
    #[test]
    fn a_marked_transcript_is_shown_from_where_the_importer_read_on() {
        let (mut world, session) = World::read_once("import-find-marked");
        let folder = session.parent().unwrap().to_owned();
        others_may_write(&folder, true);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        append(&session, &line(KEY, 2));
        world.tick();
        others_may_write(&folder, false);
        assert_eq!(world.find(KEY), Finding::Refused);
        let from = lines(KEY, &[1, 2]).len();
        world.ticked(&session, from);
        append(&session, &line(KEY, 3));
        let place = world.ticked(&session, from);
        let text = read(&place).unwrap();
        assert_eq!(text.get(from..), Some(line(KEY, 3).as_str()));
        world.restart();
        world.place(&session, from);
        world.ticked(&session, from);
        append(&session, &line(KEY, 4));
        world.ticked(&session, from);
        world.restart();
        world.ticked(&session, from);
    }

    /// A marked file that does not end at the end of a line is not read on, so it stays refused
    /// until a tick finds it whole.
    #[test]
    fn a_marked_transcript_with_a_line_begun_stays_refused() {
        let (mut world, session) = World::read_once("import-find-begun");
        others_may_write(&session, true);
        let text = line(KEY, 2);
        append(&session, &text[..9]);
        world.tick();
        others_may_write(&session, false);
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        append(&session, &text[9..]);
        world.ticked(&session, lines(KEY, &[1, 2]).len());
    }

    /// The file of [`World::read_once`] with its lines 1 to 3, shown from the end of its line 2
    /// since a mark, and that byte.
    fn marked_once(name: &str) -> (World, PathBuf, usize) {
        let (mut world, session) = World::read_once(name);
        others_may_write(&session, true);
        append(&session, &line(KEY, 2));
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        others_may_write(&session, false);
        let from = lines(KEY, &[1, 2]).len();
        world.ticked(&session, from);
        append(&session, &line(KEY, 3));
        world.ticked(&session, from);
        (world, session, from)
    }

    /// A copy of the file that takes the session over holds the lines before the byte too, so the
    /// byte goes with the session, though no further than the end of a copy that is shorter. The
    /// file that the session left is marked, so where it takes its session back it is shown from its
    /// end. A file that begins with another line is no copy, and is shown from its start.
    #[test]
    fn the_byte_goes_with_the_session_to_a_copy_and_not_to_another_file() {
        let (mut world, session, from) = marked_once("import-find-copy");
        let copy = world.path("p-two", KEY);
        write(&copy, &lines(KEY, &[1, 2, 3, 4]));
        let left = world.aside("left");
        rename(&session, &left);
        world.ticked(&copy, from);

        rename(&copy, &world.aside("copy"));
        rename(&left, &session);
        append(&session, &lines(KEY, &[4, 5]));
        world.ticked(&session, lines(KEY, &[1, 2, 3, 4, 5]).len());

        rename(&session, &world.aside("again"));
        let short = world.path("p-three", KEY);
        write(&short, &line(KEY, 1));
        world.ticked(&short, line(KEY, 1).len());

        rename(&short, &world.aside("short"));
        let another = world.path("p-four", KEY);
        write(&another, &lines(KEY, &[6, 7, 8, 9]));
        world.ticked(&another, 0);
    }

    /// A file that is cut keeps the byte, though no further than its end when the tick found it so,
    /// here within a line, and what is written after that end does not move it; and so does one that
    /// is written again from its start with another first line. A file that no mark stood on is shown
    /// from its start whatever is cut.
    #[test]
    fn a_file_that_is_cut_or_written_again_keeps_the_byte_within_its_end() {
        let (mut world, session, from) = marked_once("import-find-cut");
        let cut = |path: &Path, to: usize| {
            fs::OpenOptions::new()
                .write(true)
                .open(path)
                .unwrap()
                .set_len(to as u64)
                .unwrap();
        };
        fs::write(&session, lines(KEY, &[6, 7, 8, 9])).unwrap();
        world.ticked(&session, from);
        let within = line(KEY, 6).len() + 9;
        cut(&session, within);
        world.ticked(&session, within);
        append(&session, &line(KEY, 7)[9..]);
        append(&session, &line(KEY, 8));
        world.ticked(&session, within);
        world.restart();
        world.ticked(&session, within);

        let other = world.path("p-one", OTHER);
        write(&other, &lines(OTHER, &[1, 2]));
        world.tick();
        cut(&other, line(OTHER, 1).len());
        world.tick();
        match world.find(OTHER) {
            Finding::At(place) => assert_eq!(place.from(), 0),
            other => panic!("the file is cut and there: {other:?}"),
        }
    }

    /// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which
    /// every node makes without a right of its own.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written again from
            // its parts, with the separator of the system alone.
            let plain = |path: &Path| -> PathBuf {
                let text = path.to_string_lossy().into_owned();
                PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
                    .components()
                    .collect()
            };
            let made = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(plain(link))
                .arg(plain(target))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    /// A link in the place of a folder of the path or of the file ends the way down, though the file
    /// that is bound lies behind it, and so does a file in the place of a folder and a folder in the
    /// place of the file. Where the listed folder is not there the file is gone, and on Windows a
    /// junction at the listed path is refused.
    #[test]
    fn a_link_on_the_way_down_is_not_followed() {
        let (world, session) = World::read_once("import-find-links");
        let place = world.place(&session, 0);
        let folder = session.parent().unwrap();
        let aside = world.aside("folder");
        rename(folder, &aside);
        link_folder(&aside, folder);
        assert!(fs::metadata(&session).is_ok(), "the link leads to the file");
        assert_eq!(read(&place), Err(Unopened::Gone));
        unlink(folder);
        fs::write(folder, "").unwrap();
        assert_eq!(read(&place), Err(Unopened::Gone));
        fs::remove_file(folder).unwrap();
        rename(&aside, folder);
        assert_eq!(read(&place), Ok(line(KEY, 1)));

        let file = world.aside("file");
        rename(&session, &file);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&file, &session).unwrap();
            assert_eq!(read(&place), Err(Unopened::Gone));
            fs::remove_file(&session).unwrap();
        }
        link_folder(&world.aside(""), &session);
        assert_eq!(read(&place), Err(Unopened::Gone));
        unlink(&session);
        fs::create_dir(&session).unwrap();
        assert_eq!(read(&place), Err(Unopened::Gone));
        fs::remove_dir(&session).unwrap();
        rename(&file, &session);
        assert_eq!(read(&place), Ok(line(KEY, 1)));

        let away = world.aside("projects");
        rename(&world.projects, &away);
        assert_eq!(read(&place), Err(Unopened::Gone), "nothing is listed there");
        #[cfg(windows)]
        {
            link_folder(&away, &world.projects);
            assert_eq!(read(&place), Err(Unopened::Refused));
            unlink(&world.projects);
        }
        rename(&away, &world.projects);
        assert_eq!(read(&place), Ok(line(KEY, 1)));
    }

    /// Removes the link to a folder at `link`, and nothing behind it.
    fn unlink(link: &Path) {
        #[cfg(windows)]
        fs::remove_dir(link).unwrap();
        #[cfg(not(windows))]
        fs::remove_file(link).unwrap();
    }

    /// The count moves with each tick, one that does not read the list of folders as well: that one
    /// leaves what was found as it was, and says of the rest that it is not looked at until the list
    /// reads. The places of an importer that went are found no more, and a reader that holds them
    /// learns that nobody looks; those of one that starts in the same home before the other went are
    /// found, and stay when that one goes.
    #[test]
    fn the_places_live_as_long_as_the_importer() {
        let (mut world, session) = World::read_once("import-find-places");
        let places = world.places();
        let mut ticked = places.ticked();
        assert!(!ticked.has_changed().unwrap());
        world.tick();
        assert!(ticked.has_changed().unwrap());
        ticked.mark_unchanged();
        let list = folders::list_file(world.home.folder(), HARNESS);
        let listed = fs::read(&list).unwrap();
        fs::write(&list, [0xff]).unwrap();
        let said = world.tick();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(ticked.has_changed().unwrap());
        ticked.mark_unchanged();
        world.place(&session, 0);
        assert_eq!(world.find(OTHER), Finding::NotLooked);
        world.tick();
        assert!(ticked.has_changed().unwrap(), "though nothing changed");
        fs::write(&list, listed).unwrap();
        world.tick();
        assert_eq!(world.find(OTHER), Finding::NoneListed);
        ticked.mark_unchanged();

        assert!(of(world.home.folder(), "another").is_none());
        assert!(of(&world.projects, HARNESS).is_none());
        let before = world.importer.take();
        world.start();
        let after = world.places();
        assert!(!Arc::ptr_eq(&places, &after));
        drop(before);
        assert!(Arc::ptr_eq(&after, &world.places()));
        assert_eq!(places.find(KEY), Finding::NotLooked);
        assert!(ticked.has_changed().unwrap(), "a reader that waits wakes");
        world.ticked(&session, 0);
        world.importer = None;
        assert!(of(world.home.folder(), HARNESS).is_none());
        assert_eq!(after.find(KEY), Finding::NotLooked);
    }

    /// A tick that cannot keep what it marked is not whole: after a start nothing is looked at
    /// until one is, and what it marked is given no more, though the memory of the home names it. A
    /// tick that the store stops is whole: a session that was bound before is found, and
    /// one whose file the tick did not get to is not looked at yet, while one with no file is none
    /// listed.
    #[test]
    fn a_tick_is_whole_where_it_kept_what_it_marked() {
        let (mut world, session) = World::read_once("import-find-whole");
        let other = world.path("p-two", OTHER);
        let none = "30000000-0000-4000-8000-000000000003";
        world.restart();
        write(&other, &line(OTHER, 1));
        world.kept.stops = true;
        world.ticked(&session, 0);
        assert_eq!(world.find(OTHER), Finding::NotLooked);
        assert_eq!(world.find(none), Finding::NoneListed);
        world.kept.stops = false;
        world.tick();
        assert!(matches!(world.find(OTHER), Finding::At(_)));

        // A worker, whose session has one once a tick is whole.
        let worker = "a0000000000000001";
        let its = session
            .with_extension("")
            .join("subagents")
            .join(format!("agent-{worker}.jsonl"));
        write(&its, &line(KEY, 1));
        world.tick();
        assert_eq!(world.places().workers(KEY).len(), 1);
        // A folder at the path of the memory, which no write puts a file in the place of.
        world.restart();
        let memory = memory::file(world.home.folder(), HARNESS);
        let kept = fs::read(&memory).unwrap();
        fs::remove_file(&memory).unwrap();
        fs::create_dir(&memory).unwrap();
        write(&memory.join("in"), "");
        others_may_write(&session, true);
        append(&session, &line(KEY, 2));
        world.place(&session, 0);
        let its = format!("{KEY}.{worker}");
        assert!(matches!(world.find(&its), Finding::At(_)));
        let mut ticked = world.places().ticked();
        let said = world.tick();
        assert!(!said.is_empty());
        assert!(ticked.has_changed().unwrap());
        ticked.mark_unchanged();
        assert_eq!(world.find(KEY), Finding::NotLooked);
        assert_eq!(world.find(none), Finding::NotLooked);
        // What no mark stands on is given still.
        assert!(matches!(world.find(&its), Finding::At(_)));
        assert!(matches!(world.find(OTHER), Finding::At(_)));
        world.tick();
        assert!(ticked.has_changed().unwrap(), "though nothing changed");
        assert_eq!(world.find(KEY), Finding::NotLooked);
        fs::remove_dir_all(&memory).unwrap();
        fs::write(&memory, kept).unwrap();
        world.tick();
        assert_eq!(world.find(KEY), Finding::Refused);
        assert_eq!(world.find(none), Finding::NoneListed);
    }

    /// After a start the readers have the file of a session and of its worker from the memory of the
    /// home before the log is read, with the byte from which each may be shown, and what the harness
    /// appended meanwhile. The start hands on nothing and writes nothing, a tick that ends early for
    /// want of open files leaves the places, and one that is whole finds the same ones.
    #[test]
    fn a_start_gives_the_files_of_its_memory_before_it_reads_the_log() {
        let (mut world, session) = World::read_once("import-find-start");
        let worker = "a0000000000000001";
        let its = session
            .with_extension("")
            .join("subagents")
            .join(format!("agent-{worker}.jsonl"));
        write(&its, &line(KEY, 1));
        world.tick();
        world.stop();
        append(&session, &line(KEY, 2));
        let new = world.path("p-two", OTHER);
        write(&new, &line(OTHER, 1));
        let memory = memory::file(world.home.folder(), HARNESS);
        let (kept, bodies) = (fs::read(&memory).unwrap(), world.kept.bodies.clone());
        assert!(world.kept.told.take().is_some());
        world.start();

        let told = world.kept.told.take().expect("the places stand by then");
        let Finding::At(place) = &told[0] else {
            panic!("the file is known while the log is read: {told:?}");
        };
        assert_eq!(read(place), Ok(lines(KEY, &[1, 2])));
        assert_eq!(told[1], Finding::NotLooked);
        assert_eq!(world.places().workers(KEY).len(), 1);
        let key = format!("{KEY}.{worker}");
        assert!(matches!(world.find(&key), Finding::At(place) if read(&place) == Ok(line(KEY, 1))));
        assert_eq!(world.kept.bodies, bodies);
        assert_eq!(fs::read(&memory).unwrap(), kept);

        let before = world.place(&session, 0);
        assert!(!open::but_one(0, || world.tick()).is_empty());
        assert_eq!(world.place(&session, 0), before);
        assert_eq!(world.find(OTHER), Finding::NotLooked);
        assert_eq!(world.ticked(&session, 0), before);
        assert!(matches!(world.find(OTHER), Finding::At(_)));

        // A start that does not read the log leaves no places.
        world.stop();
        world.kept.lost = true;
        let failed = Importer::start(world.home.folder(), HARNESS, no_resume, &mut world.kept);
        assert!(failed.is_err());
        assert!(matches!(&world.kept.told, Some([Finding::At(_), _])));
        assert!(of(world.home.folder(), HARNESS).is_none());
    }

    /// What became of a file while no importer ran is not known before a tick: a file that was
    /// moved, removed or replaced, that bears the name of another session, that lies at its path in
    /// another folder, or whose folder is off the list is not looked at, and the tick says what it
    /// finds of it.
    #[test]
    fn a_start_gives_no_file_that_does_not_lie_where_the_memory_names_it() {
        type Change = fn(&World, &Path);
        type Found = fn(&World, &Finding) -> bool;
        let changes: [(&str, Change, Found); 6] = [
            (
                "moved",
                |world, session| rename(session, &world.path("p-two", KEY)),
                |_, found| matches!(found, Finding::At(place) if read(place) == Ok(line(KEY, 1))),
            ),
            (
                "removed",
                |world, session| rename(session, &world.aside("one")),
                |_, found| *found == Finding::Gone,
            ),
            (
                "replaced",
                |world, session| {
                    rename(session, &world.aside("one"));
                    write(session, &lines(KEY, &[7, 8]));
                },
                |_, found| matches!(found, Finding::At(place) if read(place) == Ok(lines(KEY, &[7, 8]))),
            ),
            (
                "renamed",
                |world, session| rename(session, &world.path("p-one", OTHER)),
                |_, found| *found == Finding::Gone,
            ),
            (
                "in-another-folder",
                |world, session| {
                    let folder = session.parent().unwrap();
                    rename(folder, &world.aside("p-one"));
                    fs::create_dir(folder).unwrap();
                    let name = session.file_name().unwrap();
                    rename(&world.aside("p-one").join(name), session);
                },
                |_, found| matches!(found, Finding::At(place) if read(place) == Ok(line(KEY, 1))),
            ),
            (
                "off-the-list",
                |world, _| fs::write(folders::list_file(world.home.folder(), HARNESS), "").unwrap(),
                |_, found| *found == Finding::Gone,
            ),
        ];
        for (name, change, expected) in changes {
            let (mut world, session) = World::read_once(&format!("find-{name}"));
            world.stop();
            change(&world, &session);
            world.start();
            assert_eq!(world.find(KEY), Finding::NotLooked, "{name}");
            // The file of a session that bears another's name is bound under it still.
            if name == "renamed" {
                world.tick();
                world.restart();
                assert_eq!(world.find(KEY), Finding::NotLooked, "{name}");
                assert_eq!(world.find(OTHER), Finding::NotLooked, "{name}");
            }
            world.tick();
            let found = world.find(KEY);
            assert!(expected(&world, &found), "{name}: {found:?}");
        }
    }

    /// A folder that the person takes off the list while a start reads the log is read no more at
    /// once, and is read again where they put it back. A list that does not read lists none.
    #[test]
    fn a_folder_taken_off_the_list_before_the_first_tick_is_read_no_more() {
        let (mut world, session) = World::read_once("import-find-off-the-list");
        world.restart();
        let before = world.place(&session, 0);
        let home = world.home.folder().to_owned();
        assert!(folders::remove(&home, HARNESS, &world.projects).unwrap());
        assert_eq!(world.find(KEY), Finding::NotLooked);
        assert!(folders::add(&home, HARNESS, &world.projects).unwrap());
        assert_eq!(world.place(&session, 0), before);
        let list = folders::list_file(&home, HARNESS);
        fs::remove_file(&list).unwrap();
        fs::create_dir(&list).unwrap();
        assert_eq!(world.find(KEY), Finding::NotLooked);
        fs::remove_dir(&list).unwrap();
        world.tick();
        assert_eq!(world.find(KEY), Finding::Gone);
    }

    /// A file on which a mark stands, on it, on its session or on a folder over it, is given by no
    /// start, though the right is gone, until a tick read on from its end; nor is one of a memory of
    /// an older build, whose marks are doubted.
    #[test]
    fn a_start_gives_no_file_on_which_a_mark_stands() {
        for whose in ["file", "folder"] {
            let (mut world, session) = World::read_once(&format!("find-start-by-{whose}"));
            let open = if whose == "file" {
                session.clone()
            } else {
                session.parent().unwrap().to_owned()
            };
            others_may_write(&open, true);
            append(&session, &line(KEY, 2));
            world.tick();
            assert_eq!(world.find(KEY), Finding::Refused, "{whose}");
            world.stop();
            others_may_write(&open, false);
            world.start();
            assert_eq!(world.find(KEY), Finding::NotLooked, "{whose}");
            world.ticked(&session, lines(KEY, &[1, 2]).len());
        }

        let (mut world, session) = World::read_once("find-start-marks");
        world.stop();
        let folder = world.home.folder().to_owned();
        let kept = memory::Memory::read(&folder, HARNESS).unwrap();
        let binding = &kept.bindings[KEY];
        let (file, over) = (binding.identity, binding.above[0]);
        type Mark = fn(&mut memory::Memory, Identity, Identity);
        let marks: [(&str, Mark); 5] = [
            ("the session", |memory, _, _| {
                memory.bindings.get_mut(KEY).unwrap().marked = true;
            }),
            ("the file", |memory, file, _| {
                memory.marked.insert(file);
            }),
            ("a folder", |memory, _, over| {
                memory.marked.insert(over);
            }),
            ("a doubt", |memory, file, _| {
                memory.doubted.insert(file);
            }),
            ("an older build", |memory, _, _| memory.older = true),
        ];
        let given = |memory: &memory::Memory| {
            let hold = Hold::new(&folder, HARNESS, memory);
            let found = hold.0.find(KEY);
            matches!(found, Finding::At(place) if place.identity == file)
        };
        assert!(given(&kept));
        for (name, mark) in marks {
            let mut marked = kept.clone();
            mark(&mut marked, file, over);
            assert!(!given(&marked), "{name}");
        }
        world.start();
        world.place(&session, 0);
    }

    /// A right that another account got while no importer ran, on the file or on a folder over it, is
    /// refused at the read before any tick, and the first tick marks the session.
    #[test]
    fn a_right_got_while_no_importer_ran_is_refused_before_the_first_tick() {
        for whose in ["file", "folder"] {
            let (mut world, session) = World::read_once(&format!("find-start-got-{whose}"));
            let open = if whose == "file" {
                session.clone()
            } else {
                session.parent().unwrap().to_owned()
            };
            world.stop();
            others_may_write(&open, true);
            append(&session, &line(KEY, 2));
            world.start();
            let place = world.place(&session, 0);
            assert_eq!(read(&place), Err(Unopened::Refused), "{whose}");
            world.tick();
            assert_eq!(world.find(KEY), Finding::Refused, "{whose}");
            others_may_write(&open, false);
            world.ticked(&session, lines(KEY, &[1, 2]).len());
        }
    }

    /// A tick that is not whole after one that was, as it could not keep what it marked, leaves what
    /// was bound as it finds it, and says of a file that it did not get to that it is not looked at.
    #[test]
    fn a_tick_that_is_not_whole_leaves_what_a_whole_one_found() {
        let (mut world, session) = World::read_once("import-find-not-whole");
        let memory = memory::file(world.home.folder(), HARNESS);
        fs::remove_file(&memory).unwrap();
        fs::create_dir(&memory).unwrap();
        write(&memory.join("in"), "");
        let other = world.path("p-two", OTHER);
        write(&other, &line(OTHER, 1));
        others_may_write(other.parent().unwrap(), true);
        let third = "30000000-0000-4000-8000-000000000003";
        write(&world.path("p-three", third), &line(third, 1));
        world.ticked(&session, 0);
        assert_eq!(world.find(third), Finding::NotLooked);
        assert_eq!(world.find(OTHER), Finding::NotSure);
    }

    /// Nothing that a reader gets says a path, a name or a line of a transcript in its text for
    /// debugging or in its error, whatever it is.
    #[test]
    fn no_text_for_debugging_and_no_error_says_a_path_or_a_line() {
        let (world, session) = World::read_once("import-find-said");
        let place = world.place(&session, 0);
        let looks = Looks::default();
        let reading = place.open(&looks).unwrap();
        let mut said = vec![
            format!("{:?}", world.places()),
            format!("{place:?}"),
            format!("{:?}", world.find(KEY)),
            format!("{reading:?}"),
            format!("{:?}", place.open(&looks)),
        ];
        drop(reading);
        let mut failed = BTreeSet::new();
        let mut fails = |place: &Place| {
            let error = place.open(&looks).unwrap_err();
            failed.insert(format!("{error:?}"));
            said.push(format!("{error:?}"));
            said.push(error.to_string());
            said.push(format!("{:?}", io::Error::other(error)));
        };
        others_may_write(&session, true);
        fails(&place);
        others_may_write(&session, false);
        let aside = world.aside("file");
        rename(&session, &aside);
        fails(&place);
        write(&session, &line(KEY, 1));
        fails(&place);
        for error in [
            Unopened::Locked,
            Unopened::Wanting,
            Unopened::Failed(io::ErrorKind::Other),
        ] {
            said.push(format!("{error:?} {error}"));
        }
        assert_eq!(failed.len(), 3, "{failed:?}");
        let home = world.home.folder().file_name().unwrap().to_str().unwrap();
        for text in said {
            for told in [home, "projects", "p-one", KEY, WORD, "jsonl"] {
                assert!(!text.contains(told), "{told} in {text}");
            }
        }
    }

    /// The sessions [`KEY`] in the folder of the world, beside the list.
    fn beside(world: &World) -> std::collections::BTreeMap<PathBuf, BTreeSet<ExternalId>> {
        let session = ExternalId::from_reported(KEY).unwrap();
        [(world.projects.clone(), BTreeSet::from([session]))].into()
    }

    /// A world whose folder is not on the list, where the importer follows [`KEY`] alone.
    fn launched(name: &str) -> World {
        let mut world = World::new(name);
        assert!(folders::remove(world.home.folder(), HARNESS, &world.projects).unwrap());
        let alone = beside(&world);
        world.importer.as_mut().unwrap().follow_alone(alone);
        world
    }

    /// Of a folder that is not listed the importer follows the session that it was told of, and finds,
    /// reads and says nothing of the others that lie beside it, until the person lists the folder.
    #[test]
    fn a_session_that_hive_launched_is_followed_beside_the_list_and_no_other_is() {
        let mut world = launched("import-find-beside");
        assert_eq!(world.tick(), [""; 0], "a folder of no session yet");
        assert_eq!(world.find(KEY), Finding::NoneListed);
        let (session, other) = (world.path("p-one", KEY), world.path("p-one", OTHER));
        write(&session, &line(KEY, 1));
        write(&other, &line(OTHER, 1));
        write(&world.path("p-two", OTHER), &line(OTHER, 1));
        assert_eq!(world.tick(), [""; 0]);
        assert_eq!(read(&world.place(&session, 0)), Ok(line(KEY, 1)));
        append(&session, &line(KEY, 2));
        assert_eq!(world.tick(), [""; 0]);
        assert_eq!(read(&world.place(&session, 0)), Ok(lines(KEY, &[1, 2])));
        assert_eq!(world.find(OTHER), Finding::NoneListed);
        world.stop();
        let logged = serde_json::to_string(&world.kept.bodies).unwrap();
        assert!(logged.contains(KEY) && !logged.contains(OTHER), "{logged}");

        // It is found again after a start, once a tick looked.
        world.start();
        let alone = beside(&world);
        world.importer.as_mut().unwrap().follow_alone(alone);
        world.ticked(&session, 0);
        assert!(folders::add(world.home.folder(), HARNESS, &world.projects).unwrap());
        world.ticked(&session, 0);
        assert!(matches!(world.find(OTHER), Finding::At(_)));
    }

    /// What another account can write into is not read, and is said of the session that Hive launched
    /// alone, in words of its own. A folder there that holds nothing of it is not judged.
    #[test]
    fn a_folder_beside_the_list_that_another_account_can_write_into_keeps_its_session_back() {
        let mut world = launched("import-find-beside-refused");
        let session = world.path("p-one", KEY);
        let elsewhere = world.path("p-two", OTHER);
        write(&session, &line(KEY, 1));
        write(&elsewhere, &line(OTHER, 1));
        let elsewhere = elsewhere.parent().unwrap().to_owned();
        others_may_write(&elsewhere, true);
        assert_eq!(world.tick(), [""; 0]);
        world.place(&session, 0);
        others_may_write(&elsewhere, false);

        let projects = world.projects.clone();
        for shut in [projects.as_path(), session.parent().unwrap(), &session] {
            others_may_write(shut, true);
            append(&session, &line(KEY, 2));
            let said = world.tick();
            assert_eq!(world.find(KEY), Finding::Refused, "{}", shut.display());
            assert_eq!(world.find(OTHER), Finding::NoneListed);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].contains("of the conversations of sessions that Hive launched"),
                "{said:?}"
            );
            others_may_write(shut, false);
            // What stood in it by then is held back.
            let end = fs::metadata(&session).unwrap().len();
            world.ticked(&session, usize::try_from(end).unwrap());
        }
    }

    /// A session whose folder was refused from the start is said so, with its workers, and not as one that lies
    /// nowhere.
    #[test]
    fn a_session_whose_folder_beside_the_list_is_refused_from_the_start_is_refused() {
        let mut world = launched("import-find-beside-first");
        others_may_write(&world.projects, true);
        let said = world.tick();
        for (session, finding) in [(KEY, Finding::Refused), (OTHER, Finding::NoneListed)] {
            assert_eq!(world.find(session), finding);
            assert_eq!(world.find(&format!("{session}.a0000000000000001")), finding);
        }
        assert!(
            said[0].contains("of sessions that Hive launched is refused"),
            "{said:?}"
        );
        others_may_write(&world.projects, false);
    }

    /// The person may list the folder over a marked one: its walk hands the mark on to all that lies there, so the
    /// mark goes, though the walk beside the list still passes over the most of it.
    #[test]
    fn a_mark_beside_the_list_goes_once_the_folder_over_it_is_listed() {
        let mut world = launched("import-find-beside-over");
        write(&world.path("p-one", KEY), &line(KEY, 1));
        write(&world.path("p-two", OTHER), &line(OTHER, 1));
        others_may_write(&world.projects, true);
        world.tick();
        others_may_write(&world.projects, false);
        world.tick();
        let over = world.projects.parent().unwrap().to_owned();
        assert!(folders::add(world.home.folder(), HARNESS, &over).unwrap());
        world.tick();
        const NEW: &str = "30000000-0000-4000-8000-000000000003";
        write(&world.path("p-two", NEW), &line(NEW, 1));
        world.tick();
        for (session, from) in [(OTHER, line(OTHER, 1).len()), (NEW, 0)] {
            match world.find(session) {
                Finding::At(place) => assert_eq!(place.from(), from as u64, "{session}"),
                other => panic!("it is found: {other:?}"),
            }
        }
    }

    /// A folder that was refused while it was listed keeps its mark for the files that the walk beside the
    /// list does not see: what another account may have written there is held back once it is listed again.
    #[test]
    fn a_mark_of_a_folder_that_was_listed_outlasts_the_walk_beside_the_list() {
        let (mut world, session) = World::read_once("import-find-beside-mark");
        let other = world.path("p-one", OTHER);
        write(&other, &line(OTHER, 1));
        world.tick();
        let folder = session.parent().unwrap().to_owned();
        others_may_write(&folder, true);
        world.tick();
        others_may_write(&folder, false);
        let new = world.path("p-one", "30000000-0000-4000-8000-000000000003");
        write(&new, &line("30000000-0000-4000-8000-000000000003", 1));
        assert!(folders::remove(world.home.folder(), HARNESS, &world.projects).unwrap());
        let alone = beside(&world);
        world.importer.as_mut().unwrap().follow_alone(alone);
        world.tick();
        assert!(folders::add(world.home.folder(), HARNESS, &world.projects).unwrap());
        world.tick();
        match world.find("30000000-0000-4000-8000-000000000003") {
            Finding::At(place) => assert_eq!(place.from(), fs::metadata(&new).unwrap().len()),
            other => panic!("it is found: {other:?}"),
        }
    }
}
