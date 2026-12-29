//! The file system of the node that the daemon runs on, read with the standard library alone.
//!
//! - Windows: `canonicalize` is the final path of a handle to the folder, which follows symbolic
//!   links, junctions, drives of `subst`, mapped drives and short names, and gives each name in
//!   its true case. The prefix `\\?\` is taken away, and `\\?\UNC\` read as `\\`. No file id is
//!   read, which would need code that is not safe.
//! - macOS: `canonicalize` is `realpath`, which follows links and gives `/private` before `/var`,
//!   `/tmp` and `/etc`. A key of macOS has no case, so the case of the names that it gives
//!   changes no key, and the tests hold keys and not texts.
//! - Linux: `canonicalize`, and the source of the folder by `/proc/self/mountinfo`.
//!
//! A relative folder is not resolved: it is relative to the folder of the program that reported
//! it, which the daemon does not know, and not to the daemon's own.
//!
//! What the files of git name is asked for beside the file that names it alone (the module doc of
//! [`places`](super), A folder that a file names), and only a regular file of at most [`MOST_BYTES`] is
//! read, without waiting, so that a pipe in its place holds nobody.

use std::io;
use std::path::{Path, PathBuf};

use hive_core::place::links::{Stands, Way};
use hive_core::place::{Folder, Spelling, System};

use super::{Resolution, Resolve};

/// The most bytes that are read of a `.git` file or a `commondir`: a folder of the most characters, each
/// of the most bytes, with what stands before it.
pub const MOST_BYTES: u64 = 4 * Folder::MOST as u64 + 64;

/// The file system of this node.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Disk;

impl Resolve for Disk {
    fn system(&self) -> System {
        System::here()
    }

    /// Spells the folder by the rules of this system first, so that `/c/src` of Git Bash is read as
    /// `C:\src`, then asks the file system for the spelled text ([`canonical`]) and spells what it
    /// gives. A folder of a drive seen through WSL is that folder of the drive where both show the
    /// same files (`same_files`, on Windows), as it is spelled and again as it resolves: the
    /// server of WSL may read a folder whose final path it does not give. A resolved folder that
    /// is not Unicode text is recorded as not resolved, and so is a folder that the spelling
    /// leaves relative.
    fn resolve(&self, folder: &Folder) -> Resolution {
        self.resolve_where(folder, &|_| true)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        let system = System::here();
        let spelled = Spelling::of(system, folder);
        if !Path::new(spelled.text()).is_absolute() {
            return Resolution::default();
        }
        let Some(resolved) = resolved(system, &spelled, may) else {
            return Resolution::default();
        };
        let (checkout, repository) = checkout_of(self, &Spelling::of(system, &resolved)).unzip();
        Resolution {
            source: source(&resolved),
            resolved: Some(resolved),
            checkout,
            repository,
        }
    }

    /// Below the server of WSL a link is followed: it leads through the file system of a distribution
    /// of this node, whose links Windows does not read as text.
    fn stands(&self, path: &str) -> Stands {
        let asked = if path.starts_with(r"\\wsl.localhost\") {
            std::fs::metadata(path)
        } else {
            std::fs::symlink_metadata(path)
        };
        let nothing = [io::ErrorKind::NotFound, io::ErrorKind::NotADirectory];
        match asked {
            Ok(metadata) if metadata.file_type().is_symlink() => std::fs::read_link(path)
                .ok()
                .and_then(|text| text.to_str().map(str::to_owned))
                .map_or(Stands::Other, Stands::Link),
            Ok(metadata) if metadata.is_dir() => Stands::Folder,
            Ok(metadata) if metadata.is_file() => Stands::File,
            Err(error) if nothing.contains(&error.kind()) => Stands::Nothing,
            Ok(_) | Err(_) => Stands::Other,
        }
    }
}

/// What the search for a checkout asks of a file system, so that a test holds what it asks.
trait Asked {
    /// What stands at a path ([`Resolve::stands`]).
    fn stands(&self, path: &str) -> Stands;
    /// The first line of a regular file, without the white space at its end, as git reads its own files.
    fn line(&self, path: &str) -> Option<String>;
    /// A folder as the file system resolves it, spelled.
    fn folder(&self, path: &str) -> Option<Folder>;
}

impl Asked for Disk {
    fn stands(&self, path: &str) -> Stands {
        Resolve::stands(self, path)
    }

