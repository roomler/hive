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
//! **A link of a repository is followed nowhere**, to a place of this node neither, as the registry follows none on
//! the way to a checkout (`hive_registry::file::Whose`, which says whose a link is). The text of a link does not tell
//! that a folder is a share that the person mounted, so what a pull brings would say which machine is asked. The work
//! behind such a link is held as where its folder is gone. The log names a folder by the path to which it led, on
//! which no link was, so a link that is there now came later. Two folders may have had theirs all along: one that did
//! not resolve as it was recorded, and one below a distribution of WSL, which Windows names by the path by which it was
//! opened. So behind a link of the person's own folder there, kept as a repository, the work is held as where its folder
//! is gone too. The registry reads no such checkout either.
//!
//! A link of the person is followed on this node, and so is each one below the folders that are the person's own word:
//! the home, the folder with their configuration of the harness, and those in which an organisation keeps its settings.
//! They may keep these as repositories. Where nobody knows whose a link is, or it or a folder on the way to it is another
//! thing at the next look, it is not followed. Two such changes no look tells: a link below a distribution of WSL that
//! came after the walk, which is the first look there, and one whose text is no Unicode that is a file by then.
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
//! asked for each time.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling};
use hive_registry::file::{End, Files, Item, MARKS, Says, Stamp, Standing, What, Whose, walk_to};
use hive_store::ingest::places::Resolve;
use hive_store::projections::tree::places::Place;

/// Below this a node of Windows has the distributions of WSL. What stands there it says by where a link leads, and the
/// files say of a link that nobody can read it (`hive_registry::file`, What passes).
const WSL: &str = r"\\wsl.localhost\";

