//! Where a checkout lies in git, as far as the checkout itself says it.
//!
//! A worktree holds a file `.git` in place of the folder that a main checkout has, and the file
//! names what git keeps of the worktree: `gitdir: <main checkout>/.git/worktrees/<name>`. The text
//! is all that is read. Nothing is asked of the place that it names, as nothing is asked of where a
//! link of a repository leads (the module doc of `crate::file`, # Links), so no repository makes
//! Hive contact a node or wait.
//!
//! So this is what a checkout says of itself, and nobody holds it against the repository. That is
//! enough for what follows from it: the project file of a worktree gives way to one of its main
//! checkout ([`Lies::gives_way_to`]). A checkout that names a repository which is not its own takes
//! its own file out and no other. What grants something asks both sides, and not this module.
//!
//! Every file `.git` at or above the checkout counts, also behind a nearer `.git`: a repository that
//! is made inside a worktree lies in the worktree still. A repository with no main checkout names
//! none, as a bare one, and so does the module of a repository, whose file names `.git/modules/`.
//! Neither does a repository that is kept in a folder of another name than `.git`.
//!
//! A folder is one of a main checkout where the nearest `.git` at or above it, of any kind, is that of
//! the main checkout. So a repository, a module or a worktree that lies inside of a main checkout is a
//! checkout of its own, and no worktree beside it gives way to its files.
//!
//! A session writes the file `.git` of its own checkout, and the daemon reads it while others wait. So a
//! file of more than [`MOST`] bytes names nothing and is not read, and the work on a text grows with its
//! length alone.

use std::path::Path;

use hive_core::place::{Folder, Spelling, System};

use super::{Checkout, Files, Standing, text_of};

/// The name of the file or the folder by which git knows a checkout.
const GIT: &str = ".git";
/// The folder below it in which git keeps a folder for each worktree.
const WORKTREES: &str = "worktrees";

/// The longest file `.git` that is read, in bytes. Git writes one line there, with one path.
const MOST: u64 = 4_096;

/// Where a checkout lies.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Lies {
    /// The checkout, by its canonical path.
    at: Spelling,
    /// The nearest folder at or above it that holds a `.git` of any kind: the checkout that git knows it
    /// by. `None` where it lies in none.
    top: Option<Spelling>,
    /// The main checkouts that the files `.git` at and above it name, nearest first.
    mains: Vec<Spelling>,
}

impl Lies {
    /// Where the checkout lies, or `None` where its path is no text, and where it is not known to
    /// be there, so that nothing is asked of it.
    pub(crate) fn of(files: &dyn Files, checkout: &Checkout) -> Option<Self> {
        if checkout.is_there() != Some(true) {
            return None;
        }
        let canonical = checkout.canonical();
        let mut lies = Self {
            at: spelt(canonical)?,
            top: None,
            mains: Vec::new(),
        };
        let above = canonical.ancestors();
        for folder in above.filter(|above| !above.as_os_str().is_empty()) {
            let file = folder.join(GIT);
            let Ok(standing) = files.standing(&file) else {
                continue;
            };
            if lies.top.is_none() {
                lies.top = spelt(folder);
            }
            let named = named_by(files, &file, &standing);
            lies.mains
                .extend(named.and_then(|named| main_of(&spelt(folder)?, &named)));
        }
        Some(lies)
    }

    /// Adds what `now`, read of the same checkout later, says besides: main checkouts, and the folder by
    /// which git knows it where none was known.
    pub(crate) fn learn(&mut self, now: Self) {
        if self.top.is_none() {
            self.top = now.top;
        }
        for main in now.mains {
            if !self.mains.iter().any(|known| known.key() == main.key()) {
                self.mains.push(main);
            }
        }
    }