    fn line(&self, path: &str) -> Option<String> {
        let bytes = first_bytes(Path::new(path)).ok()?;
        let line = bytes.split(|byte| *byte == b'\n').next()?;
        Some(std::str::from_utf8(line).ok()?.trim_end().to_owned())
    }

    fn folder(&self, path: &str) -> Option<Folder> {
        spelled_folder(System::here(), &canonical(Path::new(path))?)
    }
}

/// The first [`MOST_BYTES`] of a regular file. The open does not wait, and the handle says whether it is a
/// file, so that a name which changed since it was asked what it is holds nobody either. On macOS and
/// Linux it follows no link at the last name. On Windows it is the plain open, since a store such as
/// OneDrive keeps a file behind a mark of the kind that a link is too, and hands over its bytes to that
/// open alone.
fn first_bytes(file: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    let mut options = std::fs::OpenOptions::new();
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
    opened.take(MOST_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The folder as the file system resolves it, spelled by the rules of this system: `None` where it
/// does not resolve, as where it is gone or is no folder. On Windows it is given without the
/// prefix `\\?\`, and `\\?\UNC\server\share` as `\\server\share`.
pub fn canonical(folder: &Path) -> Option<PathBuf> {
    let resolved = std::fs::canonicalize(folder).ok()?;
    if !std::fs::metadata(&resolved).ok()?.is_dir() {
        return None;
    }
    Some(without_verbatim(resolved))
}

/// The top of the checkout that holds a resolved folder, and the common folder of its repository:
/// the nearest folder at or above it that holds `.git`. A `.git` folder is the common folder. A
/// `.git` file names the folder of its worktree (`gitdir: <folder>`, relative to the file's
/// folder where it is not absolute), and the common folder is what that folder's `commondir`
/// names, relative to it, or that folder itself where it holds no `commondir`, as for a module of
/// git. `None` where no folder above holds `.git`, or what it names does not read. The common
/// folder is given resolved ([`canonical`]), and the top as the folder above the one given.
///
/// Whoever writes to the checkout writes these files, and may put a link in their place. So each path is
/// asked for beside the folder of the file that names it alone, one link at a time ([`Spelling::way`]): a
/// repository that lies on another machine than its checkout is none here. And each folder is taken only
/// where the disk said that a folder stands there. Of a name for which it gave no answer nobody knows
/// whether it is a link, and what asks for the whole path follows one. So `None` says as well that nobody
/// knows the repository.
///
/// A folder below a name that Windows reads in two ways has none either. The folder is given as plain
/// text, and what opens it later by that text may open the other folder.
fn checkout_of(files: &dyn Asked, resolved: &Spelling) -> Option<(Folder, Folder)> {
    // The search ends here and does not go on above such a name: what stands there is another checkout.
    if !resolved.may_be_asked(resolved) {
        return None;
    }
    let stands = |path: &str| files.stands(path);
    let (top, dot_git) = resolved
        .ancestors()
        .into_iter()
        .filter_map(|folder| folder.from_here(".git").map(|dot_git| (folder, dot_git)))
        // Below an automounted folder every name is a machine, `.git` too.
        .filter(|(folder, dot_git)| dot_git.may_be_asked(folder))
        .find(|(_, dot_git)| !matches!(stands(dot_git.text()), Stands::Nothing))?;
    let leads = |path: &Spelling| path.way(&top, &stands);
    let common = match leads(&dot_git) {
        Way::To(folder, Stands::Folder) => folder,
        Way::To(file, Stands::File) => {
            let line = files.line(file.text())?;
            let named = line.strip_prefix("gitdir: ")?;
            let Way::To(worktree, Stands::Folder) = leads(&top.from_here(named)?) else {
                return None;
            };
            match leads(&worktree.from_here("commondir")?) {
                Way::To(file, Stands::File) => {
                    let common = worktree.from_here(&files.line(file.text())?)?;
                    let Way::To(common, Stands::Folder) = common.way(&worktree, &stands) else {
                        return None;
                    };
                    common
                }
                Way::Nothing => worktree,
                Way::To(..) | Way::Elsewhere => return None,
            }
        }
        Way::To(..) | Way::Nothing | Way::Elsewhere => return None,
    };
    Some((top.folder().ok()?, files.folder(common.text())?))
}

/// Whether a folder of a drive and the same folder seen through WSL show the same files: each
/// reads, holds the same names, and each name was last written in the same second, read through
/// both.
pub fn same_files(drive: &Path, through_wsl: &Path) -> bool {
    match (written(drive), written(through_wsl)) {
        (Some(one), Some(other)) => one == other,
        _ => false,
    }
}

/// Each name that a folder holds, with the second at which it was last written: `None` where the
/// folder or any of them does not read.
fn written(folder: &Path) -> Option<std::collections::BTreeMap<std::ffi::OsString, i128>> {
    let mut names = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(folder).ok()? {
        let entry = entry.ok()?;
        let at = second(entry.metadata().ok()?.modified().ok()?);
        names.insert(entry.file_name(), at);
    }
    Some(names)
}

/// The whole seconds from the epoch of Unix to a time, down to the second before it.
fn second(time: std::time::SystemTime) -> i128 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => i128::from(after.as_secs()),
        Err(before) => {
            let before = before.duration();
            -i128::from(before.as_secs()) - i128::from(before.subsec_nanos() > 0)
        }
    }
}

