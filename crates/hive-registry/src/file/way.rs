//! The way to a checkout that is known already, walked anew at each scan.
//!
//! A checkout becomes a root under the path to which its folder led then, on which no link was. A checkout can
//! lie inside of a repository, as one of several projects or as a worktree, and a pull can put a link in the
//! place of its folder or of a folder above it. Were that path asked for as it stands, the system would follow
//! the link, and what a repository holds would say which place, and which node, is asked. So the way is walked
//! here, one name at a time ([`Whose::checkout_at`]): each name is asked what it is, and a link is read and
//! never followed.
//!
//! # Whose a link is
//!
//! - **A link of a repository** lies in a folder that a version control keeps: that folder or one above it
//!   holds one of [`MARKS`]. It is followed nowhere, to a place of this node or of the repository neither.
//!   The checkout does not stand at that path any more, and is no root while the link is there
//!   (`crate::registry`, A checkout behind a link).
//! - **A link of the person** is every other one, as where they moved their folder to another drive or to a
//!   share, or as `/var` of macOS. Its text is walked the same way, wherever it leads. So a link of a
//!   repository that stands on the way behind it is still seen.
//!
//! The person's folder is their own, also where they keep it as a repository: it is none here, as it is no
//! checkout for [`super::repository_of`], and a repository below it is one. A project file is no mark. It
//! says that a folder is a project, and not that anybody else puts files there.
//!
//! What a session reports as its folder, and what the person names in a command, is no such question: it is
//! asked for as it stands, once ([`Asks::AsNamed`]).
//!
//! # What passes
//!
//! A volume of this node that is mounted in a folder is no link, on Windows as elsewhere, and passes as a
//! folder. So does a folder in the middle of the way that the person may go through and may not look at, as on
//! a share, where no repository keeps the folder that holds it: a pull makes nothing that whoever pulled may
//! not look at.
//!
//! On Windows each name is asked for as the last one of a path, so that a dot or a blank at its end counts for
//! nothing, but in a path of the `\\?\` form, as a canonical one is.
//!
//! Of some links no path of this node can be made, and the system follows those of the person, or refuses to
//! ([`End::Lies`]):
//!
//! - one whose text is no path, as that of a device;
//! - on Windows, one that lies on a share and whose text does not begin at its own folder. The server goes
//!   through a junction there by its own drives, and whether this node follows a symbolic link there is a
//!   setting of Windows. Another place would be asked for by the text alone;
//! - below a distribution of WSL, each name of which Windows says neither that it is there nor that it is not:
//!   Windows does not read the text of a link there.
//!
//! # What is not seen
//!
//! - A link that is put there between the walk and the questions after it.
//! - A repository that no mark tells, as one that was unpacked from an archive.
//! - A repository that holds the end of a link which the system follows (`unseen`), from above it: which folders
//!   those are nobody knows. A link behind it passes as the person's where no mark stands between the two.
//! - On Windows, that the letter of a drive names a share. A link of the person there is walked by its text, as
//!   on a drive of this node, so a place of this node or another machine is asked for by it.
//! - A link of a repository whose text is a whole volume by its own name: Windows gives a volume that is mounted
//!   in a folder in the same words. It leads to a place on this node.
//! - Below a distribution of WSL, that a home there is the person's, where they keep it as a repository. The
//!   person's folder is the one that Windows has, so nobody knows whose a link in the other one is, and a
//!   checkout behind it is not read.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{FOLDER, Files, Item, MOST_LINKS, Stamp, Standing, as_written};

/// What a version control keeps at the top of its checkout: git, a worktree and a module of git among them,
/// Mercurial, Jujutsu and Subversion.
pub const MARKS: [&str; 4] = [".git", ".hg", ".jj", ".svn"];

/// Where the way to a checkout ends ([`Whose::checkout_at`]).
#[derive(Debug)]
pub enum Reached {
    /// At the folder, by its canonical path.
    At(PathBuf),
    /// At a link of a repository. Nothing was asked of where it leads.
    Linked(LinkOf),
    /// At nothing: a name on the way is not there, and the folder above it is.
    Nothing,
    /// Nobody knows, with the error of the file system, as on a drive that is away.
    Unknown(io::Error),
}

/// A link of a repository.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LinkOf {
    /// The path of the link.
    pub link: PathBuf,
    /// The folder of the repository, which holds its mark ([`MARKS`]).
    pub repository: PathBuf,
}

impl Reached {
    /// What a canonical path says that was asked for.
    fn of(canonical: io::Result<PathBuf>) -> Self {
        match canonical {
            Ok(at) => Self::At(at),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::Nothing,
            Err(error) => Self::Unknown(error),
        }
    }
}

/// How the folder of a checkout is asked for.
#[derive(Clone, Debug)]
pub(crate) enum Asks {
    /// As it stands: somebody names it in this moment.
    AsNamed,
    /// By the way to it, since it was named before.
    ByItsWay(Whose),
}

impl Asks {
    /// Where the folder `checkout` lies.
    pub(crate) fn reaches(&self, files: &dyn Files, checkout: &Path) -> Reached {
        match self {
            Self::AsNamed => Reached::of(files.canonical(checkout)),
            Self::ByItsWay(whose) => whose.checkout_at(files, checkout),
        }
    }
}

/// Files for whoever walks to one checkout after the other: what was a folder is one until the last way is
/// walked, and which folders hold a mark of a repository is asked once, so that the folders above many checkouts
/// are asked for once.
///
/// It is made for one scan or for one reading, and goes with it. Whoever kept it longer would walk past a link
/// that took the place of a folder since, and ask behind it, which the walk is there to prevent.
pub struct Ways<'a> {
    files: &'a dyn Files,
    /// Each folder, and each path of a mark, with `None` where that is not there.
    stands: Mutex<BTreeMap<PathBuf, Option<Standing>>>,
    /// The canonical paths that were asked for.
    canonical: Mutex<BTreeMap<PathBuf, PathBuf>>,
}

impl<'a> Ways<'a> {
    /// The files, of which nothing is known yet.
    pub fn new(files: &'a dyn Files) -> Self {
        Self {
            files,
            stands: Mutex::default(),
            canonical: Mutex::default(),
        }
    }