/// The files of this node, each asked for beside a few folders alone (the module doc).
pub struct Near<'a> {
    files: &'a dyn Files,
    places: &'a dyn Resolve,
    /// The folders beside which a path may lie.
    beside: Vec<Spelling>,
    /// Whose a link is.
    whose: Whose,
    /// The folders below which each link is followed, whoever keeps the folder in which it lies.
    theirs: Vec<PathBuf>,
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
    /// Whether a link that is not followed stands at each of these paths.
    not_followed: Mutex<BTreeMap<String, bool>>,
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
    /// resolved when it was recorded, and otherwise on this node alone. The machine of each folder `beside` may
    /// be asked as well, and that of each one of `theirs`, below which every link is followed. `whose` says whose
    /// each other link is.
    pub fn new<'b>(
        (files, places): (&'a dyn Files, &'a dyn Resolve),
        place: Option<&Place>,
        (whose, beside): (Whose, impl IntoIterator<Item = &'b Path>),
        theirs: impl IntoIterator<Item = &'b Path>,
    ) -> Self {
        let recorded = place.filter(|place| place.resolved);
        let recorded = recorded.map(|place| place.folder.clone());
        let theirs: Vec<&Path> = theirs.into_iter().collect();
        let own = beside.into_iter().chain(theirs.iter().copied());
        let own: Vec<Folder> = own.filter_map(folder_of).collect();
        // A path of this node lies beside any folder.
        let here = Folder::new(".").ok();
        let beside = recorded.into_iter().chain(own).chain(here);
        Self {
            files,
            places,
            beside: beside
                .map(|folder| Spelling::of(places.system(), &folder))
                .collect(),
            whose,
            theirs: theirs.into_iter().map(Path::to_owned).collect(),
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
            let is_theirs = self.theirs.iter().any(|one| at.starts_with(one));
            let at = Spelling::of(self.places.system(), &folder);
            // Whether the way came to a link that is not followed, behind which nothing is asked.
            let ends = Cell::new(false);
            let stands = |path: &str| {
                if !is_theirs && self.is_not_followed(path) {
                    ends.set(true);
                    return Stands::Nothing;
                }
                self.stands(path)
            };
            let mut ways = self
                .beside
                .iter()
                .map(|beside| (beside, at.way(beside, &stands)));
            let near = ways.any(|(beside, way)| match way {
                Way::To(end, Stands::Other) => {
                    self.walks_near(Path::new(end.text()), beside, is_theirs)
                }
                Way::To(..) | Way::Nothing => true,
                Way::Elsewhere => false,
            });
            near && !ends.get()
        });
        lock(&self.judged).insert(at.to_owned(), near);
        near
    }

    /// The same for the end of a way, of which its spelling does not tell what it is (the module doc, A link whose
    /// text is no Unicode).
    fn walks_near(&self, at: &Path, beside: &Spelling, is_theirs: bool) -> bool {
        // The links that were followed. Where the text of one was read the way goes on where that leads, so what is
        // asked for below the link itself is behind a text that was not.
        let followed: Mutex<Vec<PathBuf>> = Mutex::default();
        let files = Judged {
            near: self,
            may: |at: &Path| {
                let is_behind = |link: &PathBuf| at != link && at.starts_with(link);
                let is_behind = lock(&followed).iter().any(is_behind);
                let may = !is_behind && self.may_be_asked(at, &[beside]);
                may.then_some(()).ok_or(io::ErrorKind::Unsupported)
            },
        };
        let end = walk_to(&files, at, &mut |met| match met.what {
            // The way led to `at` over no link, so one that is met before it came since.
            What::Text(_) if met.link != at && lock(&followed).is_empty() => Says::Stop,
            What::Text(_) if is_theirs || self.follows(met.folder) => {
                lock(&followed).push(met.link.to_owned());
                Says::Follow
            }
            What::Text(_) => Says::Stop,
            What::Refused(error) => Says::Unknown(error),
        });
        let is_followed = !lock(&followed).is_empty();
        match end {
            // A pipe or a device, if it is no link. A folder would have been one a moment ago.
            End::Lies {
                unseen: None,
                stands,
                ..
            } => is_followed || matches!(stands, Some(Standing::File(_))),
            End::Nothing { .. } => is_followed,
            // What is unseen is followed by the system, and nobody read where to.
            _ => false,
        }
    }

    /// Whether a link stands at `path`, on whose way no other one is, that is not followed. What is a link the walk of
    /// the registry says: a volume that is mounted in a folder is none.
    ///
    /// The walk looks a second time at each name, and has to meet that link and nothing before it. Otherwise something
    /// changed since its text was read, or a look has no answer, and nobody knows whose it is.
    fn is_not_followed(&self, path: &str) -> bool {
        let is_wsl = path.starts_with(WSL);
        // Below WSL that question follows a link, so it is not asked before the walk.
        let text = match is_wsl {
            true => None,
            false => match self.stands(path) {
                Stands::Link(text) => Some(text),
                _ => return false,
            },
        };
        if let Some(known) = lock(&self.said.not_followed).get(path) {
            return *known;
        }
        let mut is_not_followed = None;
        // The way of the spelling judged each name before it came here.
        let files = Judged {
            near: self,
            may: |_: &Path| Ok(()),
        };
        let at = Path::new(path);
        let end = walk_to(&files, at, &mut |met| {
            let is_before = met.link != at;
            // One that gives its text there came since, and nobody judged where it leads. What gives none is a link of
            // the person below WSL, through which the way went, or a folder at which nobody may look.
            let is_new = is_before && matches!(met.what, What::Text(_));
            let follows = !is_new && self.follows(met.folder);
            if follows && is_before {
                return Says::Follow;
            }
            is_not_followed = Some(!follows);
            Says::Stop
        });
        // The walk goes through a volume that is mounted there. Below WSL it met no link, so none was there.
        let is_not_followed = is_not_followed.unwrap_or_else(|| {
            let is_the_volume = |text: &str| {
                let is_same = |now: &Path| now.to_str() == Some(text);
                matches!(end, End::Lies { .. })
                    && matches!(self.standing_of(at), Ok(Standing::Link(now)) if is_same(&now))
            };
            text.is_some_and(|text| !is_the_volume(&text))
        });
        lock(&self.said.not_followed).insert(path.to_owned(), is_not_followed);
        is_not_followed
    }

    /// Whether a link in `folder`, on whose way no link is, is one of the person. Where nobody knows, it is not.
    fn follows(&self, folder: &Path) -> bool {
        let beside: Vec<&Spelling> = self.beside.iter().collect();
        // The marks of one folder follow each other, and one lies where the other does.
        let last: Mutex<Option<(PathBuf, bool)>> = Mutex::default();
        let marks = Judged {
            near: self,
            may: |at: &Path| {
                let above = at.parent().unwrap_or(at);
                let is_mark = MARKS
                    .iter()
                    .any(|mark| at.file_name() == Some(mark.as_ref()));
                let mut last = lock(&last);
                let may = match &*last {
                    Some((folder, may)) if is_mark && folder == above => *may,
                    _ => self.may_be_asked(at, &beside),
                };
                // The folder of the person may be asked for where a mark beside it is a machine.
                if is_mark {
                    *last = Some((above.to_owned(), may));
                }
                // What may not be asked is no mark: below an automounted folder each name is a machine.
                may.then_some(()).ok_or(io::ErrorKind::NotFound)
            },
        };
        matches!(self.whose.keeper(&marks, folder), Ok(None))
    }

    /// Whether `at` may be asked for beside one of these folders, by its text with a sign in the place of what is no
    /// Unicode.
    fn may_be_asked(&self, at: &Path, beside: &[&Spelling]) -> bool {
        let text = Folder::new(at.to_string_lossy()).ok();
        let at = text.map(|text| Spelling::of(self.places.system(), &text));
        at.is_some_and(|at| beside.iter().any(|beside| at.may_be_asked(beside)))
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
            io::Error::other(
                "it leads to another machine or through a link of a repository, or nobody can tell where",
            )
        })
    }

    fn canonical_of(&self, path: &Path) -> io::Result<PathBuf> {
        let asks = || self.files.canonical(path);
        once(&self.said.canonical, path, |_| true, asks)
    }

    fn standing_of(&self, path: &Path) -> io::Result<Standing> {
        let is_no_file = |stands: &Standing| !matches!(stands, Standing::File(_));
        let asks = || self.files.standing(path);
        once(&self.said.standing, path, is_no_file, asks)
    }
}

/// The files as the registry asks for them on a way: what stands at a path, and the canonical one of a folder. `may`
/// judges each path before it is asked for, or says what is told of it. What the reading knows already is not asked
/// for again.
struct Judged<'a, M> {
    near: &'a Near<'a>,
    may: M,
}

impl<M: Fn(&Path) -> Result<(), io::ErrorKind> + Send + Sync> Files for Judged<'_, M> {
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
        (self.may)(path)?;
        self.near.canonical_of(path)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        (self.may)(path)?;
        self.near.standing_of(path)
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
        self.asks(self.leads_near(path))?;
        self.canonical_of(path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.asks(self.leads_near(folder))?.entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.asks(self.is_near(path))?;
        self.standing_of(path)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.asks(self.is_near(file))?.read_here(file)
    }
}

#[cfg(test)]
mod tests;