/// The source of a resolved folder by the mount table of this node.
#[cfg(target_os = "linux")]
pub fn source_of(resolved: &str) -> Option<String> {
    let table = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    hive_core::place::mounts::Mounts::read(&table).source(resolved)
}

/// The source of a resolved folder where the node is Linux, and none elsewhere.
fn source(resolved: &Folder) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        source_of(resolved.as_str())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = resolved;
        None
    }
}

/// A folder of the file system spelled by the rules of the system: `None` where its text is not
/// Unicode or spells as no folder.
fn spelled_folder(system: System, folder: &Path) -> Option<Folder> {
    let folder = Folder::new(folder.to_str()?).ok()?;
    Spelling::of(system, &folder).folder().ok()
}

/// The folder that an absolute spelling resolves to, spelled: the folder of a drive that it shows
/// through WSL, as it is spelled or as it resolves, where `may` lets that folder be asked for, and
/// otherwise what [`canonical`] gives.
fn resolved(system: System, spelled: &Spelling, may: &dyn Fn(&Folder) -> bool) -> Option<Folder> {
    if let Some(drive) = drive_through_wsl(spelled.text(), may) {
        return Some(drive);
    }
    let resolved = spelled_folder(system, &canonical(Path::new(spelled.text()))?)?;
    Some(drive_through_wsl(resolved.as_str(), may).unwrap_or(resolved))
}

/// A folder of a drive seen through WSL, spelled `\\wsl.localhost\<distro>\mnt\<letter>\...`, as
/// that folder of the drive, where `may` lets it be asked for, it resolves, and [`same_files`] holds
/// for the two. `None` for any other folder, and where the two differ or one does not read.
fn drive_through_wsl(spelled: &str, may: &dyn Fn(&Folder) -> bool) -> Option<Folder> {
    let shown = shown_through_wsl(spelled).filter(|drive| may(drive))?;
    let drive = canonical(Path::new(shown.as_str()))?;
    if !same_files(&drive, Path::new(spelled)) {
        return None;
    }
    spelled_folder(System::Windows, &drive)
}