    fn stands(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Option<Standing>>> {
        self.stands.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn canonicals(&self) -> MutexGuard<'_, BTreeMap<PathBuf, PathBuf>> {
        (self.canonical.lock()).unwrap_or_else(PoisonError::into_inner)
    }
}

impl Files for Ways<'_> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.files.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.files.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.files.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        if let Some(known) = self.canonicals().get(path) {
            return Ok(known.clone());
        }
        let canonical = self.files.canonical(path)?;
        self.canonicals().insert(path.to_owned(), canonical.clone());
        Ok(canonical)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.files.entries(folder)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.files.read_here(file)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        if let Some(known) = self.stands().get(path) {
            return known.clone().ok_or_else(|| io::ErrorKind::NotFound.into());
        }
        let stands = self.files.standing(path);
        let name = path.file_name();
        let is_mark = name.is_some_and(|name| MARKS.iter().any(|mark| name == *mark));
        let kept = match &stands {
            Ok(stands) if is_mark || *stands == Standing::Folder => Some(Some(stands.clone())),
            Err(error) if is_mark && error.kind() == io::ErrorKind::NotFound => Some(None),
            _ => None,
        };
        if let Some(kept) = kept {
            self.stands().insert(path.to_owned(), kept);
        }
        stands
    }
}

/// Whose the links on a way are (the module doc), for one person. A registry says it for its own
/// ([`crate::registry::Registry::whose`]), and whoever asks for one of its checkouts asks by that, so that one
/// checkout is judged by one rule.
#[derive(Clone, Debug, Default)]
pub struct Whose {
    person: Option<PathBuf>,
}

impl Whose {
    /// For the person whose folder is `person`. Where nobody says which that is, `None`, each repository
    /// counts, the one that a person keeps their own folder as among them.
    pub fn of(person: Option<PathBuf>) -> Self {
        Self { person }
    }

    /// For the person of the home `home`: `person` where that is known, and otherwise the folder above the home
    /// where that is named as the default one is.
    pub fn at_home(home: &Path, person: Option<PathBuf>) -> Self {
        let is_default = home.file_name() == Some(FOLDER.as_ref());
        let above = home.parent().filter(|_| is_default);
        Self::of(person.or_else(|| above.map(Path::to_owned)))
    }

    /// Where the way to the folder `checkout` ends now, which was named before.
    ///
    /// The end of the way holds no link, but one that the system follows (the module doc, What passes), and is
    /// then asked for its canonical path. A path that is not written whole begins where the caller stands, whom
    /// nobody knows here, and is asked for as it is. Of one of a device nobody knows.
    pub fn checkout_at(&self, files: &dyn Files, checkout: &Path) -> Reached {
        if !checkout.is_absolute() {
            return Reached::of(files.canonical(checkout));
        }
        let mut repository = PathBuf::new();
        let end = walk_to(files, checkout, &mut |met| match (
            self.keeper(files, met.folder),
            met.what,
        ) {
            (Ok(None), _) => Says::Follow,
            (Ok(Some(top)), What::Text(_)) => {
                repository = top;
                Says::Stop
            }
            (Ok(Some(_)), What::Refused(error)) => Says::Unknown(error),
            (Err(error), What::Refused(_)) if is_refused(&error) => Says::Follow,
            (Err(error), _) => Says::Unknown(error),
        });
        match end {
            End::Lies { at, .. } => Reached::of(files.canonical(&at)),
            End::Stopped(link) => Reached::Linked(LinkOf { link, repository }),
            End::Nothing { led: false, .. } => Reached::Nothing,
            // As the system says of a link whose end is not there: its drive may be away.
            End::Nothing { led: true, .. } => Reached::Unknown(away()),
            End::Unknown { error, .. } => Reached::Unknown(error),
        }
    }

    /// The folder of the repository that keeps `folder`, on whose way no link is: that folder or the next one
    /// above it that holds one of [`MARKS`] and is not the person's. `None` where none does, and an error where
    /// nobody knows.
    ///
    /// A mark that nobody may look at is an error where no folder above holds one that is there.
    ///
    /// The marks are asked for by [`Files::standing`]. A folder that has one is asked for its canonical path
    /// where the person's is known, to tell whether it is theirs.
    pub fn keeper(&self, files: &dyn Files, folder: &Path) -> io::Result<Option<PathBuf>> {
        let mut refused = None;
        for above in folder.ancestors() {
            for mark in MARKS {
                match files.standing(&above.join(mark)) {
                    Ok(_) if self.is_the_persons(files, above)? => break,
                    Ok(_) => return Ok(Some(above.to_owned())),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) if is_refused(&error) => refused = refused.or(Some(error)),
                    Err(error) => return Err(error),
                }
            }
        }
        refused.map_or(Ok(None), Err)
    }

    /// Whether `folder` is the one of the person. A refusal here is no word on whether a mark is there, so it is
    /// given as another error.
    fn is_the_persons(&self, files: &dyn Files, folder: &Path) -> io::Result<bool> {
        let Some(person) = &self.person else {
            return Ok(false);
        };
        let person = match files.canonical(person) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            person => person.map_err(but_no_refusal)?,
        };
        Ok(person == files.canonical(folder).map_err(but_no_refusal)?)
    }
}

/// What stands on a way and may lead elsewhere ([`walk_to`]).
#[derive(Debug)]
pub struct Met<'a> {
    /// Its own path, on which no link is before the last name.
    pub link: &'a Path,
    /// The folder in which it lies.
    pub folder: &'a Path,
    /// What is known of it.
    pub what: What<'a>,
}

/// What is known of something on a way that may lead elsewhere.
#[derive(Debug)]
pub enum What<'a> {
    /// It is a link with this text, as the system gives it.
    Text(&'a Path),
    /// Nobody may look at it, and it is not the last name of the way, or it lies below a distribution of WSL
    /// and Windows does not read it.
    Refused(io::Error),
}

/// What a caller says of a link before anything behind it is asked ([`walk_to`]).
#[derive(Debug)]
pub enum Says {
    /// The way goes on where its text leads, and through what nobody may look at as through a folder.
    Follow,
    /// The way ends at it.
    Stop,
    /// Nobody knows now.
    Unknown(io::Error),
}

/// Where a way ends ([`walk_to`]).
#[derive(Debug)]
pub enum End {
    /// At a path that holds no link, but for `unseen`.
    Lies {
        /// The path.
        at: PathBuf,
        /// What stands there, or `None` where it was not asked: at the root of a drive or of a share, and at
        /// a link of which no path is made.
        stands: Option<Standing>,
        /// The last thing on the way that may be a link and through which the way went on, since no path is made
        /// of it or nobody may look at it (the module doc, What passes). Each name behind it was asked through
        /// it, so the system followed it there, and nobody knows which folders are above its end.
        unseen: Option<PathBuf>,
    },
    /// At this link, of which the caller said [`Says::Stop`].
    Stopped(PathBuf),
    /// At nothing, and nobody has to doubt it: what the way went through before leads somewhere.
    Nothing {
        /// The path that is not there. The folder above it is.
        at: PathBuf,
        /// Whether its last name stood in the text of a link.
        led: bool,
    },
    /// Nobody knows.
    Unknown {
        /// The path of which nobody knows.
        at: PathBuf,
        /// Why.
        error: io::Error,
    },
}