    /// The key of its folder, by which it is compared with one that a file names ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        self.at.key()
    }

    /// The key of the checkout that git knows it by.
    pub(crate) fn top(&self) -> Option<&str> {
        self.top.as_ref().map(Spelling::key)
    }

    /// The keys of the main checkouts to whose files its own give way. It is no worktree of the main
    /// checkout in which it lies itself, whatever a file `.git` above that one names.
    pub(crate) fn mains(&self) -> impl Iterator<Item = &str> {
        let mains = self.mains.iter().map(Spelling::key);
        mains.filter(|main| self.top() != Some(*main))
    }

    /// Whether it lies in a worktree, and `other` in the main checkout of that worktree.
    pub(crate) fn gives_way_to(&self, other: &Self) -> bool {
        self.mains().any(|main| other.top() == Some(main))
    }
}

/// The key of a folder of this node that a file names.
pub(crate) fn key_of(folder: &Folder) -> String {
    Spelling::of(System::here(), folder).key().to_owned()
}

/// The spelling of a path on this node, or `None` where it is no text.
fn spelt(path: &Path) -> Option<Spelling> {
    let folder = Folder::new(path.to_str()?).ok()?;
    Some(Spelling::of(System::here(), &folder))
}

/// What the file `.git` at `file`, where `standing` stands, names: `None` where it is no file, is longer
/// than [`MOST`] or names nothing.
fn named_by(files: &dyn Files, file: &Path, standing: &Standing) -> Option<String> {
    let is_short = |length: u64| length <= MOST;
    if !matches!(standing, Standing::File(stamp) if is_short(stamp.len)) {
        return None;
    }
    let bytes = files.read_here(file).ok()?;
    // It may have grown since it was asked.
    if !u64::try_from(bytes.len()).is_ok_and(is_short) {
        return None;
    }
    let text = text_of(&bytes).ok()?;
    // Git reads the first line, without the white space at its end.
    let named = text.lines().next()?.strip_prefix("gitdir: ")?;
    Some(named.trim_end().to_owned())
}

/// The main checkout of the worktree at `top`, whose file `.git` names `named`: the folder above
/// `.git/worktrees/<name>`, or `None` where the text names no such place. A text that is not written
/// whole starts at `top`. That is a canonical path, so each `..` at the start of the text leaves a
/// folder and never a link.
///
/// Names are cut off the end of a text, and no list of the folders above is made: a text of many short
/// names would make one that grows with the square of its length.
fn main_of(top: &Spelling, named: &str) -> Option<Spelling> {
    let system = top.system();
    let separators: &[char] = match system {
        System::Windows => &['\\', '/'],
        System::MacOs | System::Linux => &['/'],
    };
    let cut = |text| cut(text, separators);
    let on_a_drive = system == System::Windows && named.chars().nth(1) == Some(':');
    let text = if on_a_drive || named.starts_with(separators) {
        named.to_owned()
    } else {
        let names = || named.split(separators).filter(|name| !name.is_empty());
        let up = names().take_while(|name| *name == "..").count();
        let mut from = top.text();
        for _ in 0..up {
            from = cut(from)?.0;
        }
        let below: Vec<&str> = names().skip(up).collect();
        format!("{from}/{}", below.join("/"))
    };
    let kept = Spelling::of(system, &Folder::new(text).ok()?);
    // Where a `..` within a text leads, only the file system of macOS or Linux tells.
    if system != System::Windows && kept.text().split('/').any(|name| name == "..") {
        return None;
    }
    let (above, _) = cut(kept.text())?;
    let (above, worktrees) = cut(above)?;
    let (main, git) = cut(above)?;
    if worktrees != WORKTREES || git != GIT {
        return None;
    }
    // With a separator at its end the root of a system or of a drive stays one.
    let main = Folder::new(format!("{main}/")).ok()?;
    Some(Spelling::of(system, &main))
}

