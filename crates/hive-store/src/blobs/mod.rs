//! The blob store: the bodies of a store as files under `blobs/` in the home, each named by the
//! SHA-256 of its content, `blobs/sha256/<first two digits>/<the other 62>`.
//!
//! # The gate
//!
//! Nothing is written here before it has passed the sanitizer. `Files::put` is the one function
//! that writes a file, and it takes a [`Passed`], which only `Passed::through` makes, from the
//! answer of a sanitizer at the door `stored`. The sanitizer of phase 1 passes nothing, so phase 1
//! stores no body. A test of this module reads the source of this folder and holds every write of
//! a file to that function, and another reads the source of the workspace for an implementation
//! of `Sanitizer` outside the sanitizer's own folders and the contract.
//!
//! Only the store makes and resolves a reference. `Files` is no part of the face of the crate, so
//! no other crate writes a file without its row, or removes one without its mark.
//!
//! # A transcript is a pointer
//!
//! A transcript is not copied in phase 1. The importer keeps a pointer to it, the node, the path
//! and the size, in an event of a kind that its block adds (#13), and the log holds that event as
//! it holds any other.
//!
//! # A put
//!
//! The body is written under a name of its own beside its place, synced, and moved onto its name,
//! so a reader never sees half of it, and on Linux and macOS the folder is synced after the move,
//! so the name is on the disk as well. The move is the store's one move onto a name
//! (`crate::sqlite::moving`), tried again with the pause that the store was opened with where
//! another program holds the file. A body that is there already is the same body, so a second
//! put of it writes nothing and gives the same reference, and a move that is refused while the
//! name holds a file is a put of the body that is there: what the put wrote beside it goes.
//!
//! In a job that asks only that what it wrote be written, neither the file nor the folder is synced
//! before the put returns. The put owes the sync (`crate::sqlite::owed`), which comes before the sync
//! of the journal that names the body. A loss of power before it may leave the name without the file, or
//! with a part of it. So a put does not trust the name alone where the row of the body does not say
//! that it was synced: it holds the file to its hash, and one that does not hold is replaced.
//!
//! The store records the reference in its
//! table `bodies` after the file is in place (`sqlite/bodies.rs`), so a reference that the store
//! gave always has its file, until the body is removed after its time, which the table records.
//! A file that a put which died left beside its place, and a file whose reference has no row, are
//! removed by the opening after that unclean stop (`Files::sweep`). A file that the system does
//! not let go when it is removed waits on a list of the blob store, which the store tries again
//! (`sqlite/bodies.rs`). So does the body of a put whose sync of a folder failed after the move:
//! its file is on its name and the put writes no row, and the end of its group removes the file
//! where no row holds the body. The files of a group whose commit failed are left to the sweep of
//! the next opening, which alone knows whether the commit is on the disk
//! (`Files::leave_to_the_sweep`).
//!
//! # The home
//!
//! macOS and Linux let a home be deleted under its store, or moved away and replaced. Windows lets neither be
//! done to a folder that holds an open store, but on each system a link above the home can be led elsewhere, on
//! Windows a junction. The database and its journal are open and stay those of the store, and the bodies are
//! files that the store finds by their path. So the store asks which folder its home is before it opens the
//! database (`folder_at`), and looks whether the folder at the path is still that one (`Files::stands`). Where
//! it is not, nothing is written, made or removed there:
//!
//! - **A put** looks before it writes, and once more right before its move. Its job has an error. What it wrote
//!   beside the place went with the home, so the sweep is owed.
//! - **A removal** is done all the same, since its mark in the database says so. Its file waits, as one that the
//!   system does not let go, and goes once the home is at its path again, or by the sweep of the next opening.
//! - **The opening** after an unclean stop looks before it says of a body that its file is lost, since that takes
//!   the row of the body, and before each file that it sweeps. Each mark stays then, and the sweep is owed.

#[cfg(any(test, feature = "suite"))]
pub mod clean;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::body::BodyRef;
use sha2::{Digest as _, Sha256};

use crate::contract::{BlobError, Passed, StoreError};
use crate::sqlite::moving::{self, Moved, Onto, Pause};
use crate::sqlite::owed::{self, Owed};

/// The folder of the blob store in the home.
pub const FOLDER: &str = "blobs";

/// The scheme of the references that this store makes.
const SCHEME: &str = "sha256";

/// The ending of the name under which a body is written before it is moved onto its own.
const PART: &str = ".part";

