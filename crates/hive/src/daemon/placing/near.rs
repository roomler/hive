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
//! **A link whose text is no Unicode** has no spelling, so the way of a spelling ends at it, and nothing says there
//! that it is a link. Whoever is asked for the path follows it all the same. So from there on the registry walks
//! (`hive_registry::file::walk_to`), which reads a link as the system gives it. Each name is judged before it is
//! asked for, by its text with a sign in the place of what is no Unicode. On Windows the registry makes no path of
//! some texts, as that of a device, and passes such a link by its name: nothing below that name is asked for. All of
//! this holds for a link that is the last name of a path. Below one in the middle nothing is asked for, as below each
//! name of which nobody knows what it is.
//!
//! **One reading is one moment.** The files of a call are read while its hook waits, for milliseconds, and the
//! same folders are on the way to many files. So each [`Near`] asks the file system once what stands at a path
//! and where it leads, and the next reading asks anew. A file is no such answer: its stamp and its text are
//! asked for each time. The walk of the registry asks for itself, once for each folder beside which the path may
//! lie, and its answer is kept.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling};
use hive_registry::file::{End, Files, Item, Says, Stamp, Standing, What, walk_to};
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
            self.beside
                .iter()
                .any(|beside| match at.way(beside, &stands) {
                    Way::To(end, Stands::Other) => self.walks_near(Path::new(end.text()), beside),
                    Way::To(..) | Way::Nothing => true,
                    Way::Elsewhere => false,
                })
        });
        lock(&self.judged).insert(at.to_owned(), near);
        near
    }

    /// The same for the end of a way, of which its spelling does not tell what it is (the module doc, A link whose
    /// text is no Unicode).
    fn walks_near(&self, at: &Path, beside: &Spelling) -> bool {
        let files = Judged {
            files: self.files,
            beside,
            followed: Mutex::default(),
        };
        let end = walk_to(&files, at, &mut |met| match met.what {
            What::Text(_) => {
                lock(&files.followed).push(met.link.to_owned());
                Says::Follow
            }
            What::Refused(error) => Says::Unknown(error),
        });
        // What is unseen is followed by the system, and nobody read where to.
        matches!(end, End::Lies { unseen: None, .. } | End::Nothing { .. })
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

/// The files as a walk asks for them, each path judged by its text before it is asked for.
struct Judged<'a> {
    files: &'a dyn Files,
    beside: &'a Spelling,
    /// The links that were followed. Where the text of one was read the way goes on where that leads, so what is asked
    /// for below the link itself is behind a text that was not.
    followed: Mutex<Vec<PathBuf>>,
}

impl Judged<'_> {
    fn asks(&self, at: &Path) -> io::Result<&dyn Files> {
        let is_behind = |link: &PathBuf| at != link && at.starts_with(link);
        if lock(&self.followed).iter().any(is_behind) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let text = Folder::new(at.to_string_lossy()).ok();
        let at = text.map(|text| Spelling::of(self.beside.system(), &text));
        at.is_some_and(|at| at.may_be_asked(self.beside))
            .then_some(self.files)
            .ok_or_else(|| io::ErrorKind::Unsupported.into())
    }
}

impl Files for Judged<'_> {
    // A walk asks for none of these five, and the text of a path does not say where its last name leads.
    fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn entries(&self, _: &Path) -> io::Result<Vec<Item>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn read_here(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.asks(path)?.canonical(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.asks(path)?.standing(path)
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
