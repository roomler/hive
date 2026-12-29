//! The root of the git repository of a workspace, at which Claude Code keeps its local settings, and
//! the settings files of the two.
//!
//! The files of git name it: the `.git` file of a worktree names the folder of the worktree inside the
//! repository, and that folder's `commondir` the common folder of git. Whoever may write to the
//! checkout writes these files, and may put a link in their place. So nothing is asked for on another
//! machine than the one on which the file lies that names it (`hive_core::place::reach`), and each link
//! on the way is read and judged before it is gone through (`hive_core::place::links`). A repository
//! that lies elsewhere leaves the root unknown: Claude Code would read the settings there, and Hive
//! does not know them, so the launch is refused ([`NoRoot::Elsewhere`]). A settings file of the
//! checkout is judged alike, and one that lies elsewhere refuses the launch too ([`Refused::Away`]).

use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling, System};

use super::Refused;
use super::profile::Where;

/// The most bytes that a file of git may hold, which names one folder.
const MOST_BYTES: u64 = 4 * Folder::MOST as u64 + 64;
/// The most bytes that a settings file may hold.
const MOST_SETTINGS: u64 = 16 * 1024 * 1024;

/// Why the root of the repository of a workspace is not known.
#[derive(Debug)]
pub enum NoRoot {
    /// The `.git` file is there and does not read, or the `commondir` that it leads to.
    Unread(io::Error),
    /// The files of git lead to another machine, or nobody can tell where they lead.
    Elsewhere,
    /// The path of the folder itself can be read in more than one way, as on Windows one with a name that
    /// ends in a blank or is that of a device, so nothing below it is asked for by its name.
    Unsure,
}

/// The root at which Claude Code keeps the local settings of the git repository that holds this
/// folder: the nearest folder at or above it that holds `.git`, and where that `.git` is the file
/// of a worktree, the root of the main checkout, the folder above the common folder of git that the
/// worktree's folder of git names in its `commondir`. `None` outside a git repository.
///
/// It fails closed: where the `.git` file names no folder of git, or that folder has no
/// `commondir`, as in a submodule, or one that names what is not there, the root is the folder that
/// holds the `.git` file, so its local settings are still read. A `.git` file that does not read is
/// the error, and so are a `commondir` that does not, one of the two that leads to another machine or
/// says no place, and a folder whose own path is read in more than one way (the module doc).
pub fn repository_root(folder: &Path) -> Result<Option<PathBuf>, NoRoot> {
    root_on(&Disk, folder)
}

/// The bytes of the settings file `name` in `folder`, which is the workspace or the root of its
/// repository, or `None` where none is there. One that leads to another machine is not asked for, and
/// is refused with that reason (the module doc). One that is no regular file, or holds more than
/// 16 MiB, does not read.
pub fn settings_file(folder: &Path, name: &str, at: Where) -> Result<Option<Vec<u8>>, Refused> {
    settings_on(&Disk, folder, name, at)
}

/// What the search for the root asks of a file system, so that a test holds what it asks.
pub(super) trait Files {
    /// The rules of its paths.
    fn system(&self) -> System;
    /// A folder at or above the workspace as the file system resolves it, or `None` where it does not:
    /// the session is to run there, so it is asked for as it is.
    fn resolved(&self, folder: &Path) -> Option<Spelling>;
    /// What stands at a path ([`Stands`]), asked of the path itself.
    fn stands(&self, path: &str) -> Stands;
    /// The bytes of a regular file, which are `most` at the most: a longer one does not read.
    fn bytes(&self, file: &str, most: u64) -> io::Result<Vec<u8>>;
}

/// The file system of this node.
pub(super) struct Disk;

impl Files for Disk {
    fn system(&self) -> System {
        System::here()
    }

    fn resolved(&self, folder: &Path) -> Option<Spelling> {
        let resolved = fs::canonicalize(folder).ok()?;
        let folder = Folder::new(resolved.to_str()?).ok()?;
        Some(Spelling::of(System::here(), &folder))
    }