/// The files of the bodies of one store.
#[derive(Clone, Debug)]
pub(crate) struct Files {
    root: PathBuf,
    /// The folder of the home as the store opened it, and `None` where it is not looked at ([`folder_at`]).
    home: Option<Folder>,
    /// The bodies that wait for the end of the transaction that put or removed them, and those
    /// whose file the system did not let go when they were removed (`sqlite/bodies.rs`). A body
    /// is added at the end, so those of a group come after those that waited when it began.
    pending: Vec<BodyRef>,
    /// The parts of puts that failed, which the system did not let go when they were removed.
    parts: Vec<PathBuf>,
    /// The bodies that a group whose commit failed put or removed, whose files stay for the life
    /// of the store ([`Files::leave_to_the_sweep`]).
    left: BTreeSet<BodyRef>,
    /// Whether the sweep after an unclean stop is owed, since it could not see everything
    /// ([`Files::owe_sweep`]), or since a commit failed.
    owed: bool,
    /// What a put does between two tries of its move ([`moving::moved`]).
    pause: Pause,
    /// Whether a put syncs its file and the names of its folders. Only a store that a test opens
    /// to hold what the store keeps, and not the disk, syncs none.
    synced: bool,
    /// Whether the puts of the group that is open may owe their sync ([`Files::later`]).
    later: bool,
    /// The bodies whose sync is owed, shared with the syncer of the store.
    unsynced: Arc<Owed>,
    /// The files of bodies that the puts wrote and synced, which a test build counts so that a
    /// test holds the sync of a body.
    #[cfg(test)]
    bodies_synced: u64,
}

/// Which folder a path names, as the system says: its device and its number on macOS and Linux, and its path
/// with every link followed on Windows, where the folder of an open store keeps that path.
#[cfg(unix)]
pub(crate) type Folder = (u64, u64);
#[cfg(not(unix))]
pub(crate) type Folder = PathBuf;

/// The folder that a path names now. `None` where there is none, or the system does not say.
pub(crate) fn folder_at(path: &Path) -> Option<Folder> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let found = std::fs::metadata(path).ok()?;
        Some((found.dev(), found.ino()))
    }
    #[cfg(not(unix))]
    std::fs::canonicalize(path).ok()
}

/// The bodies whose files are under a folder of bodies, each with its size, for a store that lost their rows
/// (`crate::sqlite::anew`). A name that makes no reference is none, and neither is a link or what a put left beside a place.
pub(crate) fn bodies_under(root: &Path) -> std::io::Result<Vec<(BodyRef, u64)>> {
    let firsts = match std::fs::read_dir(root.join(SCHEME)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        firsts => firsts?,
    };
    let mut bodies = Vec::new();
    for first in firsts {
        let first = first?;
        if !first.file_type()?.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(first.path())? {
            let file = file?;
            let [first, rest] = [first.file_name(), file.file_name()];
            let digits = format!("{}{}", first.to_string_lossy(), rest.to_string_lossy());
            if let Ok(body) = BodyRef::try_from(format!("{SCHEME}:{digits}"))
                && file.file_type()?.is_file()
            {
                bodies.push((body, file.metadata()?.len()));
            }
        }
    }
    Ok(bodies)
}

/// Whether the store holds the body of a reference, with its sync ([`Files::put`]).
pub(crate) type Kept<'a> = &'a dyn Fn(&BodyRef) -> Result<bool, BlobError>;

/// What a put gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Put {
    /// The reference of the body.
    pub(crate) reference: BodyRef,
    /// Whether the sync of its file is owed.
    pub(crate) owed: bool,
}

/// What the opening found of a body whose sync was owed at a stop ([`Files::held`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Held {
    /// Its file holds it and is synced.
    Synced,
    /// Its file is gone or is not the body.
    Lost,
    /// Another program holds its file, or it does not read: its sync is owed still.
    Waits,
}

impl Put {
    fn of(reference: BodyRef, owed: bool) -> Self {
        Self { reference, owed }
    }
}

impl Files {
    /// The bodies under a folder, `<home>/blobs`, whose puts pause between two tries of a move
    /// with `pause`, and sync what they write where `synced` says so. `home` is what [`folder_at`] gave of
    /// the home before its database was opened.
    pub(crate) fn new(root: PathBuf, home: Option<Folder>, pause: Pause, synced: bool) -> Self {
        Self {
            home,
            root,
            pending: Vec::new(),
            parts: Vec::new(),
            left: BTreeSet::new(),
            owed: false,
            unsynced: Arc::new(Owed::new(pause.clone())),
            pause,
            synced,
            later: false,
            #[cfg(test)]
            bodies_synced: 0,
        }
    }

    /// How many files of bodies the puts synced. Only a test build counts them.
    #[cfg(test)]
    pub(crate) fn bodies_synced(&self) -> u64 {
        self.bodies_synced
    }

    /// The folder.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// An error where the home at the path is not the one that the store opened (the module doc, The home).
    fn stands(&self) -> std::io::Result<()> {
        let home = self.root.parent().unwrap_or(&self.root);
        if self.home.is_none() || self.home == folder_at(home) {
            return Ok(());
        }
        Err(std::io::Error::other(format!(
            "the home {} is not there any more, or another is at its path",
            home.display()
        )))
    }

