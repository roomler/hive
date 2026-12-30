//! What stands at the folders of the projects, as the standing rules that answer ask it: where a
//! folder resolves to, the git repository of which it lies in a checkout, and the nearest folder that
//! declares a project (`hive_orch::inbox::confirm::place`).
//!
//! A session can write in its own folder, so nothing here goes by one file of that folder alone:
//!
//! - **A worktree counts only where both links agree.** Its file `.git` names the folder that git
//!   keeps of it in the repository, and that folder names the file back. A session that writes the
//!   first link into a folder of its own does not write the second. A module of git has no second
//!   link, so it is no worktree. The ingest reads the first link alone, which is enough to show a
//!   session beside its repository and not to answer for the person
//!   (`hive_store::ingest::places::Resolution::repository`).
//! - **To ask, the first link alone is enough.** So each `.git` on the way up is told with what it says
//!   itself, whatever the repository says back ([`gits`]).
//! - **No path and no link leads the daemon to another machine.** What a link of git names is judged by
//!   its text first ([`hive_core::place::reach`]). Then each folder is asked for one name at a time, and a link
//!   on the way is read as one more path and never followed ([`Resolve::resolve_named`]), so the folder to
//!   which one leads elsewhere is asked for by nobody and counts as one that does not stand. A file of git
//!   that is a link is not read, and a `.hive` that is one counts as a project file that is there.
//! - **A project file that is there and that the registry does not hold as it loads** makes its
//!   folder one of no project, whatever stands above it.
//!
//! What cannot be read is told as nothing, and the person is asked.
//!
//! The answers of the rules are written by the writer of the log, which asks no disk. So a reader looks at the folder, at all
//! that stands above it, and at what git names there ([`OfAPlace`]), and the writer asks what that one met (`inbox.rs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::place::links::Stands;
use hive_core::place::{Spelling, System};
use hive_orch::inbox::confirm::list::{Checkout, Found, Git, Links, resolved};
use hive_orch::inbox::confirm::place::Where;
use hive_registry::file::Files;
use hive_store::ingest::places::{Resolution, Resolve};

use super::super::disk::{FilesOnDisk, FoldersOnDisk};
use super::super::picture::{Search, Searches};

/// The most bytes that are read of a link of git: a path of the longest that Windows reads, with
/// what stands before it.
const LINK_MOST: usize = 128 * 1024;

/// The files, by which a link of git is read, and the folders.
pub type By<'a> = (&'a dyn Files, &'a dyn Resolve);

/// The disk of this node.
pub const ON_DISK: By<'static> = (&FilesOnDisk, &FoldersOnDisk);

/// The disk of one look at many folders, on which what stands at a path is asked once. Each folder is walked
/// from its root one name at a time, and the thousands that a project file may name share most of that way.
pub struct Once<'a> {
    places: &'a dyn Resolve,
    stood: Mutex<HashMap<String, Stands>>,
}

impl<'a> Once<'a> {
    /// A look at `places` that starts now.
    pub fn new(places: &'a dyn Resolve) -> Self {
        Self {
            places,
            stood: Mutex::default(),
        }
    }
}

impl Resolve for Once<'_> {
    fn system(&self) -> System {
        self.places.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.places.resolve(folder)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        self.places.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> Stands {
        let mut stood = self.stood.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = stood.get(path) {
            return known.clone();
        }
        let stands = self.places.stands(path);
        stood.insert(path.to_owned(), stands.clone());
        stands
    }
}

/// The folder that stands at `path` as the system resolves it, or `None` where none does and where a link
/// on the way leads to another machine. Whoever gives the path judged its text beside the file that names it.
/// From here on it is asked for beside itself alone, so a folder of a share may lead to that share and a
/// folder of this node to none.
///
/// Windows takes a dot and a blank from the end of a name, but for a path that starts with `\\?\`. The
/// spelling of a folder takes that start away before the system is asked, so `\\?\C:\shop.`, a folder
/// beside `C:\shop`, would resolve to that one. No folder is known by such a name.
///
/// A path that does not say where it begins, as `shop/part` or on Windows `C:shop`, would be one below the
/// folder that the daemon was started in. A project file may hold it, and it names no folder.
pub fn real(places: &dyn Resolve, path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    if cfg!(windows) && path.iter().any(ends_in_a_sign_that_goes) {
        return None;
    }
    let folder = Folder::new(path.to_str()?).ok()?;
    let beside = beside_itself(places.system(), path, &folder);
    let resolved = places.resolve_named(&folder, &beside).resolved?;
    Some(PathBuf::from(resolved.as_str()))
}

/// The folder beside which `folder`, whose path is `path`, is asked for as beside itself: the first one on its
/// way that lies on the same machine, as the root of a drive or of a share, `/`, or `/net/` with a machine. Each
/// step of the walk is judged beside it, so a path of thousands of names costs no more for each than a short one.
fn beside_itself(system: System, path: &Path, folder: &Folder) -> Folder {
    let own = Spelling::of(system, folder);
    let above: Vec<&Path> = path.ancestors().collect();
    let first = above.iter().rev().take(4).find_map(|at| {
        let at = Folder::new(at.to_str()?).ok()?;
        own.may_be_asked(&Spelling::of(system, &at)).then_some(at)
    });
    first.unwrap_or_else(|| folder.clone())
}

/// Whether a name of a path ends in a sign that Windows takes away.
fn ends_in_a_sign_that_goes(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    ![".", ".."].contains(&name.as_ref()) && name.ends_with(['.', ' '])
}

/// What stands at `path`, or `None` where no folder does.
pub fn found(by: By<'_>, path: &Path) -> Option<Found> {
    let real = real(by.1, path)?;
    Some(Found {
        real: text_of(&real)?,
        gits: gits(by, &real),
    })
}