    /// Below the server of WSL a link is followed, since Windows does not read its text there.
    fn stands(&self, path: &str) -> Stands {
        let asked = if path.starts_with(r"\\wsl.localhost\") {
            fs::metadata(path)
        } else {
            fs::symlink_metadata(path)
        };
        let nothing = [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory];
        match asked {
            Ok(metadata) if metadata.file_type().is_symlink() => fs::read_link(path)
                .ok()
                .and_then(|text| text.to_str().map(str::to_owned))
                .map_or(Stands::Other, Stands::Link),
            Ok(metadata) if metadata.is_dir() => Stands::Folder,
            Ok(metadata) if metadata.is_file() => Stands::File,
            Err(error) if nothing.contains(&error.kind()) => Stands::Nothing,
            Ok(_) | Err(_) => Stands::Other,
        }
    }

    /// The open does not wait, and the handle says whether it is a file, so that a name which changed
    /// since it was asked what it is holds no launch. On macOS and Linux it follows no link at the last
    /// name. On Windows it is the plain open, by which a store such as OneDrive hands over a file that it
    /// keeps elsewhere.
    fn bytes(&self, file: &str, most: u64) -> io::Result<Vec<u8>> {
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW);
        }
        let opened = options.open(file)?;
        if !opened.metadata()?.is_file() {
            return Err(io::Error::other("no regular file"));
        }
        let mut bytes = Vec::new();
        opened.take(most + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > most {
            return Err(io::Error::other("the file is too long"));
        }
        Ok(bytes)
    }
}

/// The text of a file of git.
fn text(files: &dyn Files, file: &Spelling) -> io::Result<String> {
    let bytes = files.bytes(file.text(), MOST_BYTES)?;
    String::from_utf8(bytes).map_err(io::Error::other)
}

/// The bytes of the settings file `name` in `folder` on `files` ([`settings_file`]).
fn settings_on(
    files: &dyn Files,
    folder: &Path,
    name: &str,
    at: Where,
) -> Result<Option<Vec<u8>>, Refused> {
    let top = place(files, folder).ok_or(Refused::Unread(at))?;
    if is_unsure(&top) {
        return Err(Refused::Unsure);
    }
    let file = top.from_here(name).ok_or(Refused::Unread(at))?;
    match way(files, &file, &top) {
        Way::Nothing => Ok(None),
        Way::To(file, Stands::File) => files
            .bytes(file.text(), MOST_SETTINGS)
            .map(Some)
            .map_err(|_| Refused::Unread(at)),
        Way::To(..) => Err(Refused::Unread(at)),
        Way::Elsewhere => Err(Refused::Away(at)),
    }
}

/// The root of the repository that holds `folder` on `files` ([`repository_root`]).
fn root_on(files: &dyn Files, folder: &Path) -> Result<Option<PathBuf>, NoRoot> {
    for root in folder.ancestors() {
        let Some(at) = place(files, root) else {
            continue;
        };
        // The search does not go on above such a folder: a `.git` there is that of another checkout.
        if is_unsure(&at) {
            return Err(NoRoot::Unsure);
        }
        // Below an automounted folder every name is a machine, `.git` too.
        let git = at.from_here(".git").filter(|git| git.may_be_asked(&at));
        let Some(git) = git else {
            continue;
        };
        let git = match way(files, &git, &at) {
            Way::Nothing => continue,
            Way::To(_, Stands::Folder) => return Ok(Some(root.to_path_buf())),
            Way::To(git, Stands::File) => git,
            Way::To(..) => return Err(NoRoot::Unread(io::Error::other("no regular file"))),
            Way::Elsewhere => return Err(NoRoot::Elsewhere),
        };
        let named = text(files, &git).map_err(NoRoot::Unread)?;
        let main = main_checkout(files, &at, &named)?;
        return Ok(Some(main.unwrap_or_else(|| root.to_path_buf())));
    }
    Ok(None)
}

/// The place of a folder at or above the workspace: as the file system resolves it, or as it is spelled
/// where it does not, as on a volume of Windows that says no path of a folder, though its files read.
pub(super) fn place(files: &dyn Files, folder: &Path) -> Option<Spelling> {
    files.resolved(folder).or_else(|| {
        let folder = Folder::new(folder.to_str()?).ok()?;
        Some(Spelling::of(files.system(), &folder))
    })
}