    /// The bodies whose sync is owed, for the syncer of the store.
    pub(crate) fn unsynced(&self) -> &Arc<Owed> {
        &self.unsynced
    }

    /// Whether the puts from now on may owe the sync of what they write: those of a group whose commit
    /// syncs nothing.
    pub(crate) fn later(&mut self, later: bool) {
        self.later = later;
    }

    /// Writes a body that passed, and gives its reference, and whether its sync is owed. This is the
    /// one write of a body. A part that it wrote and cannot remove waits on the list of parts
    /// ([`Files::remove_parts`]). Where a sync fails after the move, the file is on its name and its caller
    /// writes no row: the reference waits on the list of the bodies before the error is given, as the body
    /// of a put does, so that the end of the group removes the file where no row holds the body.
    ///
    /// The file that it writes and whose sync is owed stays open until then ([`crate::sqlite::owed`]).
    ///
    /// `is_kept` says whether the store holds the body with its sync. The file of such a body is
    /// trusted by its name. Any other one that is there is held to its hash, and synced as if this put
    /// had written it. One that does not hold is replaced, and so is every one after a sync of a body
    /// failed, since the system may hold the bytes of a file and not write them any more.
    pub(crate) fn put(&mut self, body: &Passed, is_kept: Kept<'_>) -> Result<Put, BlobError> {
        let bytes = body.body();
        let digest = hex(&Sha256::digest(bytes));
        let reference = BodyRef::try_from(format!("{SCHEME}:{digest}"))
            .map_err(|_| BlobError::Store(StoreError::new("a SHA-256 makes no reference")))?;
        let path = self.path_of(&digest);
        let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let later = self.later && self.synced && self.unsynced.has_room(size);
        let body = |open, folders| owed::Body {
            reference: reference.clone(),
            file: path.clone(),
            open,
            unread: false,
            bytes: size,
            folders,
        };
        self.stands().map_err(stored)?;
        // A sync that failed before this put is the store's to say. One that fails beside it is this put's as
        // well ([`Files::done`]).
        let failed = self.unsynced.failed();
        let mut onto = Onto::Same;
        if path.exists() {
            if is_kept(&reference)? {
                return Ok(Put::of(reference, false));
            }
            if !failed && holds(&path, &reference).is_ok_and(|held| held == Some(true)) {
                let open = self.unsynced.open_of(&reference);
                return self.kept(body(open, self.names(&path, true)), later, failed);
            }
            onto = Onto::Replaced;
        }
        // The file of an earlier put of the body is none of this one, and Windows may refuse to replace one
        // that is open.
        self.unsynced.lets_go(&reference);
        // While a put owes its sync, a folder that it made is there and its name may not be on the disk.
        let names = self.names(&path, !self.unsynced.settled());
        let folder = path.parent().unwrap_or(&self.root);
        std::fs::create_dir_all(folder).map_err(stored)?;
        static TEMPORARY: AtomicU64 = AtomicU64::new(0);
        let beside = folder.join(format!(
            "{digest}.{}-{}{PART}",
            std::process::id(),
            TEMPORARY.fetch_add(1, Ordering::Relaxed)
        ));
        // The file, where its sync is owed.
        let mut open = None;
        let written = std::fs::File::create_new(&beside).and_then(|mut file| {
            file.write_all(bytes)?;
            if later {
                open = Some(Arc::new(file));
            } else if self.synced {
                file.sync_all()?;
            }
            Ok(())
        });
        #[cfg(test)]
        if written.is_ok() {
            crate::sqlite::points::reached(crate::sqlite::points::Point::BodyWritten);
            crate::sqlite::unsynced::of_a_body(crate::sqlite::unsynced::OfABody::Written, &beside)
                .map_err(stored)?;
            self.bodies_synced += u64::from(self.synced && !later);
        }
        let wrote = written.is_ok();
        let moved = written
            .and_then(|()| self.stands())
            .and_then(|()| moving::moved(&beside, &path, onto, &self.pause));
        match moved {
            Ok(Moved::Moved) => {}
            Ok(Moved::There) => {
                // The name holds the same body: what this put wrote beside it goes.
                drop(open);
                if std::fs::remove_file(&beside).is_err() {
                    self.parts.push(beside);
                }
                if holds(&path, &reference).map_err(stored)? != Some(true) {
                    let why = format!("{} holds another body", path.display());
                    return Err(BlobError::Store(StoreError::new(why)));
                }
                return self.kept(body(None, self.names(&path, true)), later, failed);
            }
            Err(error) => {
                // What this put left beside the place goes with it, or waits; the next opening
                // after an unclean stop removes what a put that died left.
                drop(open);
                if beside.exists() && std::fs::remove_file(&beside).is_err() {
                    self.parts.push(beside);
                }
                // Where the home went, what this put left went with it.
                self.owed |= wrote && self.stands().is_err();
                return Err(stored(error));
            }
        }
        #[cfg(test)]
        {
            crate::sqlite::points::reached(crate::sqlite::points::Point::BodyMoved);
            let synced = self.synced && !later;
            crate::sqlite::unsynced::of_a_body(
                crate::sqlite::unsynced::OfABody::Moved { synced },
                &path,
            )
            .map_err(stored)?;
        }
        if later {
            return self.kept(body(open, names), later, failed);
        }
        // The file was synced under the name beside it, and its name comes on the disk with this.
        let named = match self.synced {
            true => self.unsynced.names_synced(&names),
            false => Ok(()),
        };
        self.done(reference, named, failed)
    }