/// The git repository of which the resolved `folder` lies in a checkout: the nearest folder at or above
/// it that holds `.git`. That is the checkout which holds the repository, or a worktree where the
/// worktree and the repository name each other. `None` outside of every one, and where one of the links
/// does not read or names something else.
pub fn repository(by: By<'_>, folder: &Path) -> Option<Checkout> {
    let mut above = folder.ancestors();
    checkout_at(by, above.find(|above| is_there(by.1, &above.join(".git")))?)
}

/// Each `.git` that stands in the resolved `folder` or in one above it, the nearest first, by what it says. Each
/// may name a path of thousands of names, so what stands on the way is asked once for all of them.
pub fn gits((files, places): By<'_>, folder: &Path) -> Vec<Git> {
    let places = &Once::new(places);
    let above = folder.ancestors();
    let above = above.filter(|at| is_there(places, &at.join(".git")));
    above.map(|at| git_at((files, places), at)).collect()
}

/// What the `.git` says that stands in the resolved folder `at`: by both sides, by its own side alone, or
/// nothing that anybody can read. What it names is resolved as far as it stands, since the repository may
/// have been moved away, or may have forgotten the worktree, and one on another machine is told as it is
/// written.
fn git_at(by: By<'_>, at: &Path) -> Git {
    let places = by.1;
    if let Some(checkout) = checkout_at(by, at) {
        return Git::Both(checkout);
    }
    let link = at.join(".git");
    let names = real(places, &link).or_else(|| {
        let text = line(by, &link)?;
        let text = text.strip_prefix("gitdir: ")?;
        let named = named(at, text);
        let is_asked = named.is_some();
        let names = named.unwrap_or_else(|| at.join(text));
        let found = |path: &Path| {
            let real = is_asked.then(|| real(places, path)).flatten()?;
            let gits = Vec::new();
            Some(Found {
                real: text_of(&real)?,
                gits,
            })
        };
        Some(resolved(&names, &found))
    });
    names.map_or_else(|| Git::None(at.to_owned()), |names| Git::own(at, &names))
}

/// The checkout at the resolved folder `checkout`, where it is one.
fn checkout_at(by: By<'_>, checkout: &Path) -> Option<Checkout> {
    let link = checkout.join(".git");
    match stands(by.1, &link) {
        Stands::Folder => Checkout::whole(checkout, &real(by.1, &link)?),
        Stands::File => worktree(by, checkout, &link),
        Stands::Nothing | Stands::Link(_) | Stands::Other => None,
    }
}

/// The worktree `checkout`, whose file `link` names the folder that git keeps of it in the repository,
/// where that folder names the file back.
fn worktree(by: By<'_>, checkout: &Path, link: &Path) -> Option<Checkout> {
    let places = by.1;
    let names = named(checkout, line(by, link)?.strip_prefix("gitdir: ")?)?;
    let names = real(places, &names)?;
    let common = named(&names, &line(by, &names.join("commondir"))?)?;
    let common = real(places, &common)?;
    // The file itself is not resolved: a link in its place would name another one.
    let back = named(&names, &line(by, &names.join("gitdir"))?)?;
    let names_back = real(places, back.parent()?)?.join(back.file_name()?);
    let links = Links {
        names: &names,
        common: &common,
        names_back: &names_back,
    };
    Checkout::worktree(checkout, links)
}

/// The path that a link of git in the resolved folder `beside` names with `text`, or `None` where it names none
/// or one on another machine, for which the disk is not asked ([`hive_core::place::reach`]).
fn named(beside: &Path, text: &str) -> Option<PathBuf> {
    let beside = Spelling::of(System::here(), &Folder::new(beside.to_str()?).ok()?);
    let named = beside.from_here(text)?;
    named
        .may_be_asked(&beside)
        .then(|| PathBuf::from(named.text()))
}

/// The folders of the projects of one snapshot, each as the system resolves it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Folders {
    /// The project to which the files that load put each folder that they declare.
    pub filed: BTreeMap<PathBuf, ProjectId>,
    /// Each folder whose own project file loads.
    pub own: BTreeSet<PathBuf>,
    /// Every folder that a project file names or named last, also one that does not load any more or
    /// whose project the tree leaves out.
    pub named: BTreeSet<PathBuf>,
}

impl Folders {
    /// Where a session asks that works in `folder`, as the disk says it now, or `None` where no folder
    /// stands there.
    pub fn place(&self, by: By<'_>, folder: &Path) -> Option<Where> {
        Some(self.at(by, real(by.1, folder)?))
    }

    /// As [`Folders::place`], and for a folder that is gone where a session would ask if somebody made it
    /// again, with nothing in it: below the nearest folder above it that stands. A session can take a folder
    /// away and make it again, so what the person is told of one does not go by whether it stands as they look.
    pub fn place_once_made(&self, by: By<'_>, folder: &Path) -> Option<Where> {
        let mut above = folder.ancestors();
        let (above, stands) = above.find_map(|at| Some((at, real(by.1, at)?)))?;
        let below = folder.strip_prefix(above).ok()?;
        let folder = (below.iter()).fold(stands, |at, name| at.join(name));
        Some(self.at(by, folder))
    }

    /// Where a session asks that works in the resolved `folder`.
    fn at(&self, by: By<'_>, folder: PathBuf) -> Where {
        let declares = self.declares(by.1, &folder);
        Where {
            declares: declares.map(|(at, project)| (at.to_owned(), project)),
            gits: gits(by, &folder),
            folder,
        }
    }