/// Whether the path of a folder at or above the workspace can be read in more than one way, by the name
/// of any folder on it ([`NoRoot::Unsure`]).
pub(super) fn is_unsure(at: &Spelling) -> bool {
    at.ancestors()
        .iter()
        .any(|above| !above.may_be_asked(above))
}

/// The root of the main checkout of the worktree at `top`, whose `.git` file holds the text `named`,
/// or `None` where its files of git name none. Where the disk gives no answer for a folder that they name,
/// nobody knows whether a link stands there, and so not where they lead ([`NoRoot::Elsewhere`]).
fn main_checkout(
    files: &dyn Files,
    top: &Spelling,
    named: &str,
) -> Result<Option<PathBuf>, NoRoot> {
    let Some(named) = named.trim().strip_prefix("gitdir:") else {
        return Ok(None);
    };
    let own = top.from_here(named.trim()).ok_or(NoRoot::Elsewhere)?;
    let own = match way(files, &own, top) {
        Way::To(own, Stands::Folder) => own,
        Way::To(_, Stands::Other) | Way::Elsewhere => return Err(NoRoot::Elsewhere),
        Way::To(..) | Way::Nothing => return Ok(None),
    };
    let Some(file) = own.from_here("commondir") else {
        return Ok(None);
    };
    let file = match way(files, &file, &own) {
        Way::To(file, Stands::File) => file,
        Way::To(..) => return Err(NoRoot::Unread(io::Error::other("no regular file"))),
        Way::Nothing => return Ok(None),
        Way::Elsewhere => return Err(NoRoot::Elsewhere),
    };
    let common = text(files, &file).map_err(NoRoot::Unread)?;
    let common = own.from_here(common.trim()).ok_or(NoRoot::Elsewhere)?;
    match way(files, &common, &own) {
        Way::To(_, Stands::Other) | Way::Elsewhere => Err(NoRoot::Elsewhere),
        Way::To(common, _) => {
            let above = common.ancestors().into_iter().nth(1);
            Ok(above.map(|root| PathBuf::from(root.text())))
        }
        Way::Nothing => Ok(None),
    }
}

