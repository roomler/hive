//! The bodies whose files are on their names and not synced yet: what the puts of jobs that ask
//! only that what they wrote be written owe the disk ([`super::Durability::Written`]).
//!
//! The answer of such a job waits for no sync, so its put writes the file of a body, moves it onto
//! its name and adds it here ([`Owed::owes`]). The syncer syncs what is owed, each file and then the
//! names of the folders, before it syncs the journal, whose frames name the bodies, and a commit that
//! syncs the journal itself does so before it commits ([`Owed::sync`]). So the store is synced through
//! a commit only once the bodies of every commit up to it are on the disk (`syncer`).
//!
//! The journal may reach the disk before them all the same: the system writes what it holds when it
//! likes, and a checkpoint syncs the journal without them. So the row of a body that is owed has a mark
//! beside it, in the same transaction (`bodies`, the table `bodies_owed`), and the opening after an
//! unclean stop holds the bodies of the marks to their hash. A body leaves this list once it is synced,
//! and its mark goes with the next group that changes a row ([`Owed::synced`]).
//!
//! The file that a put wrote stays open until its sync, which then opens nothing: on Windows another
//! program may hold a new file open without sharing the writing of it, as a scanner of endpoint protection
//! does, and an opening behind it is refused. The files that stay open are bounded ([`MOST_OPEN`]), and each
//! is closed once it is synced, before a put replaces it, before it is removed, and where a sync of the store
//! failed. The file of any other body is opened again for its sync, and that is tried again as a move is
//! (`moving`) before it counts as a sync that failed.
//!
//! # A sync that fails
//!
//! After a sync of a body that failed, a later one that passes says nothing of the bytes that the system
//! dropped then: Linux says a write that is lost once for each file that is open, to whichever sync asks
//! first. So every sync of a file that is on its name and of a folder goes through this list, that of a put, of a
//! pass, of a commit and of the opening, and one that fails is noted here before another begins
//! ([`Owed::asked`]). A put that syncs its file before the move has the error and no file. From then on no body
//! leaves the list, a sync that ran beside the one that failed counts as failed too ([`Owed::passes`]), and
//! the next [`Owed::sync`] gives the first failure, whether a body waits or not: the store then takes it for
//! its own (`syncer`, # A sync that fails). One of the opening is the store's own from the start.
//!
//! A file that cannot be opened for its sync is no sync that failed, since the system was asked for none and
//! dropped nothing. The job of a put has the error, and a body that the opening could not open waits here from
//! the start (`bodies::hold`). [`Owed::sync`] alone takes it for a failure, after its tries: whoever asks it
//! waits to hear that the bodies are synced.
//!
//! What may be owed is bounded ([`MOST`], [`MOST_BYTES`]). A put past it syncs its file itself, as one
//! of a job that asks for a sync does.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::body::BodyRef;

use super::moving::{MOVE_TRIES, Pause, held_open};
use crate::blobs;

/// The most bodies that may wait for their sync.
pub(crate) const MOST: usize = 256;

/// The most bytes that the bodies which wait for their sync may hold.
pub(crate) const MOST_BYTES: u64 = 64 * 1024 * 1024;

/// The most bodies whose files stay open until their sync. macOS lets a process open 256 files where nobody
/// asked for more, and the daemon needs others.
pub(crate) const MOST_OPEN: usize = 64;

/// A body whose file is on its name, and what its sync takes.
#[derive(Clone, Debug)]
pub(crate) struct Body {
    /// Its reference.
    pub(crate) reference: BodyRef,
    /// Its file.
    pub(crate) file: PathBuf,
    /// The file as the put that wrote it opened it, where it stays open.
    pub(crate) open: Option<Arc<File>>,
    /// Whether nobody could read its file yet: its sync holds the file to its hash first.
    pub(crate) unread: bool,
    /// The bytes that it holds.
    pub(crate) bytes: u64,
    /// The folders whose names the put changed: the one of the file, and the one above each that the
    /// put made.
    pub(crate) folders: Vec<PathBuf>,
}