    /// The nearest folder at or above the resolved `folder` that a project file declares, with the
    /// project to which the files put it. `None` where that one's file does not load or the tree leaves
    /// its project out: it is no folder of the project around it.
    pub fn declares<'a>(
        &self,
        places: &dyn Resolve,
        folder: &'a Path,
    ) -> Option<(&'a Path, ProjectId)> {
        for above in folder.ancestors() {
            let own = declares_itself(places, above);
            if own && !self.own.contains(above) {
                return None;
            }
            match self.filed.get(above) {
                Some(project) => return Some((above, *project)),
                None if own || self.named.contains(above) => return None,
                None => {}
            }
        }
        None
    }
}

/// Whether the resolved `folder` may hold a project file of its own. Nobody asks where a `.hive` leads that is
/// a link, so a file may stand there.
pub fn declares_itself(places: &dyn Resolve, folder: &Path) -> bool {
    let hive = folder.join(".hive");
    match stands(places, &hive) {
        Stands::Nothing | Stands::File => false,
        Stands::Folder => is_there(places, &hive.join("project.toml")),
        Stands::Link(_) | Stands::Other => true,
    }
}

/// What stands at `path`, whose folder is resolved, asked of the path itself: a link is told as one.
///
/// The way up from a folder of a share leads through the one in which the system mounts each machine by its
/// name, as `/net`. Every name in it is a machine, also `.git`, so nobody asks for it, and nothing stands there.
fn stands(places: &dyn Resolve, path: &Path) -> Stands {
    let spelled = |path: &Path| {
        let folder = Folder::new(path.to_str()?).ok()?;
        Some(Spelling::of(places.system(), &folder))
    };
    let (Some(at), Some(beside)) = (spelled(path), path.parent().and_then(spelled)) else {
        return Stands::Other;
    };
    if !at.may_be_asked(&beside) {
        let is_among_the_machines = beside.may_be_asked(&beside);
        return if is_among_the_machines {
            Stands::Nothing
        } else {
            Stands::Other
        };
    }
    path.to_str()
        .map_or(Stands::Other, |path| places.stands(path))
}

/// Whether anything stands at `path`, or may stand there where the system does not say.
fn is_there(places: &dyn Resolve, path: &Path) -> bool {
    stands(places, path) != Stands::Nothing
}

/// The one line of a link of git, without its end. Whoever writes in a repository can put a link in the place
/// of the file, which could lead anywhere, so only a file is opened. They can put a FIFO there as well, whose
/// open waits for a writer. So the files are asked for it by its own name, which is not followed and not waited for
/// ([`Files::read_here`]).
fn line((files, places): By<'_>, file: &Path) -> Option<String> {
    if stands(places, file) != Stands::File {
        return None;
    }
    let text = files.read_here(file).ok()?;
    let text = String::from_utf8(text)
        .ok()
        .filter(|text| text.len() <= LINK_MOST)?;
    let line = text.strip_suffix('\n').unwrap_or(&text);
    let line = line.strip_suffix('\r').unwrap_or(line);
    (!line.contains(['\n', '\r', '\0'])).then(|| line.to_owned())
}

/// The search for what stands at a folder and above it, for whoever asks where a session asks that works there
/// ([`Folders::place`]), or what stands at a folder that the person confirmed ([`found`]). It asks for all that either may ask,
/// whatever the files declare as it is made: they may declare something else once somebody asks.
pub struct OfAPlace;

impl Searches for OfAPlace {
    fn search(&self, of: &Search, files: &dyn Files, places: &dyn Resolve) {
        let Some(folder) = real(places, Path::new(of.folder().as_str())) else {
            return;
        };
        for above in folder.ancestors() {
            declares_itself(places, above);
        }
        gits((files, places), &folder);
    }
}