/// The folder of a drive that a folder shows by its text, `\\wsl.localhost\<distro>\mnt\<letter>\...`,
/// or `None` for any other. No other system spells a folder so.
fn shown_through_wsl(spelled: &str) -> Option<Folder> {
    let below = spelled.strip_prefix(r"\\wsl.localhost\")?;
    let mut names = below.split('\\');
    let _distro = names.next().filter(|distro| !distro.is_empty())?;
    if names.next()? != "mnt" {
        return None;
    }
    let &[letter] = names.next()?.as_bytes() else {
        return None;
    };
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let names: Vec<&str> = names.filter(|name| !name.is_empty()).collect();
    let letter = char::from(letter.to_ascii_uppercase());
    Folder::new(format!(r"{letter}:\{}", names.join(r"\"))).ok()
}

/// A path that `canonicalize` gave, without the prefix `\\?\` of Windows: `\\?\C:\...` as
/// `C:\...` and `\\?\UNC\server\share\...` as `\\server\share\...`. Any other path is given as
/// it is.
#[cfg(windows)]
fn without_verbatim(path: PathBuf) -> PathBuf {
    use std::ffi::OsString;
    use std::path::{Component, Prefix};

    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path;
    };
    let mut plain = match prefix.kind() {
        Prefix::VerbatimDisk(letter) => PathBuf::from(format!("{}:\\", char::from(letter))),
        Prefix::VerbatimUNC(server, share) => {
            let mut start = OsString::from(r"\\");
            start.push(server);
            start.push(r"\");
            start.push(share);
            start.push(r"\");
            PathBuf::from(start)
        }
        _ => return path,
    };
    for component in components {
        if !matches!(component, Component::RootDir) {
            plain.push(component.as_os_str());
        }
    }
    plain
}

/// A path that `canonicalize` gave, as it is: only Windows has a prefix to take away.
#[cfg(not(windows))]
fn without_verbatim(path: PathBuf) -> PathBuf {
    path
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use hive_core::strategy::config;
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::*;

    /// Where the search for a checkout is made.
    const SEARCH: &str = "checkout_of in crates/hive-store/src/ingest/places/disk.rs";

    /// What a test puts at a path.
    #[derive(Clone, Debug)]
    enum Put {
        Folder,
        File(String),
        Link(String),
        Pipe,
    }

    /// A file system of a test, of any system, which writes down each path that it is asked for in any
    /// way, and which has a folder wherever something is put below it.
    struct Files {
        system: System,
        put: BTreeMap<String, Put>,
        asked: RefCell<Vec<String>>,
        /// How many times it was asked what stands at a path.
        looks: Cell<usize>,
        /// Which of those questions gets no answer, where one does not.
        unanswered: Option<usize>,
    }

    impl Files {
        fn new(system: System, put: impl IntoIterator<Item = (String, Put)>) -> Self {
            Self {
                system,
                put: put.into_iter().collect(),
                asked: RefCell::default(),
                looks: Cell::default(),
                unanswered: None,
            }
        }

        fn at(&self, path: &str) -> Option<Put> {
            self.asked.borrow_mut().push(path.to_owned());
            let separator = if self.system == System::Windows {
                '\\'
            } else {
                '/'
            };
            let below = format!("{path}{separator}");
            let is_above = |one: &String| one.starts_with(&below);
            let above = || self.put.keys().any(is_above).then_some(Put::Folder);
            self.put.get(path).cloned().or_else(above)
        }

        /// The checkout of a folder and its repository, as text.
        fn checkout(&self, folder: &str) -> Option<(String, String)> {
            let folder = Spelling::of(self.system, &Folder::new(folder).expect("a folder"));
            let (top, common) = checkout_of(self, &folder)?;
            Some((top.as_str().to_owned(), common.as_str().to_owned()))
        }
    }

    impl Asked for Files {
        fn stands(&self, path: &str) -> Stands {
            let look = self.looks.replace(self.looks.get() + 1);
            match self.at(path) {
                _ if self.unanswered == Some(look) => Stands::Other,
                Some(Put::Folder) => Stands::Folder,
                Some(Put::File(_)) => Stands::File,
                Some(Put::Link(text)) => Stands::Link(text),
                Some(Put::Pipe) => Stands::Other,
                None => Stands::Nothing,
            }
        }

        fn line(&self, path: &str) -> Option<String> {
            match self.at(path) {
                Some(Put::File(text)) => Some(text.lines().next()?.trim_end().to_owned()),
                other => panic!("{path} is read, where {other:?} stands: {SEARCH}"),
            }
        }

        /// A link is followed, as every system does it. The one of a mounted volume is the folder itself.
        fn folder(&self, path: &str) -> Option<Folder> {
            match self.at(path)? {
                Put::Link(text) if !text.starts_with(r"\\?\Volume{") => self.folder(&text),
                Put::Folder | Put::Link(_) => Some(Folder::new(path).expect("a folder")),
                Put::File(_) | Put::Pipe => None,
            }
        }
    }

    fn file(text: &str) -> Put {
        Put::File(text.to_owned())
    }

    fn link(text: &str) -> Put {
        Put::Link(text.to_owned())
    }

    /// What stands in the files of a worktree at `C:\src\wt`, whose repository is at `C:\src\main\.git`,
    /// with some of it put in another way.
    fn windows(other: &[(&str, Put)]) -> Files {
        let worktree = r"C:\src\main\.git\worktrees\wt";
        let whole = [
            (
                r"C:\src\wt\.git",
                file("gitdir: C:/src/main/.git/worktrees/wt\n"),
            ),
            (r"C:\src\wt\app", Put::Folder),
            (r"C:\src\main\.git\config", file("")),
            (r"C:\src\main\.git\worktrees\wt\commondir", file("../..\n")),
            (
                r"\\birch\work\main\.git\worktrees\wt\commondir",
                file("../..\n"),
            ),
            (
                r"\\cedar\work\wt\.git",
                file("gitdir: //cedar/work/main/.git/worktrees/wt\n"),
            ),
            (
                r"\\cedar\work\main\.git\worktrees\wt\commondir",
                file("../..\n"),
            ),
            (worktree, Put::Folder),
        ];
        let put = whole.iter().chain(other);
        Files::new(
            System::Windows,
            put.map(|(at, put)| ((*at).to_owned(), put.clone())),
        )
    }

    #[test]
    fn a_checkout_finds_the_repository_that_its_files_name() {
        let found = |top: &str, common: &str| Some((top.to_owned(), common.to_owned()));
        let main = || found(r"C:\src\wt", r"C:\src\main\.git");
        let dot_git = r"C:\src\wt\.git";
        let commondir = r"C:\src\main\.git\worktrees\wt\commondir";
        for other in [
            vec![],
            vec![(dot_git, file("gitdir: ../main/.git/worktrees/wt"))],
            vec![(
                dot_git,
                file("gitdir: \\src\\main\\.git\\worktrees\\wt \r\nmore"),
            )],
            vec![(dot_git, file("gitdir: /c/src/main/.git/worktrees/wt\n"))],
            vec![(commondir, file("C:/src/main/.git\n"))],
            // The files and the folders on the way may be links, where they stay on this node.
            vec![
                (dot_git, link("dot")),
                (r"C:\src\wt\dot", file("gitdir: ../main/.git/worktrees/wt")),
            ],
            vec![
                (dot_git, file("gitdir: C:/l/worktrees/wt")),
                (r"C:\l", link(r"\??\C:\src\main\.git")),
            ],
        ] {
            let files = windows(&other);
            assert_eq!(
                files.checkout(r"C:\src\wt\app"),
                main(),
                "{other:?}: {SEARCH}"
            );
        }
        // A module of git has no commondir, and a checkout with a folder is its own repository.
        let module = windows(&[
            (dot_git, file("gitdir: ../main/.git/modules/wt\n")),
            (r"C:\src\main\.git\modules\wt\config", file("")),
        ]);
        let of_module = found(r"C:\src\wt", r"C:\src\main\.git\modules\wt");
        assert_eq!(module.checkout(r"C:\src\wt"), of_module);
        let own = found(r"C:\src\main", r"C:\src\main\.git");
        assert_eq!(windows(&[]).checkout(r"C:\src\main"), own);
        // The repository of a worktree stands wherever its commondir leads on this node, and may be a bare one.
        for (named, stands, common) in [
            (
                "../../../near",
                (r"C:\src\main\near", link(".git")),
                r"C:\src\main\.git",
            ),
            (
                "D:/main/.git",
                (r"D:\main\.git", Put::Folder),
                r"D:\main\.git",
            ),
            ("C:/src/far", (r"C:\src\far", link(r"D:\main")), r"D:\main"),
            ("D:/", (r"D:\", Put::Folder), r"D:\"),
            (
                "C:/src/volume",
                (r"C:\src\volume", link(r"\\?\Volume{0a1b}\")),
                r"C:\src\volume",
            ),
        ] {
            let files = windows(&[
                (commondir, file(named)),
                (r"D:\main\config", file("")),
                stands,
            ]);
            let of_worktree = found(r"C:\src\wt", common);
            assert_eq!(
                files.checkout(r"C:\src\wt\app"),
                of_worktree,
                "{named}: {SEARCH}"
            );
        }
        let bare = windows(&[
            (dot_git, file("gitdir: C:/src/shop.git/worktrees/wt\n")),
            (r"C:\src\shop.git\worktrees\wt\commondir", file("../..\n")),
        ]);
        let of_bare = found(r"C:\src\wt", r"C:\src\shop.git");
        assert_eq!(bare.checkout(r"C:\src\wt\app"), of_bare, "{SEARCH}");
        // A checkout on a share whose files name that share.
        let shared = found(r"\\cedar\work\wt", r"\\cedar\work\main\.git");
        assert_eq!(windows(&[]).checkout(r"\\cedar\work\wt"), shared);
    }

    #[test]
    fn a_file_of_git_that_names_another_machine_has_nothing_asked_there() {
        let dot_git = r"C:\src\wt\.git";
        let commondir = r"C:\src\main\.git\worktrees\wt\commondir";
        for other in [
            vec![(
                dot_git,
                file("gitdir: //birch/work/main/.git/worktrees/wt\n"),
            )],
            vec![(
                dot_git,
                file(r"gitdir: \\birch\work\main\.git\worktrees\wt"),
            )],
            vec![(
                dot_git,
                file(r"gitdir: \\?\UNC\birch\work\main\.git\worktrees\wt"),
            )],
            vec![(commondir, file("//birch/work/main/.git\n"))],
            vec![(dot_git, link(r"\\birch\work\main\.git"))],
            vec![(
                commondir,
                link(r"\\birch\work\main\.git\worktrees\wt\commondir"),
            )],
            vec![(r"C:\src\main\.git", link(r"\??\UNC\birch\work\main\.git"))],
            vec![(r"C:\src\main", link(r"\\cedar\work\main"))],
        ] {
            let files = windows(&other);
            assert_eq!(
                files.checkout(r"C:\src\wt\app"),
                None,
                "{other:?}: {SEARCH}"
            );
            let asked = files.asked.borrow();
            let away = asked.iter().find(|path| path.starts_with(r"\\"));
            assert_eq!(away, None, "{other:?}: {SEARCH}");
        }
        // The files of a checkout on a share name no other one, and none of the same server.
        for named in [
            "//birch/work/main/.git/worktrees/wt",
            "//cedar/home/main/.git/worktrees/wt",
        ] {
            let files = windows(&[(r"\\cedar\work\wt\.git", file(&format!("gitdir: {named}\n")))]);
            assert_eq!(
                files.checkout(r"\\cedar\work\wt"),
                None,
                "{named}: {SEARCH}"
            );
            let asked = files.asked.borrow();
            let own = |path: &String| path.starts_with(r"\\cedar\work\");
            assert!(asked.iter().all(own), "{named}: {asked:?}: {SEARCH}");
        }
        // Each file is judged by where it lies itself: one on this node names no share, though the
        // checkout lies there.
        let files = windows(&[
            (
                r"\\cedar\work\wt\.git",
                file("gitdir: C:/src/main/.git/worktrees/wt\n"),
            ),
            (commondir, file("//cedar/work/main/.git\n")),
        ]);
        assert_eq!(files.checkout(r"\\cedar\work\wt"), None, "{SEARCH}");
        let asked = files.asked.borrow();
        assert!(
            !asked
                .iter()
                .any(|path| path.starts_with(r"\\cedar\work\main")),
            "{asked:?}: {SEARCH}"
        );
        // What is no regular file is not read (`Files::line`).
        for at in [dot_git, commondir] {
            let files = windows(&[(at, Put::Pipe)]);
            assert_eq!(files.checkout(r"C:\src\wt"), None, "{at}: {SEARCH}");
        }
    }

    /// Whichever question of the search the disk leaves without an answer, a link that stands there is not
    /// followed, and no other folder is said to be the repository: nobody knows it then, or it is the one
    /// that it is.
    #[test]
    fn a_name_for_which_the_disk_gives_no_answer_is_followed_nowhere() {
        let commondir = r"C:\src\main\.git\worktrees\wt\commondir";
        let away = r"\\birch\work\main\.git";
        let main = Some((r"C:\src\wt".to_owned(), r"C:\src\main\.git".to_owned()));
        for (other, whole) in [
            (vec![], main.clone()),
            (vec![(commondir, file("C:/src/near"))], None),
            (
                vec![
                    (commondir, file("C:/src/away")),
                    (r"C:\src\away", link(away)),
                ],
                None,
            ),
            (
                vec![
                    (commondir, file("C:/src/near")),
                    (r"C:\src\near", link(r"C:\src\main\.git")),
                ],
                main,
            ),
        ] {
            let files = windows(&other);
            assert_eq!(
                files.checkout(r"C:\src\wt\app"),
                whole,
                "{other:?}: {SEARCH}"
            );
            let looks = files.looks.get();
            assert!(looks > 0, "the premise");
            for look in 0..looks {
                let files = Files {
                    unanswered: Some(look),
                    ..windows(&other)
                };
                let said = files.checkout(r"C:\src\wt\app");
                let asked = files.asked.borrow();
                let far = asked.iter().find(|path| path.starts_with(r"\\"));
                assert_eq!(far, None, "question {look} of {other:?}: {SEARCH}");
                assert!(
                    said.is_none() || said == whole,
                    "question {look} of {other:?} gives {said:?}: {SEARCH}"
                );
            }
        }
    }

    /// The search for a checkout goes up to the root, and asks no automounter for a machine that bears the
    /// name of the folder of git.
    #[test]
    fn the_search_for_a_checkout_names_no_machine_on_its_way_up() {
        let shop = "/net/cedar/work/shop";
        let files = Files::new(System::Linux, [(shop.to_owned(), Put::Folder)]);
        assert_eq!(files.checkout(shop), None);
        let asked = files.asked.borrow();
        assert_eq!(
            *asked,
            [
                "/net/cedar/work/shop/.git",
                "/net/cedar/work/.git",
                "/net/cedar/.git",
                "/.git"
            ],
            "{SEARCH}"
        );
    }

    /// Below a name that Windows reads in two ways a folder has no checkout: not its own, whose path may
    /// be read as another one, and never that of a folder above. Nothing is asked for. On macOS and Linux
    /// such a name is a name like any other.
    #[test]
    fn a_folder_below_a_name_of_two_ways_has_no_checkout_and_not_the_one_above() {
        for name in ["foo ", "foo..", "foo. "] {
            for (system, outer, separator) in [
                (System::Windows, r"C:\src\outer", '\\'),
                (System::Windows, r"\\cedar\work\outer", '\\'),
                (System::Windows, r"\\wsl.localhost\one\srv\outer", '\\'),
                (System::MacOs, "/srv/outer", '/'),
                (System::Linux, "/srv/outer", '/'),
            ] {
                let path = |names: &[&str]| {
                    let names = std::iter::once(&outer).chain(names).copied();
                    names.collect::<Vec<_>>().join(&separator.to_string())
                };
                let files = Files::new(
                    system,
                    [
                        path(&[".git"]),
                        path(&["foo", "shop", ".git"]),
                        path(&[name, "shop", ".git"]),
                        path(&[name, "plain"]),
                    ]
                    .map(|at| (at, Put::Folder)),
                );
                let found = |top: String| {
                    let common = format!("{top}{separator}.git");
                    Some((top, common))
                };
                let one_way = system != System::Windows;
                let own = found(path(&[name, "shop"])).filter(|_| one_way);
                let above = found(path(&[])).filter(|_| one_way);
                for (at, checkout) in [
                    (path(&[name, "shop"]), &own),
                    (path(&[name, "shop", "app"]), &own),
                    (path(&[name, "plain"]), &above),
                    (path(&[name]), &above),
                ] {
                    assert_eq!(
                        files.checkout(&at),
                        *checkout,
                        "{system:?}, {at:?}: {SEARCH}"
                    );
                }
                let asked = files.asked.take();
                assert!(one_way || asked.is_empty(), "{asked:?}: {SEARCH}");
                // Beside it, every folder has its own.
                let beside = path(&["foo", "shop"]);
                assert_eq!(files.checkout(&beside), found(beside.clone()), "{SEARCH}");
            }
        }
    }

    /// A path that the system does not answer for, as one that it cannot take, is not said to be gone: a
    /// `commondir` that nobody may read would leave the folder of the worktree as the repository.
    #[test]
    fn a_path_that_the_system_does_not_answer_for_is_not_said_to_be_gone() {
        let folder = std::env::temp_dir();
        let path = folder.to_str().expect("a text");
        assert_eq!(
            Resolve::stands(&Disk, &format!("{path}/a\0b")),
            Stands::Other
        );
    }

    /// A folder of a drive that is seen through WSL is asked for on that drive only where it may be. The
    /// tests ask no server of WSL, which a node may not have.
    #[test]
    fn a_folder_seen_through_wsl_is_asked_for_on_its_drive_where_it_may_be() {
        for (spelled, shown) in [
            (r"\\wsl.localhost\one\mnt\c\src\shop", Some(r"C:\src\shop")),
            (r"\\wsl.localhost\one\mnt\d", Some(r"D:\")),
            (r"\\wsl.localhost\one\mnt\cd\shop", None),
            (r"\\wsl.localhost\one\mnt\1", None),
            (r"\\wsl.localhost\one\srv\c\shop", None),
            (r"\\wsl.localhost\one\mnt", None),
            (r"\\cedar\one\mnt\c\shop", None),
            (r"C:\src\shop", None),
        ] {
            let folder = shown_through_wsl(spelled);
            assert_eq!(folder.as_ref().map(Folder::as_str), shown, "{spelled}");
            let asked = RefCell::new(Vec::new());
            let refuses = |drive: &Folder| {
                asked.borrow_mut().push(drive.as_str().to_owned());
                false
            };
            assert_eq!(drive_through_wsl(spelled, &refuses), None, "{spelled}");
            let shown: Vec<String> = shown.into_iter().map(str::to_owned).collect();
            assert_eq!(asked.into_inner(), shown, "{spelled}");
        }
    }

    /// Only a regular file is read, whatever took its place since it was asked what it is.
    #[test]
    fn a_folder_or_a_link_in_the_place_of_a_file_is_not_read() {
        let home = hive_testkit::runner::home::Home::new("disk-bytes").expect("a home of the test");
        let file = home.folder().join("commondir");
        std::fs::write(&file, "../..\n").expect("written");
        assert_eq!(first_bytes(&file).expect("a file is read"), b"../..\n");
        assert!(first_bytes(home.folder()).is_err(), "a folder is no file");
        let most = usize::try_from(MOST_BYTES).expect("a count of bytes");
        std::fs::write(&file, vec![b'x'; most + 1]).expect("written");
        let read = first_bytes(&file).expect("a file is read");
        assert_eq!(
            read.len(),
            most,
            "no more is read than the longest folder takes"
        );
        #[cfg(unix)]
        {
            let link = home.folder().join("link");
            std::os::unix::fs::symlink(&file, &link).expect("a link");
            assert!(first_bytes(&link).is_err(), "a link is not followed");
            let device = Path::new("/dev/null");
            assert!(first_bytes(device).is_err(), "a device is no file");
        }
    }

    /// A path as a file of git or a link names it: on this node, on a machine of the network, or from
    /// where it stands.
    fn named() -> impl Strategy<Value = String> {
        let absolute = select(vec![
            "/srv/",
            "/srv/main/.git/",
            "/net/",
            "/net/birch/",
            "/",
        ]);
        let start = prop_oneof![
            (0..3_usize).prop_map(|climbs| "../".repeat(climbs)),
            absolute.prop_map(str::to_owned),
        ];
        let names = select(vec![
            ".git",
            "main/.git",
            "worktrees/wt",
            "main",
            "wt",
            "birch/x",
            "net/birch/x",
            "",
            "..",
        ]);
        (start, names).prop_map(|(start, names)| format!("{start}{names}"))
    }

    proptest! {
        #![proptest_config(config())]

        /// Whatever the files of git and the links beside them name, nothing is asked of a machine of the
        /// network, or of another one than that of the checkout.
        #[test]
        fn no_file_of_git_has_another_machine_asked(
            texts in proptest::collection::vec((0..6_usize, any::<bool>(), named()), 1..6),
        ) {
            for root in ["/srv", "/net/cedar"] {
                let places = [".git", "wt/.git", "main/.git", "main/.git/worktrees/wt", "main/.git/worktrees/wt/commondir", "l"];
                let base = [
                    ("wt/app", Put::Folder),
                    ("wt/.git", file("gitdir: ../main/.git/worktrees/wt")),
                    ("main/.git/worktrees/wt/commondir", file("../..\n")),
                ];
                let drawn = texts.iter().map(|(at, is_link, text)| {
                    let text = text.replace("/srv", root);
                    let put = match is_link {
                        true => Put::Link(text),
                        false if places[*at] == ".git" || places[*at].ends_with("/.git") => Put::File(format!("gitdir: {text}")),
                        false => Put::File(text),
                    };
                    (places[*at], put)
                });
                let all = base.into_iter().chain(drawn).map(|(at, put)| (format!("{root}/{at}"), put));
                let files = Files::new(System::Linux, all);
                let _ = files.checkout(&format!("{root}/wt/app"));
                let asked = files.asked.borrow();
                for path in asked.iter() {
                    let own = root == "/net/cedar" && (path == root || path.starts_with("/net/cedar/"));
                    let away = path.starts_with("/net/") && !own;
                    prop_assert!(!away, "{} was asked of {:?}: {}", path, files.put, SEARCH);
                }
            }
        }
    }
}