/// The folder above a path and its last name, or `None` where the text holds none.
fn cut<'a>(text: &'a str, separators: &[char]) -> Option<(&'a str, &'a str)> {
    let parts = text.rsplit_once(separators);
    parts.filter(|(_, name)| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::io;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    use std::sync::{Mutex, PoisonError};

    use super::*;
    use crate::file::{Disk, Item, Memory, Stamp};

    /// A folder as a system spells it.
    fn on(system: System, folder: &str) -> Spelling {
        let folder = Folder::new(folder).unwrap_or_else(|error| panic!("{folder}: {error}"));
        Spelling::of(system, &folder)
    }

    #[test]
    fn the_text_of_a_worktree_names_its_main_checkout_on_each_system() {
        for (system, top, named, main) in [
            // As git writes it on each system.
            (
                System::Windows,
                r"\\?\C:\dev\shop-wt",
                "C:/dev/shop/.git/worktrees/shop-wt",
                r"C:\dev\shop",
            ),
            (
                System::MacOs,
                "/private/tmp/shop-wt",
                "/tmp/Shop/.git/worktrees/shop-wt",
                "/private/tmp/shop",
            ),
            (
                System::Linux,
                "/srv/shop-wt",
                "/srv/shop/.git/worktrees/shop-wt",
                "/srv/shop",
            ),
            // With `worktree.useRelativePaths`, beside the main checkout and inside of it.
            (
                System::Windows,
                r"\\?\C:\dev\shop-wt",
                "../shop/.git/worktrees/shop-wt",
                r"c:\DEV\shop",
            ),
            (
                System::MacOs,
                "/Users/x/shop/.trees/one",
                "../../.git/worktrees/one",
                "/Users/x/shop",
            ),
            (
                System::Linux,
                "/srv/shop/.trees/one",
                "../../.git/worktrees/one",
                "/srv/shop",
            ),
            // On a share, on a drive as Git Bash spells it, and at the root of a drive.
            (
                System::Windows,
                r"\\?\UNC\server\share\wt",
                "//server/share/shop/.git/worktrees/wt",
                r"\\server\share\shop",
            ),
            (
                System::Windows,
                r"D:\wt",
                "/c/dev/shop/.git/worktrees/wt",
                r"C:\dev\shop",
            ),
            (System::Windows, r"D:\wt", "D:/.git/worktrees/wt", r"D:\"),
            (System::Linux, "/wt", "/.git/worktrees/wt", "/"),
        ] {
            let found = main_of(&on(system, top), named);
            let found = found.unwrap_or_else(|| panic!("{named} names a main checkout"));
            assert_eq!(found.key(), on(system, main).key(), "{system:?}: {named}");
        }
    }

    #[test]
    fn a_text_that_names_no_worktree_of_a_main_checkout_names_none() {
        for system in [System::Windows, System::MacOs, System::Linux] {
            for named in [
                "",
                "/srv/shop/.git",
                "/srv/shop/.git/modules/part",
                "/srv/shop.git/worktrees/one",
                "/srv/shop/.git/worktrees",
                "/srv/shop/.git/worktrees/one/two",
                "../../../../../../.git/worktrees/one",
                ".git/worktrees",
            ] {
                let found = main_of(&on(system, "/srv/one"), named);
                assert_eq!(found, None, "{system:?}: {named}");
            }
        }
        // Where `..` leaves a link, the letters name another folder than the file system.
        for system in [System::MacOs, System::Linux] {
            let named = "/srv/link/../shop/.git/worktrees/one";
            assert_eq!(main_of(&on(system, "/srv/one"), named), None);
        }
        // Linux holds `\` in a name, and tells the cases apart.
        for named in [
            r"/srv/shop\.git/worktrees/one",
            "/srv/shop/.GIT/worktrees/one",
        ] {
            assert_eq!(main_of(&on(System::Linux, "/srv/one"), named), None);
        }
    }

    fn write(files: &Memory, path: &str, text: &str) {
        files.write(Path::new(path), text.as_bytes());
    }

    /// Files of a memory, each a path and a text.
    fn memory(files: &[(&str, &str)]) -> Memory {
        let memory = Memory::new();
        for (path, text) in files {
            write(&memory, path, text);
        }
        memory
    }

    /// Files of which one path is a link, or is said to be shorter than it is, and which count what is
    /// asked of the files `.git`.
    struct Told {
        memory: Memory,
        /// A link by its path, and where it leads.
        link: (PathBuf, PathBuf),
        /// The length that every stamp gives, where one is set.
        length: Option<u64>,
        asked: AtomicUsize,
        read: AtomicUsize,
        /// Every path that something was asked of.
        paths: Mutex<BTreeSet<PathBuf>>,
    }

    impl Told {
        fn new(memory: Memory, link: (&str, &str), length: Option<u64>) -> Self {
            Self {
                memory,
                link: (link.0.into(), link.1.into()),
                length,
                asked: AtomicUsize::new(0),
                read: AtomicUsize::new(0),
                paths: Mutex::default(),
            }
        }

        fn note(&self, path: &Path) {
            let paths = self.paths.lock();
            paths
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path.to_owned());
        }

        /// How often a file `.git` was asked what it is, and how often one was read.
        fn counted(&self) -> (usize, usize) {
            (self.asked.load(Relaxed), self.read.load(Relaxed))
        }
    }

    impl Files for Told {
        fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
            self.note(folder);
            self.memory.items(folder)
        }

        fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
            self.note(file);
            let stamp = self.memory.stamp(file)?;
            Ok(stamp.map(|stamp| Stamp {
                len: self.length.unwrap_or(stamp.len),
                ..stamp
            }))
        }

        fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
            self.read.fetch_add(1, Relaxed);
            self.note(file);
            self.memory.read(&self.canonical(file)?)
        }

        fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
            self.note(path);
            let (link, to) = &self.link;
            let below = path.strip_prefix(link);
            Ok(below.map_or_else(
                |_| path.to_owned(),
                |below| to.components().chain(below.components()).collect(),
            ))
        }

        fn standing(&self, path: &Path) -> io::Result<Standing> {
            self.asked.fetch_add(1, Relaxed);
            self.note(path);
            if path == self.link.0 {
                return Ok(Standing::Link(self.link.1.clone()));
            }
            if let Some(stamp) = self.stamp(path)? {
                return Ok(Standing::File(stamp));
            }
            self.memory.standing(path)
        }
    }

    #[test]
    fn a_long_file_names_nothing_and_is_not_read() {
        let most = usize::try_from(MOST).unwrap_or(0);
        // Many short names, as they cost the most, and one of the longest text that counts.
        let of_length = |length: usize| {
            let (start, end) = ("gitdir: /work/shop", ".git/worktrees/wt\n");
            let between = "/".repeat(length - start.len() - end.len());
            format!("{start}{between}{end}")
        };
        let names = format!("gitdir: /{}.git/worktrees/wt\n", "a/".repeat(16_000));
        for (text, says, mains, counted) in [
            (&of_length(most), None, 1, (3, 1)),
            (&of_length(most + 1), None, 0, (3, 0)),
            (&names, None, 0, (3, 0)),
            // One that grew after it was asked is read, and names nothing either.
            (&names, Some(100), 0, (3, 1)),
        ] {
            let files = memory(&[("/work/wt/.git", text)]);
            let files = Told::new(files, ("/no", "/no"), says);
            let lies = Lies::of(&files, &Checkout::named(&files, Path::new("/work/wt")));
            let lies = lies.unwrap_or_else(|| panic!("a checkout"));
            assert_eq!(lies.mains.len(), mains, "{} bytes", text.len());
            assert_eq!(files.counted(), counted, "{} bytes", text.len());
        }
    }

    #[test]
    fn nothing_is_asked_of_the_place_that_a_text_names() {
        // On a share, on a device, on a drive, elsewhere on the node and by a way up.
        for named in [
            "//server/share/shop",
            r"\\server\share\shop",
            r"\\?\UNC\server\share\shop",
            r"\\.\pipe\shop",
            "Z:/shop",
            "/net/server/shop",
            "../../net/server/shop",
        ] {
            let text = format!("gitdir: {named}/.git/worktrees/wt\n");
            let files = Told::new(memory(&[("/work/wt/.git", &text)]), ("/no", "/no"), None);
            assert!(Lies::of(&files, &Checkout::named(&files, Path::new("/work/wt"))).is_some());
            let paths = files.paths.lock();
            let paths = paths.unwrap_or_else(PoisonError::into_inner);
            let of_the_checkout = ["/work/wt", "/work/wt/.git", "/work/.git", "/.git"];
            let of_the_checkout = of_the_checkout.map(PathBuf::from);
            assert_eq!(*paths, BTreeSet::from(of_the_checkout), "{named}");
        }
    }

    #[test]
    fn a_checkout_is_where_its_links_lead_and_a_link_at_git_names_nothing() {
        let files = || {
            memory(&[
                ("/work/shop/.git/HEAD", "ref: refs/heads/main\n"),
                ("/work/wt/.git", "gitdir: ../shop/.git/worktrees/wt\n"),
                ("/other/text", "gitdir: /work/shop/.git/worktrees/x\n"),
            ])
        };
        let main = lies(&files(), "/work/shop");
        // Named through a link, it is the worktree to which the link leads.
        let linked = Told::new(files(), ("/link", "/work"), None);
        let named = Lies::of(&linked, &Checkout::named(&linked, Path::new("/link/wt")));
        let named = named.unwrap_or_else(|| panic!("a checkout"));
        assert_eq!(named.key(), lies(&files(), "/work/wt").key());
        assert!(named.gives_way_to(&main));
        // A link in the place of the file is not followed. It is a `.git` all the same.
        let linked = Told::new(files(), ("/work/x/.git", "/other/text"), None);
        let named = Lies::of(&linked, &Checkout::named(&linked, Path::new("/work/x")));
        let named = named.unwrap_or_else(|| panic!("a checkout"));
        assert!(!named.gives_way_to(&main));
        assert_eq!(named.top(), Some(named.key()));
        assert_eq!(linked.counted().1, 0);
    }

    #[test]
    fn what_is_learnt_later_takes_nothing_away() {
        let files = memory(&[
            ("/work/shop/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/shop/lib/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/wt/.git", "gitdir: /work/shop/.git/worktrees/wt\n"),
        ]);
        let mut lib = lies(&files, "/work/shop/lib");
        let wt = lies(&files, "/work/wt");
        // The repository inside of the main checkout loses its `.git`, and is no part of that for it.
        files.remove(Path::new("/work/shop/lib/.git/HEAD"));
        let now = lies(&files, "/work/shop/lib");
        assert!(wt.gives_way_to(&now), "one that starts knows it as such");
        lib.learn(now);
        assert!(!wt.gives_way_to(&lib));
        // A folder that is made a repository is one from then on.
        let mut made = lies(&memory(&[]), "/work/shop");
        assert!(!wt.gives_way_to(&made));
        made.learn(lies(&files, "/work/shop"));
        assert!(wt.gives_way_to(&made));
    }

    /// Where a checkout of a memory lies.
    fn lies(files: &Memory, folder: &str) -> Lies {
        Lies::of(files, &Checkout::named(files, Path::new(folder)))
            .unwrap_or_else(|| panic!("{folder} is a text"))
    }

    #[test]
    fn a_folder_in_a_worktree_gives_way_to_each_folder_of_its_main_checkout_alone() {
        let files = memory(&[
            ("/work/shop/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/store/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/wt/.git", "gitdir: /work/shop/.git/worktrees/wt\r\n"),
            (
                "/work/shop/.trees/in/.git",
                "gitdir: ../../.git/worktrees/in\n",
            ),
            // What lies inside of the main checkout and is a checkout of its own: a repository, a module
            // and a worktree of another repository.
            ("/work/shop/lib/.git/HEAD", "ref: refs/heads/main\n"),
            ("/work/shop/part/.git", "gitdir: ../.git/modules/part\n"),
            (
                "/work/shop/.trees/other/.git",
                "gitdir: /work/store/.git/worktrees/other\n",
            ),
            // A repository that is made inside of a worktree hides none of it.
            ("/work/wt/made/.git/HEAD", "ref: refs/heads/main\n"),
            (
                "/work/wt/named/.git",
                "gitdir: /work/store/.git/worktrees/named\n",
            ),
        ]);
        let gives_way =
            |one: &str, other: &str| lies(&files, one).gives_way_to(&lies(&files, other));
        for worktree in [
            "/work/wt",
            "/work/wt/app",
            "/work/wt/made",
            "/work/wt/named",
            "/work/shop/.trees/in",
            "/work/shop/.trees/in/app",
        ] {
            for main in ["/work/shop", "/work/shop/app"] {
                assert!(gives_way(worktree, main), "{worktree} to {main}");
                assert!(!gives_way(main, worktree), "{main} to {worktree}");
            }
            // Neither to a worktree beside it nor to another repository, nor to a longer name.
            for other in [
                "/work/wt",
                "/work/shop/.trees/in",
                "/work/shop/.trees/other",
                "/work/shop/lib",
                "/work/shop/lib/app",
                "/work/shop/part",
                "/work/shop-two",
                "/work",
            ] {
                assert!(!gives_way(worktree, other), "{worktree} to {other}");
            }
            let named = worktree == "/work/wt/named";
            assert_eq!(gives_way(worktree, "/work/store"), named, "{worktree}");
        }
        assert!(!gives_way("/work/shop/app", "/work/shop"));
        // Nor does a file above the main checkout that names it change what lies in it.
        write(
            &files,
            "/work/.git",
            "gitdir: /work/shop/.git/worktrees/x\n",
        );
        assert!(!gives_way("/work/shop/app", "/work/shop"));
        assert!(gives_way("/work/wt", "/work/shop"));
    }

    #[test]
    fn a_folder_is_known_by_every_spelling_that_the_text_tells() {
        let is = |system: System, at: &str, folder: &str| {
            on(system, at).key() == on(system, folder).key()
        };
        assert!(is(System::Windows, r"\\?\C:\dev\shop", "c:/Dev/shop/"));
        assert!(is(System::MacOs, "/private/tmp/shop", "/tmp/Shop"));
        assert!(is(System::Linux, "/srv/shop", "/srv//shop/"));
        assert!(!is(System::Linux, "/srv/shop", "/srv/Shop"));
        assert!(!is(System::Windows, r"\\?\C:\dev\shop", "C:/dev"));
    }

    #[test]
    fn a_worktree_on_the_disk_is_known_by_its_file_alone() {
        let home = hive_testkit::runner::home::Home::new("registry-git");
        let home = home.unwrap_or_else(|error| panic!("{error}"));
        let folder = home.folder();
        let made = |path: &str| {
            let names = path.split('/');
            let made: PathBuf = names.fold(folder.to_owned(), |at, name| at.join(name));
            std::fs::create_dir_all(&made).unwrap_or_else(|error| panic!("{error}"));
            made
        };
        let (main, tree) = (made("shop"), made("wt/app"));
        made("shop/.git");
        // Git writes the path of the main checkout with every link followed, and with `/`.
        let real = std::fs::canonicalize(&main).unwrap_or_else(|error| panic!("{error}"));
        let real = real
            .display()
            .to_string()
            .replace(r"\\?\", "")
            .replace('\\', "/");
        let of = |checkout: &Path| {
            Lies::of(&Disk, &Checkout::named(&Disk, checkout))
                .unwrap_or_else(|| panic!("{} is a text", checkout.display()))
        };
        // The place that the file names is not there, and nothing is asked of it.
        std::fs::write(
            folder.join("wt").join(".git"),
            format!("gitdir: {real}/.git/worktrees/wt\n"),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert!(of(&tree).gives_way_to(&of(&main)));
        assert!(!of(&main).gives_way_to(&of(&tree)));
    }
}