fn text_of(path: &Path) -> Option<String> {
    path.to_str().map(str::to_owned)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::slice::from_ref;

    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use hive_store::ingest::places::Disk;
    use hive_store::ingest::places::disk::canonical;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// A folder of the test, as the system resolves it, with a checkout `shop` that holds its
    /// repository and the worktree `one` of it.
    struct Work {
        _home: Home,
        at: PathBuf,
    }

    impl Work {
        fn new(name: &str) -> Self {
            let home = Home::new(name).expect("a home of the test");
            let at = real(&Disk, home.folder()).expect("a folder of the test");
            let work = Self { _home: home, at };
            work.folder("shop/.git/worktrees/one");
            work.folder("shop/src");
            work.linked("one", "one");
            work
        }

        fn path(&self, path: &str) -> PathBuf {
            path.split('/')
                .fold(self.at.clone(), |at, name| at.join(name))
        }

        fn folder(&self, path: &str) -> PathBuf {
            let path = self.path(path);
            std::fs::create_dir_all(&path).expect("a folder of the test");
            path
        }

        fn file(&self, path: &str, text: &str) {
            let path = self.path(path);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
            std::fs::write(path, text).expect("a file of the test");
        }

        /// Writes both links of the worktree `folder`, which the repository of `shop` keeps as
        /// `name`.
        fn linked(&self, folder: &str, name: &str) {
            let kept = self.folder(&format!("shop/.git/worktrees/{name}"));
            let link = format!("gitdir: {}\n", kept.display());
            self.file(&format!("{folder}/.git"), &link);
            self.file(&format!("shop/.git/worktrees/{name}/commondir"), "../..\n");
            let back = self.path(folder).join(".git");
            let back = format!("{}\n", back.display());
            self.file(&format!("shop/.git/worktrees/{name}/gitdir"), &back);
        }

        /// The common folder of the repository of `path` and its checkout.
        fn repository(&self, path: &str) -> Option<(PathBuf, PathBuf)> {
            let found = repository(ON_DISK, &self.path(path))?;
            Some((
                found.of().common.clone().into(),
                found.of().checkout.clone().into(),
            ))
        }

        fn of(&self, checkout: &str) -> Option<(PathBuf, PathBuf)> {
            Some((self.path("shop/.git"), self.path(checkout)))
        }
    }

    /// Makes `link` a link to the folder `folder`: on Windows a junction, which needs no right that an
    /// account may lack.
    pub(crate) fn link(folder: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(folder, link).expect("a link of the test");
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written again from its
            // parts, with the separator of the system alone.
            let link: PathBuf = link.components().collect();
            let folder: PathBuf = folder.components().collect();
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(folder)
                .output()
                .expect("cmd runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    /// The disk of the test, which writes down all that it is asked. It asks the system for nothing on another
    /// machine and for nothing behind a link that leads to one, so that no test contacts one.
    #[derive(Default)]
    pub(crate) struct Watched {
        /// The folders for which it was asked, through every link on their way.
        folders: Mutex<Vec<String>>,
        /// The paths of which it was asked what stands there.
        paths: Mutex<Vec<String>>,
        /// The links that it says stand on the disk and that do not: the path of each, with what it names.
        away: Vec<(PathBuf, String)>,
    }

    /// What a link of a test names that leads to another machine. No link of the disk holds it.
    #[cfg(windows)]
    pub(crate) const AWAY: &str = r"\\server.invalid\share";
    #[cfg(unix)]
    pub(crate) const AWAY: &str = "/net/server.invalid/share";

    /// The folder in which an automounter mounts each machine by its name. The disk of a test says that it stands,
    /// as it does where one runs: a walk ends at a folder that is not there, and would never come to the machine.
    const MACHINES: &str = "/net";

    impl Watched {
        /// A disk on which each of `links` stands as a link to another machine ([`AWAY`]).
        pub(crate) fn with_links_away(links: &[PathBuf]) -> Self {
            let away = links.iter().map(|link| (link.clone(), AWAY.to_owned()));
            Self {
                away: away.collect(),
                ..Self::default()
            }
        }

        /// The folders for which it was asked since the last time.
        pub(crate) fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.folders.lock().expect("no test failed"))
        }

        /// The paths of which it was asked what stands there since the last time.
        pub(crate) fn looked_at(&self) -> Vec<String> {
            std::mem::take(&mut self.paths.lock().expect("no test failed"))
        }

        /// All that it was asked since the last time: for a folder, and what stands at a path.
        pub(crate) fn all_asked(&self) -> Vec<String> {
            [self.asked(), self.looked_at()].concat()
        }

        /// What it was asked since the last time that leads to another machine: a path that names one, and one
        /// behind a link that does. The link itself may be asked what it is, and not for its folder.
        pub(crate) fn asked_elsewhere(&self) -> Vec<String> {
            let folders = self.asked().into_iter().filter(|path| self.is_away(path));
            let folders: Vec<String> = folders.collect();
            let is_a_link = |path: &String| self.link_at(path).is_some();
            let mut paths = self.looked_at();
            paths.retain(|path| self.is_away(path) && !is_a_link(path));
            [folders, paths].concat()
        }

        /// The text of the link away that stands at `path`.
        fn link_at(&self, path: &str) -> Option<&String> {
            let mut away = self.away.iter();
            let (_, text) = away.find(|(link, _)| link.as_path() == Path::new(path))?;
            Some(text)
        }

        /// Whether the system would leave this node on the way to `path`.
        fn is_away(&self, path: &str) -> bool {
            let spelled =
                |path: &str| Spelling::of(System::here(), &Folder::new(path).expect("a path"));
            let node = std::env::temp_dir();
            let is_here = spelled(path).may_be_asked(&spelled(node.to_str().expect("a text")));
            let behind = |(link, _): &(PathBuf, String)| Path::new(path).starts_with(link);
            !is_here || self.away.iter().any(behind)
        }
    }

    impl Resolve for Watched {
        fn system(&self) -> System {
            System::here()
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            let mut asked = self.folders.lock().expect("no test failed");
            asked.push(folder.as_str().to_owned());
            let resolved = (!self.is_away(folder.as_str()))
                .then(|| canonical(Path::new(folder.as_str())))
                .flatten();
            let resolved = resolved.and_then(|real| Folder::new(text_of(&real)?).ok());
            Resolution {
                resolved,
                ..Resolution::default()
            }
        }

        fn stands(&self, path: &str) -> Stands {
            let mut paths = self.paths.lock().expect("no test failed");
            paths.push(path.to_owned());
            match self.link_at(path) {
                Some(text) => Stands::Link(text.clone()),
                None if path == MACHINES => Stands::Folder,
                None if self.is_away(path) => Stands::Other,
                None => Disk.stands(path),
            }
        }
    }

    /// A project file or a link of git may name a folder of this node, and a link on the way there may lead to
    /// another machine. The text of the path does not say so, and a system that is asked for it goes there.
    #[test]
    fn nobody_asks_for_a_folder_to_which_a_link_leads_on_another_machine() {
        let work = Work::new("place-link-away");
        let away = work.path("shop/data");
        let watched = Watched::with_links_away(from_ref(&away));
        for path in [away.clone(), away.join("part").join("deep")] {
            assert_eq!(
                found((&FilesOnDisk, &watched), &path),
                None,
                "{}",
                path.display()
            );
            assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
        }
        let shop = work.path("shop");
        assert!(
            found((&FilesOnDisk, &watched), &shop).is_some(),
            "the folder around it"
        );
        // Nor for the folder of a session that works there, which no confirmation covers then.
        let folders = Folders::default();
        assert_eq!(
            folders.place((&FilesOnDisk, &watched), &away.join("part")),
            None
        );
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
        // A link that leads to a folder of this node is followed as before.
        let near = work.path("near");
        link(&shop, &near);
        let near = found((&FilesOnDisk, &watched), &near.join("src")).expect("a folder");
        assert_eq!(Path::new(&near.real), shop.join("src"));
    }

    /// The text of a path says beside which folder each step to it is judged, and the disk is asked for none.
    #[test]
    fn a_folder_is_asked_for_beside_the_first_one_on_its_machine() {
        #[cfg(unix)]
        let cases = [
            ("/work/shop/src", "/"),
            ("/net/server.invalid/share/shop", "/net/server.invalid"),
            // No folder on the way lies where both machines do, so nobody asks for it.
            (
                "/net/server.invalid/../other.invalid/shop",
                "/net/server.invalid/../other.invalid/shop",
            ),
        ];
        #[cfg(windows)]
        let cases = [
            (r"C:\work\shop\src", r"C:\"),
            (
                r"\\server.invalid\share\shop\src",
                r"\\server.invalid\share\",
            ),
        ];
        for (path, beside) in cases {
            let folder = Folder::new(path).expect("a folder");
            let first = beside_itself(System::here(), Path::new(path), &folder);
            assert_eq!(first.as_str(), beside, "{path}");
        }
    }

    /// A session may work on a share that the system mounts by the name of its machine. The daemon looks for a `.git`
    /// and a `.hive` in each folder above, and in the one of the mounts each of these would be a machine.
    #[cfg(unix)]
    #[test]
    fn nobody_asks_for_a_machine_with_the_name_of_a_folder_of_git() {
        let watched = Watched::default();
        let shop = Path::new("/net/server.invalid/share/shop");
        gits((&FilesOnDisk, &watched), shop);
        repository((&FilesOnDisk, &watched), shop);
        Folders::default().declares(&watched, shop);
        let looked = watched.looked_at();
        let has = |path: &str| looked.iter().any(|one| one == path);
        assert!(
            has("/net/server.invalid/share/.git"),
            "the premise: {looked:?}"
        );
        assert!(!has("/net/.git") && !has("/net/.hive"), "{looked:?}");
        assert!(!declares_itself(&watched, Path::new("/net")));
        assert_eq!(gits((&FilesOnDisk, &watched), Path::new("/net")), []);
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
    }

    /// Each link of git in turn names a folder of this node that lies behind a link to another machine.
    #[test]
    fn nobody_follows_a_link_of_git_over_a_link_to_another_machine() {
        let work = Work::new("place-git-away");
        let (one, away) = (work.path("one"), work.path("shop/data"));
        let behind = |path: &str| {
            let names = path.split('/').fold(away.clone(), |at, name| at.join(name));
            names.display().to_string()
        };
        let kept = |file: &str| format!("shop/.git/worktrees/one/{file}");
        let own = Git::own(&one, &work.path("shop/.git"));
        let there = Git::own(&one, &away.join(".git"));
        for (file, text, says) in [
            (
                "one/.git".to_owned(),
                format!("gitdir: {}\n", behind(".git/worktrees/one")),
                there,
            ),
            (
                kept("commondir"),
                format!("{}\n", behind(".git")),
                own.clone(),
            ),
            (kept("gitdir"), format!("{}\n", behind("one/.git")), own),
        ] {
            work.linked("one", "one");
            let watched = Watched::with_links_away(from_ref(&away));
            assert!(
                repository((&FilesOnDisk, &watched), &one).is_some(),
                "the premise"
            );
            work.file(&file, &text);
            assert_eq!(repository((&FilesOnDisk, &watched), &one), None, "{file}");
            assert_eq!(gits((&FilesOnDisk, &watched), &one), [says], "{file}");
            assert_eq!(watched.asked_elsewhere(), Vec::<String>::new(), "{file}");
        }
        // The folder `.git` itself may be the link.
        let watched = Watched::with_links_away(&[work.path("shop/.git")]);
        let shop = work.path("shop");
        assert_eq!(
            gits((&FilesOnDisk, &watched), &shop),
            [Git::None(shop.clone())]
        );
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
    }

    /// Each file of git in turn is a link itself. Where it leads is not asked, wherever that is, so what it says
    /// is not known.
    #[test]
    fn a_file_of_git_that_is_a_link_is_not_read() {
        let kept = |file: &str| format!("shop/.git/worktrees/one/{file}");
        for file in ["one/.git".to_owned(), kept("commondir"), kept("gitdir")] {
            let work = Work::new("place-file-away");
            let (one, link) = (work.path("one"), work.path(&file));
            assert_eq!(work.repository("one"), work.of("one"), "the premise");
            let watched = Watched::with_links_away(from_ref(&link));
            assert_eq!(line((&FilesOnDisk, &watched), &link), None, "{file}");
            assert_eq!(repository((&FilesOnDisk, &watched), &one), None, "{file}");
            gits((&FilesOnDisk, &watched), &one);
            assert_eq!(watched.asked_elsewhere(), Vec::<String>::new(), "{file}");
            // A link of the disk to a file that says the same, beside it on this node.
            #[cfg(unix)]
            {
                let beside = work.path("a file");
                std::fs::rename(&link, &beside).expect("it moves");
                std::os::unix::fs::symlink(&beside, &link).expect("a link of the test");
                assert_eq!(line(ON_DISK, &link), None, "{file}");
                assert!(line(ON_DISK, &beside).is_some(), "the premise: {file}");
                assert_eq!(repository(ON_DISK, &one), None, "{file}");
            }
        }
    }

    /// Nobody asks what stands behind a `.hive` that is a link, so a project file may stand there, and the folder
    /// is not one of the project around it.
    #[test]
    fn a_folder_whose_hive_is_a_link_may_hold_a_project_file_and_nobody_looks_behind_it() {
        let work = Work::new("place-hive-away");
        let part = work.folder("shop/part");
        let hive = part.join(".hive");
        let watched = Watched::with_links_away(from_ref(&hive));
        assert!(declares_itself(&watched, &part));
        assert_eq!(watched.asked_elsewhere(), Vec::<String>::new());
        assert!(!declares_itself(&Disk, &part), "nothing stands there");
        // One that leads to a folder of this node is not looked through either.
        link(&work.folder("beside"), &hive);
        assert!(declares_itself(&Disk, &part));
        // A folder without the file, and a file in the place of the folder, hold none.
        work.folder("shop/empty/.hive");
        assert!(!declares_itself(&Disk, &work.path("shop/empty")));
        work.file("shop/flat/.hive", "");
        assert!(!declares_itself(&Disk, &work.path("shop/flat")));
        work.file("shop/empty/.hive/project.toml", "");
        assert!(declares_itself(&Disk, &work.path("shop/empty")));
    }

    /// Whoever writes a link of git may name any machine in it. The daemon looks at the link by itself, so it
    /// would connect to that one.
    #[test]
    fn nobody_asks_for_a_folder_on_another_machine_that_a_link_of_git_names() {
        let work = Work::new("place-elsewhere");
        let one = work.path("one");
        // Git writes its links with the signs of Unix, also on Windows.
        let kept = format!("{}/shop/.git/worktrees/one", AWAY.replace('\\', "/"));
        let there = Git::own(&one, &Path::new(AWAY).join("shop").join(".git"));
        let here = Git::own(&one, &work.path("shop/.git"));
        let of_git = |file: &str| format!("shop/.git/worktrees/one/{file}");
        for (link, text, own) in [
            ("one/.git".to_owned(), format!("gitdir: {kept}\n"), there),
            (of_git("commondir"), format!("{kept}/../..\n"), here.clone()),
            (of_git("gitdir"), format!("{kept}/.git\n"), here),
        ] {
            work.linked("one", "one");
            assert_eq!(work.repository("one"), work.of("one"), "the premise");
            work.file(&link, &text);
            let watched = Watched::default();
            assert_eq!(repository((&FilesOnDisk, &watched), &one), None, "{link}");
            assert_eq!(gits((&FilesOnDisk, &watched), &one), [own], "{link}");
            let asked = watched.all_asked();
            assert!(!asked.is_empty(), "the premise: the folders of this node");
            let there = asked.iter().find(|path| path.contains("server"));
            assert_eq!(there, None, "{link}");
        }
    }

    /// A project file may hold a path that the system reads from the folder in which the daemon was started.
    #[test]
    fn a_path_that_does_not_say_where_it_begins_names_no_folder() {
        let here = std::env::current_dir().expect("the folder of the test");
        let mut paths = vec![PathBuf::from("src"), PathBuf::from("./src")];
        if cfg!(windows) {
            let text = here.join("src").into_os_string().into_string();
            let text = text.expect("a text");
            let (drive, rooted) = text.split_at(2);
            paths.extend([format!("{drive}src"), rooted.to_owned()].map(PathBuf::from));
        }
        let watched = Watched::default();
        for path in paths {
            assert!(path.is_dir(), "the premise: {}", path.display());
            assert_eq!(
                found((&FilesOnDisk, &watched), &path),
                None,
                "{}",
                path.display()
            );
            assert_eq!(watched.all_asked(), Vec::<String>::new());
        }
        assert!(found((&FilesOnDisk, &watched), &here.join("src")).is_some());
    }

    /// Of a link of git no more is read than the longest path holds. What stands in a longer one is not known,
    /// so it says nothing, also not its first part.
    #[test]
    fn a_link_that_is_longer_than_any_path_says_nothing() {
        let work = Work::new("place-longer");
        let most = LINK_MOST;
        for (bytes, reads) in [(most, true), (most + 1, false), (most + 9, false)] {
            let text = "a".repeat(bytes);
            work.file("a link", &text);
            let read = line(ON_DISK, &work.path("a link"));
            assert_eq!(read.is_some(), reads, "a link of {bytes} bytes");
        }
    }

    /// A link may name a path of thousands of names, and a look reads each link on the way up.
    #[test]
    fn a_long_path_in_a_link_of_git_takes_few_asks() {
        let work = Work::new("place-long");
        let (one, long) = (work.path("one"), "n/".repeat(15_000));
        let names = work.path("shop").join(&long);
        work.file("one/.git", &format!("gitdir: {}\n", names.display()));
        let watched = Watched::default();
        let names: PathBuf = names.components().collect();
        assert_eq!(
            gits((&FilesOnDisk, &watched), &one),
            [Git::own(&one, &names)]
        );
        let asked = watched.all_asked();
        let way = work.path("shop").display().to_string();
        assert!(asked.contains(&way), "the premise: {asked:?}");
        assert!(asked.len() <= 40, "{} asks: {asked:?}", asked.len());
    }

    #[test]
    fn a_folder_lies_in_the_checkout_that_holds_its_repository_or_in_a_worktree_of_it() {
        let work = Work::new("place-links");
        work.folder("one/src/deep");
        work.folder("beside");
        assert_eq!(work.repository("shop/src"), work.of("shop"));
        assert_eq!(work.repository("one/src/deep"), work.of("one"));
        assert_eq!(work.repository("beside"), None);
        // Git writes the links relative where it is told to.
        work.file("one/.git", "gitdir: ../shop/.git/worktrees/one\r\n");
        work.file("shop/.git/worktrees/one/gitdir", "../../../../one/.git\n");
        assert_eq!(work.repository("one"), work.of("one"));
        // A repository of its own inside the checkout is another one.
        let own = work.folder("shop/part/.git");
        let part = work.path("shop/part");
        assert_eq!(work.repository("shop/part"), Some((own, part.clone())));
        // Each of them is told, the nearest first, also one that says nothing.
        work.file("shop/part/deep/.git", "no link\n");
        let both = |folder: &str| {
            let checkout = repository(ON_DISK, &work.path(folder));
            Git::Both(checkout.expect("a checkout"))
        };
        let deep = work.path("shop/part/deep");
        let all = [Git::None(deep.clone()), both("shop/part"), both("shop")];
        assert_eq!(gits(ON_DISK, &deep), all);
        assert_eq!(gits(ON_DISK, &work.path("one/src")), [both("one")]);
        assert_eq!(gits(ON_DISK, &work.path("beside")), []);
    }

    /// A worktree of which the repository says nothing any more still says itself whose it is, also once
    /// the repository was moved away.
    #[test]
    fn a_worktree_says_by_its_own_link_which_repository_it_is_of() {
        let work = Work::new("place-own-side");
        let one = work.path("one");
        let own = |names: &str| Git::own(&one, &work.path(names));
        let of_shop = own("shop/.git");
        assert_ne!(gits(ON_DISK, &one), from_ref(&of_shop), "the premise: both");
        let back = "shop/.git/worktrees/one/gitdir";
        work.file(back, "nowhere/.git\n");
        assert_eq!(gits(ON_DISK, &one), from_ref(&of_shop), "the link back");
        std::fs::remove_dir_all(work.path("shop/.git/worktrees")).expect("it goes");
        assert_eq!(gits(ON_DISK, &one), from_ref(&of_shop), "it is forgotten");
        work.file("one/.git", "gitdir: ../shop/.git/worktrees/one\n");
        assert_eq!(gits(ON_DISK, &one), from_ref(&of_shop), "a relative link");
        std::fs::rename(work.path("shop"), work.path("moved")).expect("it moves");
        assert_eq!(
            gits(ON_DISK, &one),
            from_ref(&of_shop),
            "the repository moved"
        );
        let kept = work.path("shop/.git/worktrees/one").display().to_string();
        let kept = kept.replace('\\', "/");
        work.file("one/.git", &format!("gitdir: {kept}\n"));
        assert_eq!(
            gits(ON_DISK, &one),
            [of_shop],
            "as git writes it on Windows"
        );
        work.file("one/.git", "gitdir: ../moved/.git/modules/one\n");
        assert_eq!(gits(ON_DISK, &one), [own("moved/.git/modules/one")]);
        // A link in the place of the `.git` names the folder to which it leads.
        std::fs::remove_file(one.join(".git")).expect("it goes");
        link(&work.path("moved/.git"), &one.join(".git"));
        assert_eq!(gits(ON_DISK, &one), [own("moved/.git")]);
    }

    /// Whoever writes in a folder of their own writes one link and not the other.
    #[test]
    fn a_folder_whose_links_do_not_agree_is_no_worktree() {
        let work = Work::new("place-forged");
        let link = format!(
            "gitdir: {}\n",
            work.path("shop/.git/worktrees/one").display()
        );
        work.file("forged/.git", &link);
        assert_eq!(
            work.repository("forged"),
            None,
            "a folder that names the worktree of another one counts as it, so a session takes the confirmed rules into a folder of its own"
        );
        assert_eq!(work.repository("one"), work.of("one"), "the true one");

        for (why, file, text) in [
            (
                "the repository names another folder",
                "shop/.git/worktrees/one/gitdir",
                "/elsewhere/.git\n",
            ),
            (
                "it names no link of git",
                "shop/.git/worktrees/one/gitdir",
                "one\n",
            ),
            (
                "two lines",
                "shop/.git/worktrees/one/gitdir",
                "one/.git\none/.git\n",
            ),
            ("nothing", "shop/.git/worktrees/one/gitdir", ""),
            (
                "its common folder is another one",
                "shop/.git/worktrees/one/commondir",
                "..\n",
            ),
            ("the worktree names nothing", "one/.git", "gitdir: \n"),
            (
                "the worktree names a folder of its own",
                "one/.git",
                "gitdir: kept\n",
            ),
        ] {
            work.linked("one", "one");
            assert_eq!(work.repository("one"), work.of("one"), "the premise");
            work.folder("one/kept");
            work.file(file, text);
            assert_eq!(work.repository("one"), None, "{why}");
        }
        // A module of git has no link back.
        work.linked("one", "one");
        work.folder("shop/.git/modules/part");
        work.file("shop/part/.git", "gitdir: ../.git/modules/part\n");
        assert_eq!(work.repository("shop/part"), None);
        // One that was moved by hand, and a copy of one with its file.
        work.linked("one", "one");
        work.folder("copied");
        std::fs::copy(work.path("one/.git"), work.path("copied/.git")).expect("it is copied");
        assert_eq!(work.repository("copied"), None, "the copy of a worktree");
        std::fs::rename(work.path("one"), work.path("moved")).expect("it moves");
        assert_eq!(work.repository("moved"), None, "a worktree that was moved");
        std::fs::rename(work.path("moved"), work.path("one")).expect("it moves back");
        assert_eq!(work.repository("one"), work.of("one"), "the premise");
        // A folder whose file names the repository itself, and one that holds a folder with the
        // files of a worktree.
        let itself = format!("gitdir: {}\n", work.path("shop/.git").display());
        work.file("itself/.git", &itself);
        assert_eq!(work.repository("itself"), None);
        work.file(
            "holds/.git/commondir",
            &format!("{}\n", work.path("shop/.git").display()),
        );
        let own = (work.path("holds/.git"), work.path("holds"));
        assert_eq!(
            work.repository("holds"),
            Some(own),
            "a repository of its own"
        );
        // A worktree that git forgot.
        std::fs::remove_dir_all(work.path("shop/.git/worktrees/one")).expect("it is removed");
        assert_eq!(work.repository("one"), None);
    }

    /// The daemon looks at the links while it holds the hub, so a FIFO that nobody writes into would hold
    /// every session.
    #[cfg(unix)]
    #[test]
    fn a_fifo_in_the_place_of_a_link_of_git_holds_nothing_up() {
        for link in ["commondir", "gitdir"] {
            let work = Work::new(&format!("place-fifo-{link}"));
            let fifo = work.path(&format!("shop/.git/worktrees/one/{link}"));
            std::fs::remove_file(&fifo).expect("the file goes");
            crate::daemon::home::testing::fifo::make(&fifo);
            let (told, tells) = std::sync::mpsc::channel();
            let one = work.path("one");
            std::thread::spawn(move || told.send(repository(ON_DISK, &one).is_none()));
            let none = tells.recv_timeout(std::time::Duration::from_secs(20));
            assert_eq!(none, Ok(true), "the daemon waits at the FIFO {link}");
        }
    }

    /// A list names each folder by the path to which it resolves, so a link in the place of a folder is
    /// another folder, and so is one whose name differs in its case where the system tells the two
    /// apart.
    #[test]
    fn a_folder_is_known_by_the_path_to_which_it_resolves() {
        let work = Work::new("place-real");
        let shop = work.path("shop");
        link(&shop, &work.path("by-a-link"));
        let by_a_link = found(ON_DISK, &work.path("by-a-link/src")).expect("a folder");
        assert_eq!(Path::new(&by_a_link.real), shop.join("src"));
        assert!(
            matches!(&by_a_link.gits[..], [Git::Both(of)] if Path::new(&of.of().checkout) == shop)
        );

        let other = work.path("SHOP");
        match real(&Disk, &other) {
            None => {}
            // One folder under both names is given in its true case.
            Some(real) if !cfg!(target_os = "linux") => assert_eq!(real, shop),
            Some(real) => panic!("{real:?} is another folder on this system"),
        }
        assert!(found(ON_DISK, &work.path("gone")).is_none());
        work.file("file", "no folder");
        assert!(found(ON_DISK, &work.path("file")).is_none());
        // Windows alone takes a dot and a blank from the end of a name.
        for name in ["shop.", "shop "] {
            let beside = work.at.join(name);
            assert_eq!(
                real(&Disk, &beside),
                None,
                "a folder beside the confirmed one is known as that one: {name:?}"
            );
            if cfg!(unix) {
                std::fs::create_dir_all(&beside).expect("a folder of the test");
                assert_eq!(real(&Disk, &beside), Some(beside));
            }
        }
        // The folder of the repository may be a link as well, and is then none that a worktree names.
        work.folder("linked");
        link(&work.path("shop/.git"), &work.path("linked/.git"));
        assert_eq!(work.repository("linked"), None);
    }

    #[test]
    fn the_nearest_folder_that_declares_a_project_counts_and_one_that_does_not_load_is_none() {
        let work = Work::new("place-declares");
        let project = |n| {
            let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
            ProjectId::new(at, [n; RANDOM_BYTES])
        };
        let (shop, part) = (work.path("shop"), work.path("shop/part"));
        work.file("shop/.hive/project.toml", "");
        work.file("shop/part/.hive/project.toml", "");
        work.folder("shop/part/src");
        let filed = |of: &[(&Path, ProjectId)]| -> BTreeMap<PathBuf, ProjectId> {
            of.iter().map(|(at, of)| (at.to_path_buf(), *of)).collect()
        };
        let both = filed(&[(&shop, project(1)), (&part, project(2))]);
        let loads = |of: &[&Path]| {
            of.iter()
                .map(|at| at.to_path_buf())
                .collect::<BTreeSet<_>>()
        };
        let of = |filed: &BTreeMap<PathBuf, ProjectId>, own: &[&Path]| Folders {
            filed: filed.clone(),
            own: loads(own),
            named: filed.keys().cloned().collect(),
        };
        let whole = of(&both, &[&shop, &part]);
        let src = work.path("shop/part/src");
        assert_eq!(whole.declares(&Disk, &src), Some((&*part, project(2))));
        let beside = work.path("shop/src");
        assert_eq!(whole.declares(&Disk, &beside), Some((&*shop, project(1))));
        assert_eq!(whole.declares(&Disk, &work.at), None);
        assert_eq!(
            of(&both, &[&shop]).declares(&Disk, &src),
            None,
            "a project file that is there and does not load falls to the project around it, whose rules then answer"
        );
        let shop_alone = filed(&[(&shop, project(1))]);
        assert_eq!(
            of(&shop_alone, &[&shop, &part]).declares(&Disk, &src),
            None,
            "a project that the tree leaves out falls to the one around it"
        );
        // A folder that another file names holds no project file of its own.
        let named = work.folder("shop/named");
        let mut by_a_file = both.clone();
        by_a_file.insert(named.clone(), project(3));
        let mut folders = of(&by_a_file, &[&shop, &part]);
        assert_eq!(folders.declares(&Disk, &named), Some((&*named, project(3))));
        // That file does not load any more, or the tree leaves its project out.
        folders.filed.remove(&named);
        assert_eq!(
            folders.declares(&Disk, &named),
            None,
            "a folder that a file names falls to the project around it once that file does not load"
        );
        std::fs::remove_file(part.join(".hive").join("project.toml")).expect("it is removed");
        let gone = of(&shop_alone, &[&shop]);
        assert_eq!(gone.declares(&Disk, &src), Some((&*shop, project(1))));
    }
}
