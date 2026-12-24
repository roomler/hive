//! The files of this node as they are asked for on the word of the log or of a file of git ([`Near`]).
//!
//! The daemon reads the files of a place by the folder that the log names. A transcript may have named it,
//! and whoever may write there may put a link in its place, or in the place of a folder on the way. Were
//! such a path followed as it stands, it could make the daemon contact another machine. So each path is
//! judged before the file system is asked for it, as the writer of shadow mode does (`daemon/router.rs`):
//! the way to it is walked by the text of its links (`Spelling::way`), and one that leads to another machine
//! than the folders that it may lie beside is not asked for.
//!
//! **What may not be asked is no absent file.** It gives an error of its own, so whoever reads says that
//! nobody knows what stands there. A definition that is not known is never passed over for the next one, and
//! a checkout that is not known takes no limit off.
//!
//! What a method reads of the path itself, and not of where it leads, is judged by the folder that holds it:
//! a link there gives its text.
//!
//! **One reading is one moment.** The files of a call are read while its hook waits, for milliseconds, and the
//! same folders are on the way to many files. So each [`Near`] asks the file system once what stands at a path
//! and where it leads, and the next reading asks anew. A file is no such answer: its stamp and its text are
//! asked for each time.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling};
use hive_registry::file::{Files, Item, Stamp, Standing};
use hive_store::ingest::places::Resolve;
use hive_store::projections::tree::places::Place;

/// The files of this node, each asked for beside a few folders alone (the module doc).
pub struct Near<'a> {
    files: &'a dyn Files,
    places: &'a dyn Resolve,
    /// The folders beside which a path may lie.
    beside: Vec<Spelling>,
    /// What was judged so far, since the same folders are on the way to many files.
    judged: Mutex<BTreeMap<PathBuf, bool>>,
    /// What the file system said so far (the module doc).
    said: Said,
}

/// What the file system said in one reading.
#[derive(Default)]
struct Said {
    /// What stands at each path on the way to another one.
    ways: Mutex<BTreeMap<String, Stands>>,
    /// The canonical path of each, and `None` where nothing stands there.
    canonical: Mutex<BTreeMap<PathBuf, Option<PathBuf>>>,
    /// What stands at each path that is no file, and `None` where nothing does.
    standing: Mutex<BTreeMap<PathBuf, Option<Standing>>>,
}

/// What `said` holds of `at`, or else what `asks` gives, which it holds from then on where `keeps` says so.
fn once<T: Clone>(
    said: &Mutex<BTreeMap<PathBuf, Option<T>>>,
    at: &Path,
    keeps: impl Fn(&T) -> bool,
    asks: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    let nothing = || io::Error::from(io::ErrorKind::NotFound);
    let known = lock(said).get(at).cloned();
    if let Some(known) = known {
        return known.ok_or_else(nothing);
    }
    let asked = asks();
    let known = match &asked {
        Ok(found) if keeps(found) => Some(Some(found.clone())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(None),
        _ => None,
    };
    if let Some(known) = known {
        lock(said).insert(at.to_owned(), known);
    }
    asked
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<'a> Near<'a> {
    /// The files through `files`, by the links that `places` says, beside the folder of `place` where that
    /// resolved when it was recorded, and otherwise on this node alone. `own` are folders of the person,
    /// whose machine may be asked as well.
    pub fn new<'b>(
        files: &'a dyn Files,
        places: &'a dyn Resolve,
        place: Option<&Place>,
        own: impl IntoIterator<Item = &'b Path>,
    ) -> Self {
        let recorded = place.filter(|place| place.resolved);
        let recorded = recorded.map(|place| place.folder.clone());
        let own = own.into_iter().filter_map(folder_of);
        // A path of this node lies beside any folder.
        let here = Folder::new(".").ok();
        let beside = recorded.into_iter().chain(own).chain(here);
        Self {
            files,
            places,
            beside: beside
                .map(|folder| Spelling::of(places.system(), &folder))
                .collect(),
            judged: Mutex::default(),
            said: Said::default(),
        }
    }

    /// Whether the file system may be asked where `at` leads.
    fn leads_near(&self, at: &Path) -> bool {
        let known = lock(&self.judged).get(at).copied();
        if let Some(near) = known {
            return near;
        }
        let near = folder_of(at).is_some_and(|folder| {
            let at = Spelling::of(self.places.system(), &folder);
            let stands = |path: &str| self.stands(path);
            let mut ways = self.beside.iter().map(|beside| at.way(beside, &stands));
            ways.any(|way| way != Way::Elsewhere)
        });
        lock(&self.judged).insert(at.to_owned(), near);
        near
    }

    /// What stands at a path on the way to another one.
    fn stands(&self, path: &str) -> Stands {
        let known = lock(&self.said.ways).get(path).cloned();
        known.unwrap_or_else(|| {
            let stands = self.places.stands(path);
            lock(&self.said.ways).insert(path.to_owned(), stands.clone());
            stands
        })
    }

    /// Whether the file system may be asked for what stands at `at` itself.
    fn is_near(&self, at: &Path) -> bool {
        let is_said = folder_of(at).is_some_and(|folder| {
            let at = Spelling::of(self.places.system(), &folder);
            self.beside.iter().any(|beside| at.may_be_asked(beside))
        });
        is_said && at.parent().is_none_or(|above| self.leads_near(above))
    }

    /// The files, where `near` says that they may be asked.
    fn asks(&self, near: bool) -> io::Result<&'a dyn Files> {
        near.then_some(self.files).ok_or_else(|| {
            io::Error::other("it leads to another machine, or nobody can tell where")
        })
    }
}

/// A path as a text that a file may name, or `None` where it is none.
fn folder_of(at: &Path) -> Option<Folder> {
    Folder::new(at.to_str()?).ok()
}

impl Files for Near<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(self.leads_near(folder))?.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.asks(self.leads_near(file))?.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(self.leads_near(file))?.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let files = self.asks(self.leads_near(path))?;
        let asks = || files.canonical(path);
        once(&self.said.canonical, path, |_| true, asks)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(self.leads_near(folder))?.entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let files = self.asks(self.is_near(path))?;
        let is_no_file = |stands: &Standing| !matches!(stands, Standing::File(_));
        let asks = || files.standing(path);
        once(&self.said.standing, path, is_no_file, asks)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(self.is_near(file))?.read_here(file)
    }
}

#[cfg(test)]
mod tests;