/// Where a path leads that a file in the folder `beside` names.
pub(super) fn way(files: &dyn Files, path: &Spelling, beside: &Spelling) -> Way {
    path.way(beside, &|at| files.stands(at))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use super::super::profile::PROJECT;
    use super::*;

    /// Where the search is made.
    const SEARCH: &str = "root_on in crates/hive-claude/src/launch/root.rs";

    /// What a test puts at a path.
    #[derive(Clone, Debug)]
    enum Put {
        Folder,
        File(&'static str),
        Link(&'static str),
        Pipe,
        /// A file that does not read, as one that is too long.
        Unread,
    }

    /// A file system of a test, of any system, which writes down each path that it is asked for, and
    /// which has a folder wherever something is put below it.
    struct Noted {
        system: System,
        /// Whether it says the path of a folder that it is asked to resolve.
        resolves: bool,
        put: BTreeMap<&'static str, Put>,
        asked: RefCell<Vec<String>>,
        /// How many times it was asked what stands at a path.
        looks: Cell<usize>,
        /// Which of those questions gets no answer, where one does not.
        unanswered: Option<usize>,
    }

    impl Noted {
        fn at(&self, path: &str) -> Option<Put> {
            self.asked.borrow_mut().push(path.to_owned());
            let above = || {
                let is_above = |one: &&str| {
                    let below = one.strip_prefix(path);
                    below.is_some_and(|below| below.starts_with(['/', '\\']))
                };
                self.put.keys().any(is_above).then_some(Put::Folder)
            };
            self.put.get(path).cloned().or_else(above)
        }
    }

    impl Files for Noted {
        fn system(&self) -> System {
            self.system
        }

        fn resolved(&self, folder: &Path) -> Option<Spelling> {
            if !self.resolves {
                return None;
            }
            let folder = Folder::new(folder.to_str()?).ok()?;
            Some(Spelling::of(self.system, &folder)).filter(Spelling::is_absolute)
        }

        fn stands(&self, path: &str) -> Stands {
            let look = self.looks.replace(self.looks.get() + 1);
            match self.at(path) {
                _ if self.unanswered == Some(look) => Stands::Other,
                Some(Put::Folder) => Stands::Folder,
                Some(Put::File(_) | Put::Unread) => Stands::File,
                Some(Put::Link(text)) => Stands::Link(text.to_owned()),
                Some(Put::Pipe) => Stands::Other,
                None => Stands::Nothing,
            }
        }

        fn bytes(&self, file: &str, most: u64) -> io::Result<Vec<u8>> {
            match self.at(file) {
                Some(Put::File(text)) if text.len() as u64 > most => {
                    Err(io::Error::other("the file is too long"))
                }
                Some(Put::File(text)) => Ok(text.as_bytes().to_vec()),
                Some(Put::Unread) => Err(io::Error::other("it does not read")),
                other => panic!("{file} is read, where {other:?} stands: {SEARCH}"),
            }
        }
    }

    /// What the search finds: the root, no repository, a file that does not read, or a repository that
    /// lies elsewhere.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Found {
        Root(&'static str),
        None,
        Unread,
        Elsewhere,
        Unsure,
    }

    /// Holds the search from `top` over a worktree there, whose repository is `main`, with some of it
    /// put in another way, and that nothing was asked of another machine than that of `top`.
    /// A file system that says no path of a folder finds the same.
    fn holds(
        system: System,
        top: &str,
        whole: &[(&'static str, Put)],
        other: &[(&'static str, Put)],
        found: Found,
    ) {
        for resolves in [true, false] {
            let files = Noted {
                system,
                resolves,
                put: whole.iter().chain(other).cloned().collect(),
                asked: RefCell::default(),
                looks: Cell::default(),
                unanswered: None,
            };
            let root = match root_on(&files, Path::new(top)) {
                Ok(root) => root.map(|root| root.to_str().expect("a text").to_owned()),
                Err(NoRoot::Unread(_)) => {
                    assert_eq!(found, Found::Unread, "{other:?}: {SEARCH}");
                    continue;
                }
                Err(NoRoot::Unsure) => {
                    assert_eq!(found, Found::Unsure, "{other:?}: {SEARCH}");
                    let asked = files.asked.borrow();
                    assert!(asked.is_empty(), "{asked:?}: {SEARCH}");
                    continue;
                }
                Err(NoRoot::Elsewhere) => {
                    let spelt =
                        |path: &str| Spelling::of(system, &Folder::new(path).expect("a folder"));
                    for asked in files.asked.borrow().iter() {
                        let away = spelt(asked).is_elsewhere(&spelt(top));
                        assert!(!away, "{asked} was asked for, {other:?}: {SEARCH}");
                    }
                    assert_eq!(found, Found::Elsewhere, "{other:?}: {SEARCH}");
                    continue;
                }
            };
            let wanted = match found {
                Found::Root(root) => Some(root.to_owned()),
                Found::None => None,
                other => panic!("{root:?} is found, and not {other:?}: {SEARCH}"),
            };
            assert_eq!(root, wanted, "{other:?}: {SEARCH}");
        }
    }

    #[test]
    fn a_worktree_whose_files_of_git_lead_to_another_machine_has_no_known_root() {
        let top = r"C:\src\wt";
        let whole = [
            (
                r"C:\src\wt\.git",
                Put::File("gitdir: C:/src/main/.git/worktrees/wt\n"),
            ),
            (
                r"C:\src\main\.git\worktrees\wt\commondir",
                Put::File("../..\n"),
            ),
            (r"D:\main\.git\worktrees\wt\commondir", Put::File("../..\n")),
        ];
        let (git, common) = (whole[0].0, whole[1].0);
        for (other, found) in [
            (vec![], Found::Root(r"C:\src\main")),
            (
                vec![(git, Put::File("gitdir: ../main/.git/worktrees/wt"))],
                Found::Root(r"C:\src\main"),
            ),
            (
                vec![(git, Put::File("gitdir: D:/main/.git/worktrees/wt"))],
                Found::Root(r"D:\main"),
            ),
            (vec![(git, Put::Folder)], Found::Root(r"C:\src\wt")),
            (
                vec![(r"C:\src\main", Put::Link(r"\??\D:\main"))],
                Found::Root(r"D:\main"),
            ),
            // What names no repository leaves the folder of the `.git` file.
            (
                vec![(git, Put::File("gitdir: C:/gone"))],
                Found::Root(r"C:\src\wt"),
            ),
            (vec![(git, Put::File("nothing"))], Found::Root(r"C:\src\wt")),
            // A path from the current folder of a drive says no place.
            (vec![(git, Put::File("gitdir: C:main"))], Found::Elsewhere),
            (vec![(common, Put::File("C:main"))], Found::Elsewhere),
            (vec![(common, Put::Folder)], Found::Unread),
            (vec![(common, Put::Pipe)], Found::Unread),
            (vec![(common, Put::Unread)], Found::Unread),
            (
                vec![(common, Put::File("C:/gone"))],
                Found::Root(r"C:\src\wt"),
            ),
            (vec![(git, Put::Pipe)], Found::Unread),
            (
                vec![(
                    git,
                    Put::File("gitdir: //cedar/work/main/.git/worktrees/wt"),
                )],
                Found::Elsewhere,
            ),
            (
                vec![(git, Put::File(r"gitdir: \\?\UNC\cedar\work\main\.git"))],
                Found::Elsewhere,
            ),
            (
                vec![(git, Put::File(r"gitdir: \\.\pipe\wt"))],
                Found::Elsewhere,
            ),
            (
                vec![(git, Put::Link(r"\\cedar\work\main\.git"))],
                Found::Elsewhere,
            ),
            (
                vec![(common, Put::File("//cedar/work/main/.git\n"))],
                Found::Elsewhere,
            ),
            (
                vec![(common, Put::Link(r"\\cedar\work\commondir"))],
                Found::Elsewhere,
            ),
            (
                vec![(r"C:\src\main", Put::Link(r"\??\UNC\cedar\work\main"))],
                Found::Elsewhere,
            ),
        ] {
            holds(System::Windows, top, &whole, &other, found);
        }
        // A checkout on a share whose files of git name that share.
        let shared = [
            (
                r"\\cedar\work\wt\.git",
                Put::File("gitdir: //cedar/work/main/.git/worktrees/wt"),
            ),
            (
                r"\\cedar\work\main\.git\worktrees\wt\commondir",
                Put::File("../..\n"),
            ),
        ];
        let away = [(
            shared[0].0,
            Put::File("gitdir: //cedar/home/main/.git/worktrees/wt"),
        )];
        let top = r"\\cedar\work\wt";
        holds(
            System::Windows,
            top,
            &shared,
            &[],
            Found::Root(r"\\cedar\work\main"),
        );
        holds(System::Windows, top, &shared, &away, Found::Elsewhere);
        // Each file is judged by where it lies itself: one on this node names no share, though the
        // checkout lies there.
        let own = [
            (shared[0].0, whole[0].1.clone()),
            (common, Put::File("//cedar/work/main/.git\n")),
        ];
        let linked = [own[0].clone(), (common, Put::Link(r"\\cedar\work\file"))];
        for other in [own, linked] {
            holds(System::Windows, top, &shared, &other, Found::Elsewhere);
        }
    }

    /// Whichever question of the search the disk leaves without an answer, no other folder is said to be the
    /// root, whose local settings would then be read in place of the true ones: the search says that nobody
    /// knows it. Nothing is asked of another machine either.
    #[test]
    fn a_name_for_which_the_disk_gives_no_answer_leaves_the_root_unknown() {
        let (git, common) = (
            r"C:\src\wt\.git",
            r"C:\src\main\.git\worktrees\wt\commondir",
        );
        let bare = "gitdir: C:/src/shop.git/worktrees/wt";
        for (other, whole) in [
            (vec![], Some(r"C:\src\main")),
            (vec![(common, Put::File("D:/main/.git"))], Some(r"D:\main")),
            (
                vec![
                    (common, Put::File("C:/near/git")),
                    (r"C:\near\git", Put::Link(r"D:\main\.git")),
                ],
                Some(r"D:\main"),
            ),
            (
                vec![
                    (common, Put::File("C:/near/git")),
                    (r"C:\near\git", Put::Link(r"\\cedar\work\main\.git")),
                ],
                None,
            ),
            // The folder of git is that of a bare repository.
            (
                vec![
                    (git, Put::File(bare)),
                    (
                        r"C:\src\shop.git\worktrees\wt\commondir",
                        Put::File("../..\n"),
                    ),
                ],
                Some(r"C:\src"),
            ),
        ] {
            let search = |unanswered| {
                let base = [
                    (git, Put::File("gitdir: C:/src/main/.git/worktrees/wt")),
                    (common, Put::File("../..\n")),
                    (r"D:\main\.git\config", Put::File("")),
                    (r"\\cedar\work\main\.git\config", Put::File("")),
                ];
                let files = Noted {
                    system: System::Windows,
                    resolves: true,
                    put: base.into_iter().chain(other.iter().cloned()).collect(),
                    asked: RefCell::default(),
                    looks: Cell::default(),
                    unanswered,
                };
                let root = root_on(&files, Path::new(r"C:\src\wt"));
                let asked = files.asked.borrow();
                let away = asked.iter().find(|path| path.starts_with(r"\\"));
                assert_eq!(away, None, "{unanswered:?} of {other:?}: {SEARCH}");
                (root, files.looks.get())
            };
            let (root, looks) = search(None);
            let root = root.ok().flatten();
            assert_eq!(root.as_deref(), whole.map(Path::new), "{other:?}: {SEARCH}");
            assert!(looks > 0, "the premise");
            for look in 0..looks {
                let (root, _) = search(Some(look));
                assert!(
                    root.is_err(),
                    "question {look} of {other:?} gives {root:?}: {SEARCH}"
                );
            }
        }
    }

    /// Below a name that Windows reads in two ways, or as a device, nothing is asked for, and the repository of a folder
    /// above is not taken for that of the workspace. On macOS and Linux it is a name like any other.
    #[test]
    fn a_workspace_below_a_name_of_two_ways_has_no_known_root() {
        let windows = [
            (r"C:\src\.git", Put::Folder),
            (r"C:\src\foo \shop\.git", Put::Folder),
            (r"C:\src\foo..\shop\.git", Put::Folder),
            (r"C:\src\aux\shop\.git", Put::Folder),
            (r"C:\src\nul.x\shop", Put::Folder),
        ];
        for top in [
            r"C:\src\foo \shop",
            r"C:\src\foo \shop\app",
            r"C:\src\foo ",
            r"C:\src\foo..\shop",
            r"C:\src\aux\shop\app",
            r"C:\src\nul.x\shop",
        ] {
            holds(System::Windows, top, &windows, &[], Found::Unsure);
        }
        let linux = [
            ("/src/.git", Put::Folder),
            ("/src/foo /shop/.git", Put::Folder),
            ("/src/aux/shop/.git", Put::Folder),
        ];
        for system in [System::Linux, System::MacOs] {
            let own = Found::Root("/src/foo /shop");
            holds(system, "/src/foo /shop", &linux, &[], own);
            holds(system, "/src/foo ", &linux, &[], Found::Root("/src"));
            let own = Found::Root("/src/aux/shop");
            holds(system, "/src/aux/shop", &linux, &[], own);
        }
    }

    /// A settings file of a checkout is read where it lies on this node, or on the share of the checkout,
    /// through the links on its way, and refuses the launch where it leads elsewhere.
    #[test]
    fn a_settings_file_that_leads_to_another_machine_is_not_asked_for() {
        const SETTINGS: &str = "settings_on in crates/hive-claude/src/launch/root.rs";
        let at = Where::Project;
        let read = |text: &str| Ok(Some(text.as_bytes().to_vec()));
        let (away, unread) = (|| Err(Refused::Away(at)), || Err(Refused::Unread(at)));
        // The checkout, and the links in it by what they lead to: a file here, the folder of that file,
        // the same two on another machine, and a device.
        let windows = [
            r"D:\kept\settings.json",
            r"D:\kept",
            r"\\cedar\work\settings.json",
            r"\\cedar\work",
            r"\\.\pipe\settings",
        ];
        let linux = [
            "/srv/kept/settings.json",
            "/srv/kept",
            "/net/cedar/settings.json",
            "/net/cedar",
            "/proc/self",
        ];
        // On a share, what lies on that share is here.
        let shared = [
            r"\\cedar\work\kept\settings.json",
            r"\\cedar\work\kept",
            r"\\birch\work\settings.json",
            r"\\birch\work",
            r"\\.\pipe\settings",
        ];
        for (system, top, claude, file, to) in [
            (
                System::Windows,
                r"C:\src\shop",
                r"C:\src\shop\.claude",
                r"C:\src\shop\.claude\settings.json",
                windows,
            ),
            (
                System::Linux,
                "/src/shop",
                "/src/shop/.claude",
                "/src/shop/.claude/settings.json",
                linux,
            ),
            (
                System::Windows,
                r"\\cedar\work\shop",
                r"\\cedar\work\shop\.claude",
                r"\\cedar\work\shop\.claude\settings.json",
                shared,
            ),
        ] {
            let [here, folder, there, folder_there, device] = to;
            for (put, said) in [
                (None, Ok(None)),
                (Some((claude, Put::Folder)), Ok(None)),
                (Some((claude, Put::File(""))), Ok(None)),
                (Some((file, Put::File("own"))), read("own")),
                (Some((file, Put::Link(here))), read("kept")),
                (Some((claude, Put::Link(folder))), read("kept")),
                (Some((file, Put::Link(there))), away()),
                (Some((claude, Put::Link(folder_there))), away()),
                (Some((file, Put::Link(device))), away()),
                (Some((claude, Put::Link(device))), away()),
                (Some((file, Put::Folder)), unread()),
                (Some((file, Put::Pipe)), unread()),
                (Some((file, Put::Unread)), unread()),
            ] {
                for resolves in [true, false] {
                    let kept = [
                        (top, Put::Folder),
                        (here, Put::File("kept")),
                        // Where nothing stands at these, nothing stands below them either.
                        ("/net", Put::Folder),
                        ("/proc", Put::Folder),
                    ];
                    let files = Noted {
                        system,
                        resolves,
                        put: kept.into_iter().chain(put.clone()).collect(),
                        asked: RefCell::default(),
                        looks: Cell::default(),
                        unanswered: None,
                    };
                    let bytes = settings_on(&files, Path::new(top), PROJECT, at);
                    assert_eq!(bytes, said, "{put:?}: {SETTINGS}");
                    let spelt =
                        |path: &str| Spelling::of(system, &Folder::new(path).expect("a folder"));
                    for asked in files.asked.borrow().iter() {
                        let may = spelt(asked).may_be_asked(&spelt(top));
                        assert!(may, "{asked} was asked for, {put:?}: {SETTINGS}");
                    }
                }
            }
        }
    }

    /// The settings of a workspace below a name that Windows reads in two ways, or as a device, are not
    /// asked for.
    #[test]
    fn the_settings_below_a_name_of_two_ways_are_not_asked_for() {
        let put = |file| (file, Put::File("own"));
        for (system, top, said) in [
            (System::Windows, r"C:\src\foo \shop", Err(Refused::Unsure)),
            (System::Windows, r"C:\src\aux\shop", Err(Refused::Unsure)),
            (System::Linux, "/src/foo /shop", Ok(Some(b"own".to_vec()))),
        ] {
            let files = Noted {
                system,
                resolves: true,
                put: BTreeMap::from([
                    put(r"C:\src\foo \shop\.claude\settings.json"),
                    put(r"C:\src\aux\shop\.claude\settings.json"),
                    put("/src/foo /shop/.claude/settings.json"),
                ]),
                asked: RefCell::default(),
                looks: Cell::default(),
                unanswered: None,
            };
            let bytes = settings_on(&files, Path::new(top), PROJECT, Where::Project);
            let look = "settings_on in crates/hive-claude/src/launch/root.rs";
            assert_eq!(bytes, said, "{top}: {look}");
            let asked = files.asked.borrow();
            assert_eq!(asked.is_empty(), said.is_err(), "{asked:?}: {look}");
        }
    }

    /// A file is read to its bound and no further.
    #[test]
    fn a_file_past_its_bound_does_not_read() {
        let file = std::env::temp_dir().join(format!("hive-launch-bound-{}", std::process::id()));
        fs::write(&file, "four").expect("written");
        let name = file.to_str().expect("a text");
        let read = [3, 4, 5].map(|most| Disk.bytes(name, most).ok());
        fs::remove_file(&file).expect("the file of the test is taken away");
        let whole = Some(b"four".to_vec());
        assert_eq!(read, [None, whole.clone(), whole], "Disk::bytes: {SEARCH}");
    }

    /// A link is said as itself on a real disk, also one that leads to nothing, and never followed.
    #[test]
    fn a_link_on_the_disk_is_said_as_a_link() {
        let folder = std::env::temp_dir().join(format!("hive-launch-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let (near, gone) = (folder.join("near"), folder.join("gone"));
        for made in [&near, &gone] {
            fs::create_dir_all(made).expect("a folder is made");
        }
        fs::write(folder.join("file"), "text").expect("written");
        for (target, link) in [(&near, "link"), (&gone, "dangling")] {
            let link = folder.join(link);
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, link).expect("a link is made");
            #[cfg(windows)]
            {
                let made = std::process::Command::new("cmd")
                    .args(["/D", "/C", "mklink", "/J"])
                    .args([&link, target])
                    .output()
                    .expect("mklink runs");
                assert!(made.status.success(), "a junction is made: {made:?}");
            }
        }
        fs::remove_dir(&gone).expect("the folder is taken away");
        let stands = |name: &str| Disk.stands(folder.join(name).to_str().expect("a text"));
        for link in ["link", "dangling"] {
            let said = stands(link);
            assert!(
                matches!(said, Stands::Link(_)),
                "{link}: {said:?}, Disk::stands: {SEARCH}"
            );
        }
        for (name, said) in [
            ("near", Stands::Folder),
            ("file", Stands::File),
            ("gone", Stands::Nothing),
        ] {
            assert_eq!(stands(name), said, "{name}, Disk::stands: {SEARCH}");
        }
        fs::remove_dir_all(&folder).expect("the folder of the test is taken away");
    }

    #[test]
    fn the_search_goes_up_and_asks_no_automounter_for_a_machine() {
        let whole = [
            (
                "/srv/wt/.git",
                Put::File("gitdir: /srv/main/.git/worktrees/wt"),
            ),
            ("/srv/wt/app/src", Put::Folder),
            (
                "/srv/main/.git/worktrees/wt/commondir",
                Put::File("../..\n"),
            ),
            ("/net/cedar/plain/src", Put::Folder),
        ];
        let away = [(
            "/srv/wt/.git",
            Put::File("gitdir: /net/cedar/main/.git/worktrees/wt"),
        )];
        let process = [("/srv/wt/.git", Put::File("gitdir: /proc/self/cwd"))];
        for system in [System::Linux, System::MacOs] {
            holds(
                system,
                "/srv/wt/app/src",
                &whole,
                &[],
                Found::Root("/srv/main"),
            );
            holds(system, "/srv/wt/app/src", &whole, &away, Found::Elsewhere);
            holds(system, "/srv/plain", &whole, &[], Found::None);
        }
        holds(System::Linux, "/srv/wt", &whole, &process, Found::Elsewhere);
        let files = Noted {
            system: System::Linux,
            resolves: true,
            put: whole.into_iter().collect(),
            asked: RefCell::default(),
            looks: Cell::default(),
            unanswered: None,
        };
        let root = root_on(&files, Path::new("/net/cedar/plain/src"));
        assert!(matches!(root, Ok(None)), "{root:?}: {SEARCH}");
        let asked = files.asked.borrow();
        assert!(
            !asked.iter().any(|path| path == "/net/.git"),
            "{asked:?}: {SEARCH}"
        );
    }
}