/// Walks to a path that is written whole. Each name is asked for in its order, by [`Files::standing`] and by
/// nothing else, so that no question goes through a link, but for one that the system has to follow
/// (`unseen` in [`End::Lies`]). At each link `says` is asked before anything behind it is.
///
/// A volume that is mounted in a folder and what is unseen may be away, and the system says then that nothing is
/// behind it. So where a name behind one is not there, that one is asked for its canonical path, and nobody
/// knows where it has none.
///
/// The paths have the form in which `path` is written, or the text of the last link that is written whole.
pub fn walk_to(files: &dyn Files, path: &Path, says: &mut dyn FnMut(Met<'_>) -> Says) -> End {
    let Some((mut at, mut rest)) = whole(path) else {
        let error = io::Error::new(io::ErrorKind::InvalidInput, "it is not written whole");
        return End::Unknown {
            at: path.to_owned(),
            error,
        };
    };
    let (mut stands, mut links) = (None, 0);
    // What the way went through though it may lead elsewhere, and whether it is unseen.
    let mut passed: Vec<(PathBuf, bool)> = Vec::new();
    // How many names are left behind the end of the first link whose text is being walked.
    let mut behind = None;
    while let Some(name) = rest.pop() {
        if name == ".." {
            // No link is on the way so far, so the folder above is the one before the last name.
            at.pop();
            stands = Some(Standing::Folder);
            continue;
        }
        let led = behind.is_some_and(|behind| rest.len() >= behind);
        let next = at.join(&name);
        let text = match files.standing(&next) {
            Ok(Standing::Link(text)) if !is_a_volume(&text) => text,
            Ok(Standing::Link(_)) => {
                passed.push((next.clone(), false));
                (at, stands) = (next, Some(Standing::Folder));
                continue;
            }
            Ok(there) => {
                (at, stands) = (next, Some(there));
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // Each folder on the way was asked but the root, whose drive may be away.
                if cfg!(windows) && at.parent().is_none() && files.standing(&at).is_err() {
                    return End::Unknown { at, error: away() };
                }
                let nearest = passed.iter().rfind(|(one, _)| at.starts_with(one));
                if let Some((one, _)) = nearest
                    && (files.canonical(one)).is_err_and(|error| !is_refused(&error))
                {
                    let (at, error) = (one.clone(), away());
                    return End::Unknown { at, error };
                }
                return End::Nothing { at: next, led };
            }
            Err(error) if is_refused(&error) && !rest.is_empty() || is_below_wsl(&next) => {
                let met = Met {
                    link: &next,
                    folder: &at,
                    what: What::Refused(error),
                };
                match says(met) {
                    Says::Follow => {}
                    Says::Stop => return End::Stopped(next),
                    Says::Unknown(error) => return End::Unknown { at: next, error },
                }
                passed.push((next.clone(), true));
                (at, stands) = (next, None);
                continue;
            }
            Err(error) => return End::Unknown { at: next, error },
        };
        links += 1;
        if links > MOST_LINKS {
            let error = io::Error::other("it leads through too many links");
            return End::Unknown { at: next, error };
        }
        match says(Met {
            link: &next,
            folder: &at,
            what: What::Text(&text),
        }) {
            Says::Follow => {}
            Says::Stop => return End::Stopped(next),
            Says::Unknown(error) => return End::Unknown { at: next, error },
        }
        if let Some((from, names)) = led_to(&at, &text) {
            if !led {
                behind = Some(rest.len());
            }
            (at, stands) = (from, Some(Standing::Folder));
            rest.extend(names);
        } else {
            passed.push((next.clone(), true));
            (at, stands) = (next, None);
        }
    }
    let mut unseen = passed.into_iter().filter(|(_, unseen)| *unseen);
    let unseen = unseen.rfind(|(one, _)| at.starts_with(one));
    let unseen = unseen.map(|(one, _)| one);
    End::Lies { at, stands, unseen }
}

/// The error for a way that is not there, of which nobody knows whether it is away.
fn away() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "the way to it is not there")
}

/// Whether an error says that the person may not look.
fn is_refused(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::PermissionDenied
}

/// The error, or another one in the place of a refusal.
fn but_no_refusal(error: io::Error) -> io::Error {
    match is_refused(&error) {
        true => io::Error::other(error),
        false => error,
    }
}

/// The server of the share on which a path of Windows lies.
fn share_of(path: &Path) -> Option<&OsStr> {
    use std::path::Prefix;
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    match prefix.kind() {
        Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => Some(server),
        _ => None,
    }
}

/// Whether a path lies below a distribution of WSL, by the server that Windows has for them.
fn is_below_wsl(path: &Path) -> bool {
    share_of(path).is_some_and(|server| {
        ["wsl.localhost", "wsl$"]
            .iter()
            .any(|wsl| server.eq_ignore_ascii_case(wsl))
    })
}

/// Whether the text of what Windows gives as a link is a whole volume: one that is mounted in a folder.
fn is_a_volume(text: &Path) -> bool {
    let text = as_written(text);
    let mut steps = text.components();
    let volume = matches!(steps.next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), std::path::Prefix::Verbatim(name)
            if name.to_string_lossy().starts_with("Volume{")));
    volume && steps.all(|step| step == Component::RootDir)
}

/// The folder at which the text of a link in the folder `from` begins, and its names, the next one last. `None`
/// for a text of which no path is made (the module doc, What passes).
fn led_to(from: &Path, text: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    let text = as_written(text);
    match text.components().next()? {
        Component::Prefix(_) | Component::RootDir if share_of(from).is_some() => None,
        Component::Prefix(_) => whole(&text),
        Component::RootDir if cfg!(windows) => {
            // From the root of the drive or of the share on which the link lies.
            let root = from.ancestors().last()?;
            Some((root.to_owned(), names_of(&text)))
        }
        Component::RootDir => whole(&text),
        _ => Some((from.to_owned(), names_of(&text))),
    }
}

/// The root of a path that is written whole, in the form in which it is written, and its names, the next one
/// last. `None` for any other path, and for one of a device or of a volume by its own name.
fn whole(path: &Path) -> Option<(PathBuf, Vec<OsString>)> {
    use std::path::Prefix;
    let mut steps = path.components();
    let of_a_device = matches!(steps.next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::Verbatim(_) | Prefix::DeviceNS(_)));
    if of_a_device || !path.is_absolute() {
        return None;
    }
    let root = path.ancestors().last()?;
    Some((root.to_owned(), names_of(path)))
}