    /// The folders whose names the put of a file syncs: its own, and the one above each folder on the way
    /// to it that the put makes, or above `every` one.
    fn names(&self, file: &Path, every: bool) -> Vec<PathBuf> {
        let home = self.root.parent().unwrap_or(&self.root);
        let on_the_way = file.ancestors().skip(1).take_while(|above| *above != home);
        let made = on_the_way.filter(|folder| every || !folder.exists());
        let above = made.filter_map(Path::parent);
        let own = file.parent().into_iter();
        own.chain(above).map(Path::to_owned).collect()
    }

    /// Owes the sync of a body whose file is on its name, or syncs it, and gives its reference and
    /// whether the sync is owed. `failed` as [`Files::done`] takes it.
    fn kept(&mut self, body: owed::Body, later: bool, failed: bool) -> Result<Put, BlobError> {
        if later {
            let reference = body.reference.clone();
            self.unsynced.owes(body);
            return Ok(Put::of(reference, true));
        }
        let done = match self.synced {
            true => self.unsynced.sync_of(&body),
            false => Ok(()),
        };
        self.done(body.reference, done, failed)
    }

    /// The end of a put that synced its body itself. Where the sync failed, the file is on its name and
    /// the put writes no row: the body waits, as the body of a put that did not last does. The job has the
    /// error, and the store takes the failure for its own at the next commit that syncs, or the next pass of
    /// its syncer. So it is where another sync of a body failed since the put began, unless one had `failed`
    /// before it: the system may have said the loss of this body to that one alone.
    fn done(
        &mut self,
        body: BodyRef,
        synced: std::io::Result<()>,
        failed: bool,
    ) -> Result<Put, BlobError> {
        let synced = synced.and_then(|()| match failed {
            true => Ok(()),
            false => self.unsynced.passes(),
        });
        match synced {
            Ok(()) => Ok(Put::of(body, false)),
            Err(error) => {
                self.pending.push(body);
                Err(stored(error))
            }
        }
    }

    /// Holds a body whose sync was owed at a stop to its hash, and syncs it where it holds. One whose file does
    /// not read, or cannot be opened for its sync, owes its sync from now on, as that of a put does. An error
    /// where a sync fails, or one failed before: no further body is synced then, since one that passes says
    /// nothing. An error as well where the home went, since what was read may be another's then.
    pub(crate) fn held(&self, body: &BodyRef) -> Result<Held, BlobError> {
        let held = self.held_at_the_path(body)?;
        self.stands().map_err(stored)?;
        Ok(held)
    }

    /// [`Files::held`] of whatever home is at the path.
    fn held_at_the_path(&self, body: &BodyRef) -> Result<Held, BlobError> {
        let Some(digest) = digest_of(body) else {
            return Ok(Held::Lost);
        };
        let file = self.path_of(digest);
        let read = holds(&file, body);
        if matches!(read, Ok(None | Some(false))) {
            return Ok(Held::Lost);
        }
        if !self.synced {
            return read.map(|_| Held::Synced).map_err(stored);
        }
        self.unsynced.passes().map_err(stored)?;
        let body = owed::Body {
            reference: body.clone(),
            folders: self.names(&file, true),
            bytes: file.metadata().map_or(0, |file| file.len()),
            unread: read.is_err(),
            file,
            open: None,
        };
        if !body.unread {
            match self.unsynced.sync_of(&body) {
                Ok(()) => return Ok(Held::Synced),
                Err(error) if self.unsynced.failed() => return Err(stored(error)),
                Err(_) => {}
            }
        }
        self.unsynced.owes(body);
        Ok(Held::Waits)
    }