/// One sync of a file or a folder, as [`Owed::sync`] hands it to what runs around it.
pub(crate) type Sync<'a> = &'a dyn Fn() -> io::Result<()>;

/// What runs around a sync, as [`Owed::sync`] takes it.
pub(crate) type Around<'a> = &'a dyn Fn(Sync<'_>) -> io::Result<()>;

/// The bodies of one store whose sync is owed, shared by its writer and its syncer.
#[derive(Debug)]
pub(crate) struct Owed {
    state: Mutex<State>,
    /// What one sync of a body holds at a time ([`Owed::asked`]).
    one: Mutex<()>,
    /// What runs between two tries to open a file that another program holds.
    pause: Pause,
}

/// What [`Owed`] holds.
#[derive(Debug, Default)]
struct State {
    /// The number of the last body that was added, from 1.
    last: u64,
    /// The bodies that wait, each by its number, in the order in which they came.
    waiting: Vec<(u64, Body)>,
    /// The bodies that were synced and whose marks still stand.
    synced: Vec<BodyRef>,
    /// What the first sync of a body that failed said.
    failed: Option<String>,
    /// Whether no file stays open any more ([`Owed::closes`]).
    closes: bool,
}

impl State {
    /// An error with the first failure, where a sync of a body failed.
    fn passes(&self) -> io::Result<()> {
        let Some(why) = &self.failed else {
            return Ok(());
        };
        let why = format!("a sync of a body failed before this one: {why}");
        Err(io::Error::other(why))
    }
}

impl Owed {
    /// The list of a store that opened, with what runs between two tries to open a file.
    pub(crate) fn new(pause: Pause) -> Self {
        let (state, one) = Default::default();
        Self { state, one, pause }
    }

    /// The state. Nothing panics while it holds the lock, so a lock that a panic left is taken as it
    /// is.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a body of `bytes` may be owed beside those that are.
    pub(crate) fn has_room(&self, bytes: u64) -> bool {
        let state = self.lock();
        let held: u64 = state.waiting.iter().map(|(_, body)| body.bytes).sum();
        state.waiting.len() < MOST && held.saturating_add(bytes) <= MOST_BYTES
    }

    /// Adds a body whose file is on its name. One that waits already, and was put again, waits from now
    /// on: a sync that runs beside this may have met the file of the put before. The put again names every
    /// folder above its file ([`Owed::settled`]). Its file stays open where fewer than [`MOST_OPEN`] do.
    pub(crate) fn owes(&self, mut body: Body) {
        let mut state = self.lock();
        state.last += 1;
        let number = state.last;
        let of = |(_, one): &(u64, Body)| one.reference == body.reference;
        let before = state.waiting.iter().position(of);
        let before = before.map(|at| state.waiting.remove(at));
        let open = state.waiting.iter().filter(|(_, one)| one.open.is_some());
        let closed = if state.closes || open.count() >= MOST_OPEN {
            body.open.take()
        } else {
            None
        };
        state.waiting.push((number, body));
        // A file closes outside the lock: the system may take its time over it.
        drop(state);
        drop((before, closed));
    }

    /// The file of a body that waits, as it stayed open.
    pub(crate) fn open_of(&self, body: &BodyRef) -> Option<Arc<File>> {
        let state = self.lock();
        let mut waiting = state.waiting.iter();
        let (_, one) = waiting.find(|(_, one)| one.reference == *body)?;
        one.open.clone()
    }

    /// Closes the file of a body that waits, before another file takes its name or it is removed. Its sync
    /// then opens what is on the name.
    pub(crate) fn lets_go(&self, body: &BodyRef) {
        let mut state = self.lock();
        let mut waiting = state.waiting.iter_mut();
        let waits = waiting.find(|(_, one)| one.reference == *body);
        let open = waits.and_then(|(_, one)| one.open.take());
        drop(state);
        drop(open);
    }

    /// Closes the file of every body that waits, and keeps none open from now on. So it is where a sync of
    /// the store failed: what waits then waits for the next opening.
    pub(crate) fn closes(&self) {
        let mut state = self.lock();
        state.closes = true;
        let waiting = state.waiting.iter_mut();
        let open: Vec<_> = waiting.filter_map(|(_, one)| one.open.take()).collect();
        drop(state);
        drop(open);
    }

    /// How many files stay open.
    #[cfg(test)]
    pub(super) fn open(&self) -> usize {
        let state = self.lock();
        let open = state.waiting.iter().filter(|(_, one)| one.open.is_some());
        open.count()
    }

    /// Notes a sync of a body that failed. The first one stays.
    fn fails(&self, error: &io::Error) {
        let why = || error.to_string();
        self.lock().failed.get_or_insert_with(why);
        self.closes();
    }

    /// Whether a sync of a body failed.
    pub(crate) fn failed(&self) -> bool {
        self.lock().failed.is_some()
    }

    /// What the first sync of a body that failed said.
    pub(crate) fn failure(&self) -> Option<String> {
        self.lock().failed.clone()
    }

    /// An error with the first failure, where a sync of a body failed: what a sync that passed counts for
    /// (# A sync that fails).
    pub(crate) fn passes(&self) -> io::Result<()> {
        self.lock().passes()
    }

    /// Asks the system for one sync of the file or the folder `path`. One that fails is noted before the next
    /// one begins, so whoever asks the next one and finds no failure after it knows that none came before. It
    /// waits only while a sync of a body runs, and a put that owes its sync asks none.
    fn asked(&self, path: &Path, sync: Sync<'_>) -> io::Result<()> {
        let _one = self.one.lock().unwrap_or_else(PoisonError::into_inner);
        sync().map_err(|error| {
            let error = named(path, &error);
            #[cfg(test)]
            let _ = super::unsynced::of_a_body(super::unsynced::OfABody::Failed, path);
            self.fails(&error);
            error
        })
    }

    /// Syncs the file of a body and then the names of its folders, for a put and for the opening.
    pub(crate) fn sync_of(&self, body: &Body) -> io::Result<()> {
        self.file_synced(body, &|sync| sync())?;
        self.names_synced(&body.folders)
    }

    /// Syncs the names in folders.
    pub(crate) fn names_synced(&self, folders: &[PathBuf]) -> io::Result<()> {
        let mut folders = folders.iter();
        folders.try_for_each(|folder| self.folder_synced(folder, &|sync| sync()))
    }

    /// Syncs the file of a body, as it stayed open or opened again. `held` runs around the sync alone and not
    /// around the tries to open it. A file that is gone is synced. One that nobody read before, and that is
    /// not the body, is an error: the next opening finds the same.
    fn file_synced(&self, body: &Body, held: Around<'_>) -> io::Result<()> {
        let open = match &body.open {
            Some(open) => Arc::clone(open),
            None => match opened(&body.file, &self.pause) {
                Ok(open) => Arc::new(open),
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(named(&body.file, &error)),
            },
        };
        if body.unread {
            let another = || io::Error::other("it holds another body");
            blobs::holds(&body.file, &body.reference)
                .and_then(|holds| holds.unwrap_or(true).then_some(()).ok_or_else(another))
                .map_err(|error| named(&body.file, &error))?;
        }
        let sync = || {
            #[cfg(test)]
            super::unsynced::of_a_body(super::unsynced::OfABody::Syncs, &body.file)?;
            open.sync_all()
        };
        held(&|| self.asked(&body.file, &sync))
    }

    /// Puts the names in a folder on the disk: on Linux and macOS a sync of the folder, which a rename needs
    /// to last through a lost power supply. Windows gives the standard library no handle of a folder to
    /// sync, and its file system logs the rename. A test build asks the test layer of files first, which
    /// fails the sync where a test asks it to.
    fn folder_synced(&self, folder: &Path, held: Around<'_>) -> io::Result<()> {
        if !cfg!(unix) {
            return Ok(());
        }
        let open = File::open(folder).map_err(|error| named(folder, &error))?;
        let sync = || {
            #[cfg(test)]
            {
                super::unsynced::folder_synced()?;
                super::unsynced::of_a_body(super::unsynced::OfABody::Names, folder)?;
            }
            open.sync_all()
        };
        held(&|| self.asked(folder, &sync))
    }

    /// Whether every file and every folder of the bodies is on the disk: none waits, and no sync failed.
    /// While one is not, a folder that is there may owe its name, so a put names every folder above its
    /// file.
    pub(crate) fn settled(&self) -> bool {
        let state = self.lock();
        state.waiting.is_empty() && state.failed.is_none()
    }

    /// Whether a body was ever added, so that a mark may stand.
    pub(crate) fn held_any(&self) -> bool {
        self.lock().last > 0
    }

    /// Whether no body waits for its sync.
    pub(crate) fn nothing_waits(&self) -> bool {
        self.lock().waiting.is_empty()
    }

    /// Syncs every body that waits as this begins, each file and then each folder once, and takes them
    /// off the list. `held` runs around each sync. The first that fails ends it: its bodies stay on the
    /// list and their marks stand, so that the next opening holds them to their hash. So it is where a sync
    /// of a body failed before this one, or beside it, also where no body waits: a put that comes after a
    /// folder whose sync failed may stand in it. The error is that of the first failure. The writer and the
    /// syncer may each run it at once, one sync at a time, and a file is then synced twice.
    ///
    /// A file that is gone is synced: its put did not last, or the body was removed since.
    pub(crate) fn sync(&self, held: Around<'_>) -> io::Result<()> {
        let before = self.passes();
        let synced = self.synced_all(held);
        before.and(synced.inspect_err(|error| self.fails(error)))
    }

    /// The syncs of [`Owed::sync`].
    fn synced_all(&self, held: Around<'_>) -> io::Result<()> {
        let bodies = self.lock().waiting.clone();
        let mut folders: Vec<&Path> = Vec::new();
        for (_, body) in &bodies {
            self.file_synced(body, held)?;
            folders.extend(body.folders.iter().map(PathBuf::as_path));
        }
        folders.sort_unstable();
        folders.dedup();
        for folder in folders {
            self.folder_synced(folder, held)?;
        }
        let mut state = self.lock();
        state.passes()?;
        for (number, body) in &bodies {
            let held = state.waiting.len();
            state.waiting.retain(|(waits, _)| waits != number);
            if state.waiting.len() < held {
                state.synced.push(body.reference.clone());
            }
        }
        // The files close with `bodies`, outside the lock.
        drop(state);
        Ok(())
    }

    /// Takes the bodies that were synced since the last call and do not wait again: their marks may go.
    pub(crate) fn synced(&self) -> Vec<BodyRef> {
        let mut state = self.lock();
        let synced = core::mem::take(&mut state.synced);
        let waits = |body: &BodyRef| state.waiting.iter().any(|(_, one)| one.reference == *body);
        synced.into_iter().filter(|body| !waits(body)).collect()
    }
}

/// An error of the sync of a file or a folder of a body, which it names.
fn named(path: &Path, error: &io::Error) -> io::Error {
    let why = format!("the sync of {}, of a body: {error}", path.display());
    io::Error::new(error.kind(), why)
}

/// Opens a file that is on its name for its sync, to write, which `FlushFileBuffers` asks on Windows. The
/// standard library opens it there with the sharing of reading, writing and removal, so a removal beside it
/// goes on.
///
/// Where another program holds the file open and shares no writing, it is opened again, `pause` apart and
/// [`MOVE_TRIES`] times at the most.
fn opened(file: &Path, pause: &Pause) -> io::Result<File> {
    #[cfg(test)]
    super::unsynced::of_a_body(super::unsynced::OfABody::Opens, file)?;
    let mut tries = 1;
    loop {
        match File::options().read(true).write(true).open(file) {
            Err(error) if tries < MOVE_TRIES && held_open(&error) => {
                pause.runs(&error);
                tries += 1;
            }
            opened => return opened,
        }
    }
}

#[cfg(test)]
mod tests;