/// The names of a path behind its root, the next one last, with `..` among them where the system reads it after
/// the link before it.
fn names_of(path: &Path) -> Vec<OsString> {
    let mut names: Vec<OsString> = Vec::new();
    for step in path.components() {
        match step {
            Component::Normal(name) => names.push(name.to_owned()),
            // Windows takes the name before a `..` away by the text alone.
            Component::ParentDir
                if cfg!(windows) && names.last().is_some_and(|last| last != "..") =>
            {
                names.pop();
            }
            Component::ParentDir => names.push("..".into()),
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    names.reverse();
    names
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::Disk;
    use super::*;

    /// What stands at a path of a played disk.
    #[derive(Clone, Debug)]
    enum Is {
        Folder,
        File,
        /// A link with this text.
        Link(PathBuf),
        /// A question about it fails so.
        Fails(io::ErrorKind),
    }

    /// A disk that is played, and keeps each path of which it was asked what stands there. It is asked for
    /// nothing else, but for the canonical path of what holds no link.
    #[derive(Default)]
    struct Played {
        stands: BTreeMap<PathBuf, Is>,
        /// Those whose canonical path gives no answer, and how it fails.
        unresolved: BTreeMap<PathBuf, io::ErrorKind>,
        asked: Mutex<Vec<PathBuf>>,
        /// Those whose canonical path was asked for.
        resolved: Mutex<Vec<PathBuf>>,
    }

    impl Played {
        fn asked(&self) -> Vec<PathBuf> {
            let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.clone()
        }
    }

    impl Files for Played {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            panic!("the way lists no folder: {}", folder.display())
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            panic!("the way asks for no stamp: {}", file.display())
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            panic!("the way reads no file: {}", file.display())
        }

        fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
            let resolved = self.resolved.lock();
            (resolved.unwrap_or_else(PoisonError::into_inner)).push(path.to_owned());
            for above in path.ancestors() {
                if let Some(Is::Link(text)) = self.stands.get(above) {
                    assert!(led_to(above, text).is_none(), "{}", path.display());
                }
            }
            let fails = self.unresolved.get(path);
            fails.map_or_else(|| Ok(path.to_owned()), |kind| Err((*kind).into()))
        }

        fn standing(&self, path: &Path) -> io::Result<Standing> {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.push(path.to_owned());
            match self.stands.get(path) {
                Some(Is::Folder) => Ok(Standing::Folder),
                Some(Is::File) => Ok(Standing::File(Stamp {
                    len: 0,
                    modified: None,
                    identity: None,
                })),
                Some(Is::Link(text)) => Ok(Standing::Link(text.clone())),
                Some(Is::Fails(kind)) => Err(io::Error::from(*kind)),
                None => Err(io::Error::from(io::ErrorKind::NotFound)),
            }
        }
    }

    /// A path of the played disk, from its root.
    fn at(path: &str) -> PathBuf {
        let root = if cfg!(windows) { r"\\?\C:\" } else { "/" };
        let names = path.split('/').filter(|name| !name.is_empty());
        names.fold(PathBuf::from(root), |at, name| at.join(name))
    }

    /// A disk on which this stands, and each folder above it, and the root.
    fn disk(stands: &[(&str, Is)]) -> Played {
        let mut played = Played::default();
        for (path, is) in stands {
            for above in at(path).ancestors().skip(1) {
                let above = played.stands.entry(above.to_owned());
                above.or_insert(Is::Folder);
            }
            played.stands.insert(at(path), is.clone());
        }
        played
    }

    /// A link whose text is this path from the root.
    fn to(path: &str) -> Is {
        Is::Link(at(path))
    }

    /// A link with a text that is not written whole.
    fn by(text: &str) -> Is {
        Is::Link(text.split('/').collect())
    }

    /// Where the way to a path ends for somebody who follows each link.
    fn end(files: &Played, path: &Path) -> End {
        walk_to(files, path, &mut |_| Says::Follow)
    }

    /// The end in words, with its path from the root.
    fn told(end: &End) -> (String, PathBuf) {
        match end {
            End::Lies { at, stands, unseen } => {
                let stands = match stands {
                    Some(Standing::Folder) => "a folder",
                    Some(Standing::File(_)) => "a file",
                    Some(Standing::Link(_)) => "a link",
                    None => "not asked",
                };
                let unseen = unseen.as_ref().map(|unseen| from_the_root(unseen));
                let unseen =
                    unseen.map_or_else(String::new, |unseen| format!(", through {unseen}"));
                (format!("lies, {stands}{unseen}"), at.clone())
            }
            End::Stopped(at) => ("stopped".to_owned(), at.clone()),
            End::Nothing { at, led } => (format!("nothing, led {led}"), at.clone()),
            End::Unknown { at, error } => (format!("unknown, {:?}", error.kind()), at.clone()),
        }
    }

    #[test]
    fn a_way_ends_where_its_names_and_the_texts_of_its_links_lead() {
        let files = disk(&[
            ("work/shop/web", Is::Folder),
            ("work/shop/note", Is::File),
            ("work/moved", to("far/shop")),
            ("far/shop/web", Is::Folder),
            ("far/shop/up", by("../../work/./shop")),
            ("work/twice", to("work/moved/up/web")),
            ("work/lost", to("far/gone/shop")),
            ("work/behind", to("work/lost/web")),
            ("work/nested", to("work/moved/gone")),
            ("work/round", by("round")),
            ("far/sick", Is::Fails(io::ErrorKind::TimedOut)),
            ("work/sick", to("far/sick/web")),
        ]);
        for (path, is, ends) in [
            ("work/shop/web", "lies, a folder", "work/shop/web"),
            ("work/shop/note", "lies, a file", "work/shop/note"),
            ("work/moved", "lies, a folder", "far/shop"),
            ("work/moved/web", "lies, a folder", "far/shop/web"),
            ("work/moved/up/note", "lies, a file", "work/shop/note"),
            ("work/twice", "lies, a folder", "work/shop/web"),
            // Not there: by its own name, and in the text of a link, also of one behind another.
            ("work/shop/gone/web", "nothing, led false", "work/shop/gone"),
            ("work/moved/gone", "nothing, led false", "far/shop/gone"),
            ("work/lost", "nothing, led true", "far/gone"),
            ("work/lost/web", "nothing, led true", "far/gone"),
            ("work/behind", "nothing, led true", "far/gone"),
            ("work/nested", "nothing, led true", "far/shop/gone"),
            ("work/round", "unknown, Other", "work/round"),
            ("work/sick", "unknown, TimedOut", "far/sick"),
            ("", "lies, not asked", ""),
        ] {
            let (told, ended) = told(&end(&files, &at(path)));
            assert_eq!((told.as_str(), ended), (is, at(ends)), "{path}");
        }
        let (told, _) = told(&end(&files, Path::new("shop")));
        assert_eq!(told, "unknown, InvalidInput");
    }

    /// The text of a link is told before anything behind it is asked, and nothing is where the caller stops.
    #[test]
    fn a_caller_says_of_each_link_before_anything_behind_it_is_asked() {
        let files = disk(&[
            ("work/web", to("far/one")),
            ("far/one", by("two")),
            ("far/two/in", Is::Folder),
        ]);
        let mut met = Vec::new();
        let ended = walk_to(&files, &at("work/web/in"), &mut |link| {
            let What::Text(text) = link.what else {
                panic!("it is a link: {link:?}")
            };
            assert_eq!(link.link.parent(), Some(link.folder));
            met.push((link.link.to_owned(), text.to_owned(), files.asked()));
            Says::Follow
        });
        assert_eq!(told(&ended).1, at("far/two/in"));
        let first = vec![at("work"), at("work/web")];
        let second = [first.clone(), vec![at("far"), at("far/one")]].concat();
        let expected = [
            (at("work/web"), at("far/one"), first.clone()),
            (at("far/one"), PathBuf::from("two"), second.clone()),
        ];
        assert_eq!(met, expected);

        for (say, is) in [(true, "stopped"), (false, "unknown, WouldBlock")] {
            let files = disk(&[("work/web", to("far/one")), ("far/one/in", Is::Folder)]);
            let ended = walk_to(&files, &at("work/web/in"), &mut |_| match say {
                true => Says::Stop,
                false => Says::Unknown(io::ErrorKind::WouldBlock.into()),
            });
            assert_eq!(told(&ended), (is.to_owned(), at("work/web")));
            assert_eq!(files.asked(), first);
        }
    }

    /// Where the way to a checkout ends, in words.
    fn reached(files: &Played, path: &str, person: Option<&str>) -> String {
        in_words(&Whose::of(person.map(at)).checkout_at(files, &at(path)))
    }

    fn in_words(reached: &Reached) -> String {
        match reached {
            Reached::At(there) => format!("at {}", from_the_root(there)),
            Reached::Linked(LinkOf { link, repository }) => {
                assert!(link.starts_with(repository), "{link:?}, {repository:?}");
                format!("linked {}", from_the_root(link))
            }
            Reached::Nothing => "nothing".to_owned(),
            Reached::Unknown(error) => format!("unknown, {:?}", error.kind()),
        }
    }

    /// A path of the played disk as [`at`] takes it.
    fn from_the_root(path: &Path) -> String {
        let names = path.components().filter_map(|step| match step {
            Component::Normal(name) => Some(name.to_string_lossy()),
            _ => None,
        });
        names.collect::<Vec<_>>().join("/")
    }

    #[test]
    fn a_link_is_of_a_repository_where_a_version_control_keeps_its_folder() {
        let link = ("work/shop/apps/web", to("far/web"));
        let there = ("far/web", Is::Folder);
        for mark in [".git", ".hg", ".jj", ".svn"] {
            for (kept, is) in [
                (format!("work/shop/apps/{mark}"), Is::Folder),
                (format!("work/shop/{mark}"), Is::File),
                (format!("work/{mark}"), Is::Folder),
                (format!("work/shop/{mark}"), to("far/kept")),
            ] {
                let files = disk(&[link.clone(), there.clone(), (&kept, is)]);
                assert_eq!(
                    reached(&files, "work/shop/apps/web", None),
                    "linked work/shop/apps/web",
                    "{kept}"
                );
                assert!(!files.asked().iter().any(|path| path.starts_with(at("far"))));
            }
        }
        // Neither beside the folder of the link, nor in what it leads to, nor for a project file.
        for beside in [
            "work/shop/apps/one/.git",
            "work/other/.git",
            "far/.git",
            "work/shop/.hive/project.toml",
        ] {
            let files = disk(&[link.clone(), there.clone(), (beside, Is::Folder)]);
            assert_eq!(reached(&files, "work/shop/apps/web", None), "at far/web");
        }
    }

    /// A link of the person leads into a repository, in which another link is on the way.
    #[test]
    fn a_link_of_a_repository_is_seen_behind_one_of_the_person() {
        let files = disk(&[
            ("work", to("far/work")),
            ("far/work/shop/.git", Is::Folder),
            ("far/work/shop/web", to("else/web")),
            ("else/web", Is::Folder),
        ]);
        assert_eq!(
            reached(&files, "work/shop/web", None),
            "linked far/work/shop/web"
        );
        assert!(
            !files
                .asked()
                .iter()
                .any(|path| path.starts_with(at("else")))
        );
    }

    #[test]
    fn the_folder_of_the_person_is_no_repository_and_one_below_or_above_it_is() {
        let of = |kept: &str| {
            disk(&[
                ("home/me/src", to("far/src")),
                ("home/me/shop/web", to("far/web")),
                ("far/src/app", Is::Folder),
                ("far/web", Is::Folder),
                (kept, Is::Folder),
            ])
        };
        let files = of("home/me/.git");
        for (path, person, ends) in [
            ("home/me/src/app", Some("home/me"), "at far/src/app"),
            ("home/me/shop/web", Some("home/me"), "at far/web"),
            ("home/me/src/app", Some("home/other"), "linked home/me/src"),
            ("home/me/src/app", None, "linked home/me/src"),
        ] {
            assert_eq!(reached(&files, path, person), ends, "{path}, {person:?}");
        }
        for (kept, path, ends) in [
            (
                "home/me/shop/.git",
                "home/me/shop/web",
                "linked home/me/shop/web",
            ),
            ("home/me/shop/.git", "home/me/src/app", "at far/src/app"),
            ("home/.git", "home/me/src/app", "linked home/me/src"),
        ] {
            assert_eq!(reached(&of(kept), path, Some("home/me")), ends, "{kept}");
        }
        // The person's own, and one above it as well.
        let mut both = of("home/me/.git");
        both.stands.insert(at("home/.git"), Is::Folder);
        let ends = reached(&both, "home/me/src/app", Some("home/me"));
        assert_eq!(ends, "linked home/me/src");
        let keeper = Whose::of(Some(at("home/me"))).keeper(&both, &at("home/me/shop"));
        assert_eq!(keeper.ok(), Some(Some(at("home"))));
    }

    /// The person is the one that is known, and else the folder above a home of the default name is theirs.
    /// Above another home nobody knows one.
    #[test]
    fn the_person_of_a_home_is_known_or_has_the_folder_above_the_default_one() {
        for (home, known, person) in [
            ("home/me/.hive", None, Some("home/me")),
            ("work/state", None, None),
            ("home/me/.hive", Some("home/them"), Some("home/them")),
            ("work/state", Some("home/me"), Some("home/me")),
        ] {
            let whose = Whose::at_home(&at(home), known.map(at));
            assert_eq!(whose.person, person.map(at), "{home}, {known:?}");
        }
    }

    /// Whether a repository is the person's own goes by two canonical paths. Where one of them gives no answer
    /// nobody knows whose the link is, also where it is refused: a mark is there.
    #[test]
    fn a_repository_of_which_nobody_knows_whose_it_is_is_told_so() {
        let refused = ("home/me/src", Is::Fails(io::ErrorKind::PermissionDenied));
        for link in [("home/me/src", to("far/src")), refused] {
            let mut files = disk(&[
                link,
                ("home/me/.git", Is::Folder),
                ("home/me/src/app", Is::Folder),
                ("home/top/.git", Is::Folder),
                ("home/top/src", to("far/src")),
                ("far/src/app", Is::Folder),
            ]);
            for (kind, says) in [
                (io::ErrorKind::TimedOut, "unknown, TimedOut"),
                (io::ErrorKind::PermissionDenied, "unknown, Other"),
            ] {
                files.unresolved = BTreeMap::from([(at("home/me"), kind)]);
                // As the folder of the person, and as the one that holds the mark.
                let is = reached(&files, "home/me/src/app", Some("home/me"));
                assert_eq!(is, says, "{kind:?}");
                let is = reached(&files, "home/me/src/app", Some("home/top"));
                assert_eq!(is, says, "{kind:?}");
                assert!(!files.asked().iter().any(|path| path.starts_with(at("far"))));
            }
            // A folder that is not there is nobody's.
            files.unresolved = BTreeMap::from([(at("home/gone"), io::ErrorKind::NotFound)]);
            let is = reached(&files, "home/top/src/app", Some("home/gone"));
            assert_eq!(is, "linked home/top/src");
        }
    }

    /// On a share a person may go through a folder that they may not look at.
    #[test]
    fn a_folder_that_nobody_may_look_at_passes_where_no_repository_keeps_it() {
        let refused = || Is::Fails(io::ErrorKind::PermissionDenied);
        let web = [("share/teams/ours/web", Is::Folder)];
        for (stands, ends) in [
            (vec![("share/teams", refused())], "at share/teams/ours/web"),
            // Two of them, and what is in the first is refused too.
            (
                vec![
                    ("share/teams", refused()),
                    ("share/teams/.git", refused()),
                    ("share/teams/ours", refused()),
                ],
                "at share/teams/ours/web",
            ),
            (
                vec![("share/teams", refused()), ("share/.git", Is::Folder)],
                "unknown, PermissionDenied",
            ),
            // The checkout itself, as ever.
            (
                vec![("share/teams/ours/web", refused())],
                "unknown, PermissionDenied",
            ),
            // A link beside marks that nobody may look at.
            (
                vec![
                    ("share/teams/ours", to("far")),
                    ("share/teams/.git", refused()),
                ],
                "unknown, PermissionDenied",
            ),
            // The same with a mark above that is there.
            (
                vec![
                    ("share/teams/ours", to("far")),
                    ("share/teams/.git", refused()),
                    ("share/.git", Is::Folder),
                ],
                "linked share/teams/ours",
            ),
            (
                vec![
                    ("share/teams/ours", refused()),
                    ("share/teams/.git", refused()),
                    ("share/.git", Is::Folder),
                ],
                "unknown, PermissionDenied",
            ),
            // Any other failure is no folder.
            (
                vec![("share/teams", Is::Fails(io::ErrorKind::TimedOut))],
                "unknown, TimedOut",
            ),
        ] {
            let files = disk(&[web.as_slice(), &stands].concat());
            assert_eq!(
                reached(&files, "share/teams/ours/web", None),
                ends,
                "{stands:?}"
            );
        }
        // The way says what it went through, unless it went on elsewhere.
        for (ours, ends) in [
            (Is::Folder, "lies, a folder, through share/teams"),
            (by("theirs"), "lies, a folder, through share/teams"),
            (to("far"), "lies, a folder"),
        ] {
            let files = disk(&[
                ("share/teams", refused()),
                ("share/teams/ours", ours),
                ("share/teams/ours/web", Is::Folder),
                ("share/teams/theirs/web", Is::Folder),
                ("far/web", Is::Folder),
            ]);
            let (told, _) = told(&end(&files, &at("share/teams/ours/web")));
            assert_eq!(told, ends);
        }
        // The first of two is on the way still where a link leads out of the second.
        let files = disk(&[
            ("share/teams", refused()),
            ("share/teams/ours", refused()),
            ("share/teams/ours/web", by("../theirs")),
            ("share/teams/theirs/shop", Is::Folder),
        ]);
        let (told, _) = told(&end(&files, &at("share/teams/ours/web/shop")));
        assert_eq!(told, "lies, a folder, through share/teams");
    }

    /// What the way went through and nobody may look at may be away. A name behind it that is not there is gone
    /// only where that one leads somewhere.
    #[test]
    fn nothing_is_gone_behind_what_is_away() {
        let mut files = disk(&[
            ("share/teams", Is::Fails(io::ErrorKind::PermissionDenied)),
            ("share/plain", Is::Folder),
            ("share/teams/moved", to("far")),
            ("far", Is::Folder),
        ]);
        for (fails, ends) in [
            (None, "nothing"),
            // It is there, or nobody could refuse it.
            (Some(io::ErrorKind::PermissionDenied), "nothing"),
            (Some(io::ErrorKind::NotFound), "unknown, NotConnected"),
            (Some(io::ErrorKind::NotConnected), "unknown, NotConnected"),
        ] {
            files.unresolved = fails
                .map(|fails| (at("share/teams"), fails))
                .into_iter()
                .collect();
            assert_eq!(reached(&files, "share/teams/shop", None), ends, "{fails:?}");
            for elsewhere in ["share/plain/shop", "share/teams/moved/shop"] {
                assert_eq!(reached(&files, elsewhere, None), "nothing", "{fails:?}");
            }
        }
    }

    /// Files that say by which question they were asked.
    #[derive(Default)]
    struct Asked(Mutex<Vec<&'static str>>);

    impl Asked {
        fn by<T>(&self, question: &'static str) -> io::Result<T> {
            let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            asked.push(question);
            Err(io::ErrorKind::Other.into())
        }
    }

    impl Files for Asked {
        fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
            self.by("items")
        }

        fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
            self.by("stamp")
        }

        fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
            self.by("read")
        }

        fn canonical(&self, _: &Path) -> io::Result<PathBuf> {
            self.by("canonical")
        }

        fn entries(&self, _: &Path) -> io::Result<Vec<Item>> {
            self.by("entries")
        }

        fn standing(&self, _: &Path) -> io::Result<Standing> {
            self.by("standing")
        }

        fn read_here(&self, _: &Path) -> io::Result<Vec<u8>> {
            self.by("read_here")
        }
    }

    /// The ways of a scan hand each question on as it is: one that stood in for another would follow a link
    /// that this one does not.
    #[test]
    fn the_ways_of_a_scan_hand_each_question_on() {
        let (files, path) = (Asked::default(), at("work"));
        let ways = Ways::new(&files);
        let failed = [
            ways.items(&path).is_err(),
            ways.stamp(&path).is_err(),
            ways.read(&path).is_err(),
            ways.canonical(&path).is_err(),
            ways.entries(&path).is_err(),
            ways.standing(&path).is_err(),
            ways.read_here(&path).is_err(),
        ];
        assert_eq!(failed, [true; 7]);
        let asked = files.0.lock().unwrap_or_else(PoisonError::into_inner);
        let each = [
            "items",
            "stamp",
            "read",
            "canonical",
            "entries",
            "standing",
            "read_here",
        ];
        assert_eq!(*asked, each);
    }

    /// A scan asks for the folders above its checkouts once, for the marks in them too, and for what is no
    /// folder each time.
    #[test]
    fn the_ways_of_one_scan_ask_for_each_folder_once() {
        let files = disk(&[
            ("work/shop/web", Is::Folder),
            ("work/shop/api", Is::Folder),
            ("work/link", to("work/shop")),
            ("work/.hg", Is::File),
        ]);
        let ways = Ways::new(&files);
        let whose = Whose::of(Some(at("work")));
        for path in ["work/shop/web", "work/shop/api", "work/link", "work/link"] {
            let reached = whose.checkout_at(&ways, &at(path));
            assert!(matches!(reached, Reached::At(_)), "{path}: {reached:?}");
        }
        let times = |path: &str| files.asked().iter().filter(|one| **one == at(path)).count();
        for (path, asked) in [
            ("work", 1),
            ("work/shop", 1),
            ("work/link", 2),
            ("work/.git", 1),
            ("work/.hg", 1),
            (".git", 1),
        ] {
            assert_eq!(times(path), asked, "{path}");
        }
        // The folder of the person, which holds a mark.
        let resolved = files
            .resolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert_eq!(resolved.iter().filter(|one| **one == at("work")).count(), 1);
    }

    #[test]
    fn what_is_not_there_is_told_apart_from_what_nobody_knows() {
        let files = disk(&[
            ("work/shop", Is::Folder),
            ("work/away", to("mnt/drive/shop")),
            ("mnt/other", Is::Folder),
        ]);
        assert_eq!(reached(&files, "work/shop/web", None), "nothing");
        assert_eq!(reached(&files, "work/away", None), "unknown, NotConnected");
        // A path that is not written whole, by the system.
        let beside = Whose::default().checkout_at(&Disk, Path::new("no-folder-of-a-test"));
        assert!(matches!(beside, Reached::Nothing), "{beside:?}");
    }

    /// The forms in which Windows writes a path, and what it reads in them.
    #[cfg(windows)]
    #[test]
    fn a_path_is_walked_by_the_names_that_windows_reads() {
        let mut files = disk(&[
            ("work/shop/web", Is::Folder),
            ("work/dotted.", Is::Folder),
            ("work/junction", link(r"\??\C:\work\shop")),
            ("work/rooted", link(r"\work\shop")),
            ("work/volume", link(&format!(r"\??\{VOLUME}\"))),
            ("work/volume/web", Is::Folder),
            ("work/below", link(&format!(r"\\?\{VOLUME}\shop"))),
            ("work/below/web", Is::Folder),
            ("work/named", link(r"\\?\GLOBALROOT\")),
            ("work/named/web", Is::Folder),
            ("work/device", link(r"\\.\pipe\x")),
            ("work/device/web", Is::Folder),
        ]);
        for (path, is) in [
            (r"\\server\share\web", Is::Folder),
            (r"D:\work\rooted", link(r"\work\shop")),
            (r"D:\work", Is::Folder),
            (r"D:\work\shop", Is::Folder),
            (r"D:\work\shop\web", Is::Folder),
        ] {
            files.stands.insert(path.into(), is);
        }
        // Both forms name one place.
        let plain = files.stands.clone().into_iter().filter_map(|(path, is)| {
            let path = path.to_str()?.strip_prefix(r"\\?\")?.to_owned();
            Some((PathBuf::from(path), is))
        });
        files.stands.extend(plain);
        for (path, is, ends) in [
            (r"\\?\C:\work\shop\web", "", r"\\?\C:\work\shop\web"),
            (r"C:\work\shop\web", "", r"C:\work\shop\web"),
            (r"C:\work\.\gone\..\shop\web", "", r"C:\work\shop\web"),
            (r"\\?\C:\work\dotted.", "", r"\\?\C:\work\dotted."),
            (r"C:\work\junction\web", "", r"\\?\C:\work\shop\web"),
            (r"C:\work\rooted\web", "", r"C:\work\shop\web"),
            (r"D:\work\rooted\web", "", r"D:\work\shop\web"),
            (r"C:\work\volume\web", "", r"C:\work\volume\web"),
            (
                r"C:\work\device\web",
                ", through work/device",
                r"C:\work\device\web",
            ),
            (r"\\server\share\web", "", r"\\server\share\web"),
        ] {
            let (told, ended) = told(&end(&files, Path::new(path)));
            assert_eq!(
                (told, ended),
                (format!("lies, a folder{is}"), ends.into()),
                "{path}"
            );
        }
        // A volume that is mounted in a folder of a repository is no link of it. One to a folder of a volume
        // is, and one to a name that is no volume.
        files.stands.insert(at("work/.git"), Is::Folder);
        for (path, ends) in [
            ("work/volume/web", "at work/volume/web"),
            ("work/below/web", "linked work/below"),
            ("work/named/web", "linked work/named"),
            ("work/device/web", "linked work/device"),
        ] {
            assert_eq!(reached(&files, path, None), ends);
        }
        // A volume that is away has not lost what lay on it.
        assert_eq!(reached(&files, "work/volume/gone", None), "nothing");
        files.unresolved = BTreeMap::from([(at("work/volume"), io::ErrorKind::NotConnected)]);
        let ends = reached(&files, "work/volume/gone", None);
        assert_eq!(ends, "unknown, NotConnected");
        // Of a device nobody knows, and nothing is asked of it.
        let asked = files.asked().len();
        for device in [r"\\.\pipe\x", &format!(r"\\?\{VOLUME}\shop")] {
            let reached = Whose::default().checkout_at(&files, Path::new(device));
            assert_eq!(in_words(&reached), "unknown, InvalidInput", "{device}");
        }
        assert_eq!(files.asked().len(), asked);
        // A drive that is away has not lost what lay on it.
        let (is, _) = told(&end(&files, Path::new(r"Q:\work\shop")));
        assert_eq!(is, "unknown, NotConnected");
    }

    /// The name of a volume that no node has.
    #[cfg(windows)]
    const VOLUME: &str = "Volume{00000000-0000-0000-0000-000000000000}";

    #[cfg(windows)]
    fn link(text: &str) -> Is {
        Is::Link(PathBuf::from(text))
    }

    /// A disk on which this stands on the share of another machine, below the share.
    #[cfg(windows)]
    fn on_a_share(share: &str, stands: &[(&str, Is)]) -> Played {
        let stands = stands.iter().map(|(path, is)| {
            let names = path.split('/').filter(|name| !name.is_empty());
            let path = names.fold(PathBuf::from(share), |at, name| at.join(name));
            (path, is.clone())
        });
        Played {
            stands: stands.collect(),
            ..Played::default()
        }
    }

    /// Below a distribution of WSL a link does not read, so that each such name passes where no repository
    /// keeps its folder. A name of any other share that gives no answer does not.
    #[cfg(windows)]
    #[test]
    fn a_name_that_gives_no_answer_passes_below_a_distribution_of_wsl_alone() {
        let silent = || Is::Fails(io::ErrorKind::Other);
        for (share, passes) in [
            (r"\\?\UNC\wsl.localhost\one\", true),
            (r"\\WSL$\one\", true),
            (r"\\?\UNC\server\share\", false),
        ] {
            let mut files = on_a_share(
                share,
                &[
                    ("home", Is::Folder),
                    ("home/src", silent()),
                    ("home/src/web", Is::Folder),
                    ("home/web", silent()),
                ],
            );
            let share = Path::new(share);
            let paths = [r"home\src\web", r"home\web"].map(|path| share.join(path));
            for path in &paths {
                let reached = Whose::default().checkout_at(&files, path);
                match passes {
                    true => assert!(matches!(&reached, Reached::At(at) if at == path)),
                    false => assert_eq!(in_words(&reached), "unknown, Other"),
                }
            }
            let ends = told(&end(&files, &paths[0])).0;
            let is = if passes {
                "lies, a folder, through home/src"
            } else {
                "unknown, Other"
            };
            assert_eq!(ends, is);
            files.stands.insert(share.join(r"home\.git"), Is::Folder);
            for path in &paths {
                let reached = Whose::default().checkout_at(&files, path);
                assert_eq!(in_words(&reached), "unknown, Other");
            }
        }
    }

    /// The system alone knows where a link on a share leads, since the server goes through a junction by its
    /// own drives and a setting of this node says whether a symbolic link there is followed. So nothing is
    /// asked at the place of that name that this node has, or at another machine. One of a repository is
    /// followed nowhere there either.
    #[cfg(windows)]
    #[test]
    fn a_link_on_a_share_is_followed_by_the_system_alone() {
        for (share, text) in [
            // As a junction holds it, and as a symbolic link does.
            (r"\\?\UNC\server\share\", r"\??\C:\work\shop"),
            (r"\\server\share\", r"C:\work\shop"),
            (r"\\?\UNC\server\share\", r"\\?\UNC\other\share\shop"),
            (r"\\server\share\", r"\\other\share\shop"),
            (r"\\server\share\", r"\dev\else"),
        ] {
            let mut files = on_a_share(
                share,
                &[
                    ("dev", Is::Folder),
                    ("dev/shop", link(text)),
                    ("dev/shop/web", Is::Folder),
                    ("dev/else/web", Is::Folder),
                    ("dev/near", by("shop/web")),
                ],
            );
            for there in [r"C:\work\shop\web", r"\\other\share\shop\web"] {
                files.stands.insert(there.into(), Is::Folder);
            }
            let share = Path::new(share);
            // A text that begins at the folder of the link is walked, there as well.
            for path in [r"dev\shop\web", r"dev\near"] {
                let (is, ended) = told(&end(&files, &share.join(path)));
                assert_eq!(is, "lies, a folder, through dev/shop", "{text}");
                assert_eq!(ended, share.join(r"dev\shop\web"), "{text}");
                let reached = Whose::default().checkout_at(&files, &share.join(path));
                assert_eq!(in_words(&reached), "at dev/shop/web", "{text}");
            }
            // It leads nowhere, as to a drive of the server that is away.
            let away = BTreeMap::from([(share.join(r"dev\shop"), io::ErrorKind::NotConnected)]);
            let gone = share.join(r"dev\shop\gone");
            for (unresolved, says) in [
                (BTreeMap::new(), "nothing"),
                (away, "unknown, NotConnected"),
            ] {
                files.unresolved = unresolved;
                let reached = Whose::default().checkout_at(&files, &gone);
                assert_eq!(in_words(&reached), says, "{text}");
            }
            files.unresolved = BTreeMap::new();
            // The system refuses to follow it.
            let mut refused = Played::default();
            refused.stands.extend(files.stands.clone());
            let behind = share.join(r"dev\shop\web");
            refused
                .stands
                .insert(behind.clone(), Is::Fails(io::ErrorKind::Other));
            let reached = Whose::default().checkout_at(&refused, &behind);
            assert_eq!(in_words(&reached), "unknown, Other", "{text}");
            files.stands.insert(share.join(".git"), Is::Folder);
            let before = files.asked().len();
            let reached = Whose::default().checkout_at(&files, &behind);
            assert_eq!(in_words(&reached), "linked dev/shop", "{text}");
            assert!(!files.asked()[before..].contains(&behind), "{text}");
            for asked in files.asked() {
                assert!(asked.starts_with(share), "{text}: {}", asked.display());
            }
        }
    }
}