    /// The body of a reference that this store made, read and held to its hash: a reference of
    /// another scheme, or of a body that has no file, is unknown.
    pub(crate) fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        let Some(digest) = digest_of(body) else {
            return Err(BlobError::Unknown);
        };
        let bytes = match std::fs::read(self.path_of(digest)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(BlobError::Unknown);
            }
            Err(error) => return Err(stored(error)),
        };
        if hex(&Sha256::digest(&bytes)) != digest {
            return Err(BlobError::Store(StoreError::new(format!(
                "the body of {} is damaged: its content has another hash",
                body.as_str()
            ))));
        }
        Ok(bytes)
    }

    /// Removes the file of a body, and gives whether there was one. It writes nothing. A file whose sync is
    /// owed is closed first, so that its name is free once it is removed. An error where the home went, and the
    /// file waits.
    pub(crate) fn remove(&self, body: &BodyRef) -> Result<bool, BlobError> {
        let Some(digest) = digest_of(body) else {
            return Ok(false);
        };
        self.stands().map_err(stored)?;
        self.unsynced.lets_go(body);
        match std::fs::remove_file(self.path_of(digest)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(stored(error)),
        }
    }

    /// Removes what a put that died left beside the places of its bodies, and the file of every
    /// reference that `keep` does not keep, and gives how many files. `keep` gives an error where
    /// it cannot tell, and the file stays. It lists the folder once and reads no body, and it
    /// writes nothing. A file that the system does not let go now waits on the lists of the blob
    /// store.
    ///
    /// Where it cannot see everything, the sweep is owed ([`Files::owe_sweep`]): a folder of the
    /// bodies that it cannot list, an entry that it cannot read, and a reference that `keep`
    /// cannot tell. A name among the folders of the bodies that is no folder, by the kind that the
    /// listing gives of the name itself, holds no body: it is passed over and owes nothing.
    ///
    /// A link at any level below the folder of the bodies, a junction on Windows among them, is no
    /// part of the store, since the store makes none: the folder of the scheme, a folder of the
    /// bodies, or a name among the bodies. The sweep passes over it, whether it can be listed or
    /// not: it lists nothing through it, removes nothing through it and removes no link, and owes
    /// nothing for it. The folder of the bodies itself may stand behind a link, as a home on
    /// another drive does. A folder of the scheme that cannot be listed is an error, which its
    /// caller owes, and so is a home that went. Where it goes while the sweep runs, the sweep ends and is
    /// owed.
    pub(crate) fn sweep(
        &mut self,
        mut keep: impl FnMut(&BodyRef) -> Result<bool, BlobError>,
    ) -> Result<u64, BlobError> {
        self.stands().map_err(stored)?;
        let scheme = self.root.join(SCHEME);
        // The kind of the name itself, which a link does not change: a link is no folder.
        if std::fs::symlink_metadata(&scheme).is_ok_and(|found| found.file_type().is_symlink()) {
            return Ok(0);
        }
        let firsts = match std::fs::read_dir(&scheme) {
            Ok(firsts) => firsts,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(stored(error)),
        };
        let mut removed = 0;
        for first in firsts {
            let Ok(first) = first else {
                self.owed = true;
                break;
            };
            // The kind of the name itself, which a link does not change: a link is no folder.
            match first.file_type() {
                Ok(kind) if kind.is_dir() => {}
                Ok(_) => continue,
                Err(_) => {
                    self.owed = true;
                    continue;
                }
            }
            let Ok(files) = std::fs::read_dir(first.path()) else {
                self.owed = true;
                continue;
            };
            let first = first.path();
            let digits = first
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            for file in files {
                let Ok(file) = file else {
                    self.owed = true;
                    break;
                };
                match file.file_type() {
                    Ok(kind) if kind.is_symlink() => continue,
                    Ok(_) => {}
                    Err(_) => {
                        self.owed = true;
                        continue;
                    }
                }
                let name = file.file_name().to_string_lossy().into_owned();
                // The body whose file it is, and none for what a put left beside a place.
                let mut of = None;
                if !name.ends_with(PART) {
                    // A name that makes no reference of this store is no body of it, and stays.
                    let Some(body) = digits.as_ref().and_then(|digits| {
                        BodyRef::try_from(format!("{SCHEME}:{digits}{name}")).ok()
                    }) else {
                        continue;
                    };
                    if digest_of(&body).is_none_or(|digest| self.path_of(digest) != file.path()) {
                        continue;
                    }
                    match keep(&body) {
                        Ok(false) => {}
                        Ok(true) => continue,
                        Err(_) => {
                            self.owed = true;
                            continue;
                        }
                    }
                    of = Some(body);
                }
                if self.stands().is_err() {
                    self.owed = true;
                    return Ok(removed);
                }
                match (std::fs::remove_file(file.path()), of) {
                    (Ok(()), _) => removed += 1,
                    (Err(_), Some(body)) => self.pending.push(body),
                    (Err(_), None) => self.parts.push(file.path()),
                }
            }
        }
        Ok(removed)
    }

    /// Removes the parts of puts that wait, and keeps on the list each that the system still does
    /// not let go, and all of them where the home went.
    pub(crate) fn remove_parts(&mut self) {
        if self.parts.is_empty() || self.stands().is_err() {
            return;
        }
        self.parts.retain(|part| match std::fs::remove_file(part) {
            Ok(()) => false,
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        });
    }

    /// Whether no body and no part waits, and no sweep is owed.
    pub(crate) fn nothing_waits(&self) -> bool {
        self.pending.is_empty() && self.parts.is_empty() && !self.owed
    }

    /// Holds that the sweep after an unclean stop is owed, since it could not see everything or
    /// failed: the close then leaves the store marked as not stopped cleanly, so that the next
    /// opening sweeps again.
    pub(crate) fn owe_sweep(&mut self) {
        self.owed = true;
    }

    /// Leaves to the sweep of the next opening the bodies that wait after the first `from` of the
    /// list, which are those of a group whose commit failed: the group began with `from` bodies
    /// waiting ([`Files::waiting`]). Whether that commit is on the disk is known only when the
    /// store is opened again, which recovers the journal where it holds the commit. So no file of
    /// theirs is removed for the life of the store, and the sweep is owed: the close leaves the
    /// store marked as not stopped cleanly, and the next opening keeps the file of each body whose
    /// row came back present and removes the others, as after an unclean stop. The bodies that
    /// waited before the group stay on the list, so the end of the group tries their files again.
    pub(crate) fn leave_to_the_sweep(&mut self, from: usize) {
        let from = from.min(self.pending.len());
        self.left.extend(self.pending.drain(from..));
        self.owed = true;
    }

    /// How many bodies wait on the list now: a group notes it when it begins.
    pub(crate) fn waiting(&self) -> usize {
        self.pending.len()
    }

    /// Whether the file of a body stays for the life of the store, left to the sweep of the next
    /// opening ([`Files::leave_to_the_sweep`]).
    pub(crate) fn left_to_the_sweep(&self, body: &BodyRef) -> bool {
        self.left.contains(body)
    }

    /// Keeps a body that waits: for the end of the transaction that put or removed it, or for the
    /// system to let its file go.
    pub(crate) fn defer(&mut self, body: BodyRef) {
        self.pending.push(body);
    }

    /// The bodies that waited, taken.
    pub(crate) fn take_pending(&mut self) -> Vec<BodyRef> {
        std::mem::take(&mut self.pending)
    }

    /// The file of a digest.
    fn path_of(&self, digest: &str) -> PathBuf {
        let (first, rest) = digest.split_at(2.min(digest.len()));
        self.root.join(SCHEME).join(first).join(rest)
    }
}

/// The digest of a reference of this store's scheme: 64 lowercase hexadecimal digits, which
/// `BodyRef` holds to for `sha256`.
fn digest_of(body: &BodyRef) -> Option<&str> {
    body.as_str()
        .strip_prefix(SCHEME)
        .and_then(|rest| rest.strip_prefix(':'))
}

/// Whether a file holds the body of a reference, and none where there is no file.
pub(crate) fn holds(file: &Path, body: &BodyRef) -> std::io::Result<Option<bool>> {
    #[cfg(test)]
    crate::sqlite::unsynced::of_a_body(crate::sqlite::unsynced::OfABody::Held, file)?;
    match std::fs::read(file) {
        Ok(bytes) => Ok(Some(
            digest_of(body) == Some(hex(&Sha256::digest(&bytes)).as_str()),
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// An error of the system as an error of the store.
fn stored(error: std::io::Error) -> BlobError {
    BlobError::Store(StoreError::new(error))
}

/// Lowercase hexadecimal digits.
fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{FOLDER, Files, PART, SCHEME, clean, folder_at};
    use crate::contract::BlobError;
    use crate::sqlite::moving::Pause;
    use hive_core::body::BodyRef;

    /// The calls that write a file, or move or copy one onto a name.
    const WRITES: &[&str] = &[
        "File::create",
        "create_new",
        "OpenOptions",
        "fs::write",
        "fs::rename",
        "moving::moved",
        "fs::copy",
        "fs::hard_link",
        "write_all",
    ];

    /// The calls that remove a file, which write nothing.
    const REMOVES: &[&str] = &["fs::remove_file", "fs::remove_dir"];

    /// The functions that may remove a file: the put, of what it left beside the place, and the
    /// removals and the sweep, which take no body.
    const REMOVERS: &[&str] = &[
        "put(&mut self, body: &Passed, is_kept: Kept<'_>)",
        "remove(&self, body: &BodyRef)",
        "sweep(",
        "remove_parts(&mut self)",
    ];

    /// The files that may implement `Sanitizer` outside a folder named `sanitizer`: the sanitizer
    /// of phase 1 and the double of the suite in the contract, and the double of this block's
    /// tests, which passes every body.
    const SANITIZERS: &[&str] = &[
        "hive-store/src/contract/blobs.rs",
        "hive-store/src/contract/suite.rs",
        "hive-store/src/blobs/clean.rs",
    ];

    /// The Rust files under a folder, each with its path.
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                found.push(path);
            }
        }
    }

    /// No crate of the workspace implements `Sanitizer` outside the sanitizer's folders and the
    /// files that [`SANITIZERS`] names, since any implementation makes a pass through the gate.
    #[test]
    fn no_code_outside_the_sanitizer_implements_it() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        sources(&crates, &mut found);
        for path in found {
            let named = path.to_string_lossy().replace('\\', "/");
            let allowed = named.contains("/sanitizer/")
                || SANITIZERS.iter().any(|file| named.ends_with(file));
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            for line in source.lines() {
                let implements = line.trim_start().starts_with("impl")
                    && (line.contains(" Sanitizer for ") || line.contains("::Sanitizer for "));
                assert!(
                    allowed || !implements,
                    "{named}: `{}` implements the sanitizer outside its folders, which would make a pass through the gate of the blob store",
                    line.trim()
                );
            }
        }
    }

    /// The calls of a source that write or remove a file outside the functions that may, each as
    /// `<function>: <line>`. The code is read up to its module of tests; a line that is a comment
    /// is no call.
    fn misplaced(source: &str) -> Vec<String> {
        let code = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default();
        let mut function = "";
        let mut found = Vec::new();
        for line in code.lines() {
            let trimmed = line.trim_start();
            let signature = ["pub(crate) ", "pub(super) ", "pub "]
                .iter()
                .find_map(|visibility| trimmed.strip_prefix(visibility))
                .unwrap_or(trimmed);
            if let Some(rest) = signature.strip_prefix("fn ") {
                function = rest;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            let writes = WRITES.iter().any(|write| line.contains(write));
            let removes = REMOVES.iter().any(|remove| line.contains(remove));
            let allowed = if writes {
                function.starts_with("put(&mut self, body: &Passed, is_kept: Kept<'_>)")
            } else {
                !removes || REMOVERS.iter().any(|remover| function.starts_with(remover))
            };
            if !allowed {
                found.push(format!("{function}: {}", line.trim()));
            }
        }
        found
    }

    /// The source of this folder writes a file in `put` alone, and `put` takes a pass. A file is
    /// removed in `put`, `remove` and `sweep` alone, none of which writes one.
    #[test]
    fn the_blob_store_writes_in_one_function_and_it_takes_a_pass() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("blobs");
        let mut found = Vec::new();
        sources(&folder, &mut found);
        assert!(
            found.iter().any(|path| path.ends_with("mod.rs")),
            "{} holds no source",
            folder.display()
        );
        for path in found {
            let source = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let misplaced = misplaced(&source);
            assert!(
                misplaced.is_empty(),
                "{}: {misplaced:?} writes or removes a file outside `put`, the one write of a body, which takes a pass",
                path.display()
            );
        }
    }

    /// The scan of the gate finds a write outside `put`, in a function of any visibility, and a
    /// removal outside the functions that may remove.
    #[test]
    fn the_scan_of_the_gate_finds_a_write_outside_put() {
        let source = "\
impl Files {
    pub fn put(&mut self, body: &Passed, is_kept: Kept<'_>) -> Result<Put, BlobError> {
        std::fs::rename(&beside, &path)?;
    }
    pub(crate) fn leak(&self, bytes: &[u8]) {
        let _ = std::fs::write(self.root.join(\"leak\"), bytes);
    }
    fn prune(&self) {
        let _ = std::fs::remove_file(self.root.join(\"old\"));
    }
    // std::fs::write in a comment is no call
}
#[cfg(test)]
mod tests {
    fn writes() { std::fs::write(\"x\", b\"\").unwrap(); }
}
";
        let found = misplaced(source);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("leak(&self"), "{found:?}");
        assert!(found[1].starts_with("prune(&self"), "{found:?}");
    }

    /// Puts a body whose row the store has where `is_kept`.
    fn put(files: &mut Files, body: &[u8], is_kept: bool) -> BodyRef {
        let put = files.put(&clean::passed(body), &|_| Ok(is_kept)).unwrap();
        assert!(!put.owed, "no put outside a group owes its sync");
        put.reference
    }

    /// A body put twice is one file with one reference, read back as it passed, and a
    /// reference of another body is unknown.
    #[test]
    fn a_body_put_twice_is_one_file_read_back_as_it_passed() {
        let home = hive_testkit::runner::home::Home::new("blob-files").unwrap();
        let mut files = Files::new(
            home.folder().join(FOLDER),
            folder_at(home.folder()),
            Pause::none(),
            true,
        );
        let once = put(&mut files, b"a body", false);
        let twice = put(&mut files, b"a body", true);
        assert_eq!(put(&mut files, b"a body", false), once);
        assert_eq!(once, twice);
        assert_eq!(files.get(&once).unwrap(), b"a body");
        let other =
            hive_core::body::BodyRef::try_from(format!("sha256:{}", "0".repeat(64))).unwrap();
        assert!(matches!(files.get(&other), Err(BlobError::Unknown)));
        let mut names = Vec::new();
        files_under(&home.folder().join(FOLDER), &mut names);
        assert_eq!(
            names.len(),
            1,
            "one body is one file and nothing beside it: {names:?}"
        );
    }

    /// Every file under a folder.
    fn files_under(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path, found);
            } else {
                found.push(path);
            }
        }
    }

    /// The sweep removes what a put that died left beside a place, and nothing else.
    #[test]
    fn the_sweep_removes_what_a_put_left_beside_and_nothing_else() {
        let home = hive_testkit::runner::home::Home::new("blob-sweep").unwrap();
        let mut files = Files::new(
            home.folder().join(FOLDER),
            folder_at(home.folder()),
            Pause::none(),
            true,
        );
        assert_eq!(
            files.sweep(|_| Ok(true)).unwrap(),
            0,
            "a store with no body has nothing to sweep"
        );
        let kept = put(&mut files, b"a body", false);
        let digest = kept.as_str().strip_prefix("sha256:").unwrap();
        let left = home
            .folder()
            .join(FOLDER)
            .join(SCHEME)
            .join(&digest[..2])
            .join(format!("{digest}.1-0{PART}"));
        std::fs::write(&left, b"half of a bo").unwrap();
        assert_eq!(files.sweep(|_| Ok(true)).unwrap(), 1);
        assert!(!left.exists(), "the sweep left {}", left.display());
        assert_eq!(
            files.get(&kept).unwrap(),
            b"a body",
            "the sweep kept the body"
        );
    }

    /// A home that goes while the sweep runs, and another at its path: the sweep ends before it removes a file
    /// there, neither one that names a body nor what a put left beside a place, and is owed.
    #[cfg(unix)]
    #[test]
    fn a_sweep_ends_where_another_home_takes_the_path() {
        let [home, away, new] = ["blob-went", "blob-went-away", "blob-went-by"]
            .map(|name| hive_testkit::runner::home::Home::new(name).unwrap());
        let of = |home: &Path| {
            let mut files = Files::new(home.join(FOLDER), folder_at(home), Pause::none(), true);
            let bodies = [b"one body".as_slice(), b"another body"];
            let [one, _] = bodies.map(|body| put(&mut files, body, false));
            let digest = one.as_str().strip_prefix("sha256:").unwrap();
            let place = home.join(FOLDER).join(SCHEME).join(&digest[..2]);
            std::fs::write(place.join(format!("{digest}.1-0{PART}")), b"half").unwrap();
            files
        };
        let mut files = of(home.folder());
        of(new.folder());
        let mut went = false;
        let swept = files.sweep(|_| {
            if !went {
                went = true;
                std::fs::rename(home.folder(), away.folder()).unwrap();
                std::fs::rename(new.folder(), home.folder()).unwrap();
            }
            Ok(false)
        });
        // What was swept before the first body was asked of went from the home that the store opened.
        assert!(swept.unwrap() <= 1);
        let mut names = Vec::new();
        files_under(&home.folder().join(FOLDER), &mut names);
        assert_eq!(names.len(), 3, "each file of the other home: {names:?}");
        assert!(!files.nothing_waits(), "the sweep is owed");
    }

    /// Two folders may have one number, each on a device of its own, as the root of one drive and that of another
    /// do. A test makes no second device, so the store is told that its home was on another.
    #[cfg(unix)]
    #[test]
    fn a_home_with_the_number_of_another_on_another_device_is_another() {
        let home = hive_testkit::runner::home::Home::new("blob-device").unwrap();
        let (device, number) = folder_at(home.folder()).unwrap();
        let other = Some((device.wrapping_add(1), number));
        let mut files = Files::new(home.folder().join(FOLDER), other, Pause::none(), true);
        let put = files.put(&clean::passed(b"a body"), &|_| Ok(false));
        assert!(matches!(put, Err(BlobError::Store(_))), "{put:?}");
        assert!(!home.folder().join(FOLDER).exists(), "nothing is made");
    }

    /// A removed file is gone, and a second removal finds none.
    #[test]
    fn a_removed_file_is_gone() {
        let home = hive_testkit::runner::home::Home::new("blob-remove").unwrap();
        let mut files = Files::new(
            home.folder().join(FOLDER),
            folder_at(home.folder()),
            Pause::none(),
            true,
        );
        let body = put(&mut files, b"a body", false);
        assert!(files.remove(&body).unwrap());
        assert!(matches!(files.get(&body), Err(BlobError::Unknown)));
        assert!(!files.remove(&body).unwrap());
    }
}
