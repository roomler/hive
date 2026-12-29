//! A repository holds the folders of the checkouts, and a link of its own stands in the place of one, as after a pull.
//! The daemon follows it nowhere (`hive_registry::file::Whose`). The checkout is gone, and goes on to hold its
//! sessions as one in whose place nothing stands.

use std::sync::atomic::AtomicBool;

use hive_registry::file::{LinkOf, MARKS};

use super::a_link_in_its_place::{ALL, To, assert_waits};
use super::gone_with_its_folder::{Goes, Shop};
use super::*;

/// What a test does at each question about the files.
type AtEach = Box<dyn Fn() + Send>;

/// The disk, with each path of which something is asked. While it refuses, nobody may know whether a folder is one of a
/// repository.
#[derive(Default)]
pub(super) struct Followed {
    /// Those that the system follows to their end, or through which it goes to a name below.
    asked: Mutex<Vec<PathBuf>>,
    /// Those that are asked for as they are, so that a link there is not followed.
    named: Mutex<Vec<PathBuf>>,
    pub(super) refuses: AtomicBool,
    /// By which error it does, where not by that of what nobody may see.
    by: Mutex<Option<io::ErrorKind>>,
    /// A folder on another machine or in a distribution of WSL, and the one of the disk that plays it.
    played: (PathBuf, PathBuf),
    /// A path at which a link with this text stands, or of which the system says nothing now.
    says: Mutex<Option<(PathBuf, Option<PathBuf>)>>,
    at_each: Mutex<Option<AtEach>>,
}

/// A folder on another machine.
pub(super) const SHARE: &str = if cfg!(windows) {
    r"\\cedar\work"
} else {
    "/net/cedar/work"
};

/// The path in the form of Windows that every program has.
fn bare(path: &Path) -> PathBuf {
    let bare = path.to_str().and_then(|text| text.strip_prefix(r"\\?\"));
    bare.map_or_else(|| path.to_owned(), PathBuf::from)
}

/// Whether the path is one below a distribution of WSL, where Windows reads no link.
fn is_below_wsl(path: &Path) -> bool {
    path.starts_with(r"\\wsl.localhost\played")
}

impl Followed {
    /// The disk whose folder `real` is seen at `seen`.
    pub(super) fn seen(seen: &str, real: &Path) -> Self {
        let real = FilesOnDisk.canonical(real).expect("a folder");
        Self {
            played: (PathBuf::from(seen), bare(&real)),
            ..Self::default()
        }
    }

    /// The path on the disk. Nothing on another machine is asked for in earnest.
    fn real(&self, path: &Path) -> io::Result<PathBuf> {
        let (path, (seen, real)) = (bare(path), &self.played);
        if let Ok(rest) = path.strip_prefix(seen)
            && !seen.as_os_str().is_empty()
        {
            return Ok(real.join(rest));
        }
        let is_away =
            path.starts_with("/net") || path.to_str().is_some_and(|text| text.starts_with(r"\\"));
        if is_away {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(path)
    }

    fn back(&self, path: &Path) -> PathBuf {
        let (seen, real) = &self.played;
        let rest = bare(path);
        let rest = rest.strip_prefix(real).ok();
        let rest = rest.filter(|_| !seen.as_os_str().is_empty());
        rest.map_or_else(|| path.to_owned(), |rest| seen.join(rest))
    }

    /// The link at `path` has the text `text`, or nobody knows what stands there.
    pub(super) fn says(&self, path: &Path, text: Option<&str>) {
        let says = Some((path.to_owned(), text.map(PathBuf::from)));
        *self.says.lock().unwrap_or_else(PoisonError::into_inner) = says;
    }

    pub(super) fn refuses_by(&self, kind: io::ErrorKind) {
        *self.by.lock().unwrap_or_else(PoisonError::into_inner) = Some(kind);
        self.refuses.store(true, Ordering::SeqCst);
    }

    /// Each question about the files does this first.
    pub(super) fn at_each(&self, does: Option<AtEach>) {
        *self.at_each.lock().unwrap_or_else(PoisonError::into_inner) = does;
    }

    fn is_asked(&self) {
        let does = self.at_each.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(does) = &*does {
            does();
        }
    }

    pub(super) fn asked(&self) -> MutexGuard<'_, Vec<PathBuf>> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note(&self, path: &Path) {
        self.asked().push(path.to_owned());
    }

    /// Notes a question about the name itself, for which the system goes through the folder above.
    fn note_name(&self, path: &Path) {
        let mut named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        named.push(path.to_owned());
        self.note(path.parent().unwrap_or(path));
    }

    pub(super) fn forgets(&self) {
        self.asked().clear();
        let mut named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        named.clear();
    }

    /// What was asked behind the link `link`, which leads to the folder `there`.
    pub(super) fn behind(&self, link: &Path, there: &Path) -> Vec<PathBuf> {
        let plain = |path: &Path| PathBuf::from(text(path).as_str());
        let named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        let named = named.iter().map(|path| plain(path));
        let named = named.filter(|path| path.starts_with(plain(there)));
        let asked = self.asked();
        let asked = asked.iter().map(|path| plain(path));
        let asked =
            asked.filter(|path| path.starts_with(plain(link)) || path.starts_with(plain(there)));
        named.chain(asked).collect()
    }
}

impl Files for Followed {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.is_asked();
        self.note(folder);
        FilesOnDisk.items(&self.real(folder)?)
    }
    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.note(file);
        FilesOnDisk.stamp(&self.real(file)?)
    }
    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.is_asked();
        self.note(file);
        FilesOnDisk.read(&self.real(file)?)
    }
    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.note(path);
        let canonical = FilesOnDisk.canonical(&self.real(path)?)?;
        // The system says of a folder there by which path it was opened.
        Ok(if is_below_wsl(path) {
            path.to_owned()
        } else {
            self.back(&canonical)
        })
    }
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.note(folder);
        FilesOnDisk.entries(&self.real(folder)?)
    }
    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.is_asked();
        self.note_name(path);
        let is_mark = MARKS.iter().any(|mark| path.ends_with(mark));
        if is_mark && self.refuses.load(Ordering::SeqCst) {
            let by = *self.by.lock().unwrap_or_else(PoisonError::into_inner);
            return Err(by.unwrap_or(io::ErrorKind::PermissionDenied).into());
        }
        let says = self.says.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, says)) = &*says
            && at == path
        {
            let text = says.clone().ok_or(io::ErrorKind::TimedOut)?;
            return Ok(Standing::Link(text));
        }
        let is_above = |one: &Path| one != path && one.starts_with(path);
        if is_above(&self.played.0) || is_above(Path::new(SHARE)) {
            return Ok(Standing::Folder);
        }
        match FilesOnDisk.standing(&self.real(path)?)? {
            Standing::Link(_) if is_below_wsl(path) => {
                Err(io::Error::other("a link of a distribution"))
            }
            Standing::Link(text) => Ok(Standing::Link(self.back(&text))),
            stands => Ok(stands),
        }
    }
    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.is_asked();
        self.note_name(file);
        FilesOnDisk.read_here(&self.real(file)?)
    }
}

impl Resolve for Followed {
    fn system(&self) -> System {
        Disk.system()
    }
    fn resolve(&self, folder: &Folder) -> Resolution {
        self.note(Path::new(folder.as_str()));
        let Ok(real) = self.real(Path::new(folder.as_str())) else {
            return Resolution::default();
        };
        let mut said = Disk.resolve(&text(&real));
        for one in [&mut said.resolved, &mut said.checkout, &mut said.repository] {
            *one = (one.as_ref()).map(|one| text(&self.back(Path::new(one.as_str()))));
        }
        said
    }
    fn stands(&self, path: &str) -> Stands {
        self.note_name(Path::new(path));
        let Ok(real) = self.real(Path::new(path)) else {
            return Stands::Other;
        };
        if is_below_wsl(Path::new(path)) && real.is_dir() {
            return Stands::Folder;
        }
        match Disk.stands(text(&real).as_str()) {
            Stands::Link(led) => {
                Stands::Link(text(&self.back(Path::new(&led))).as_str().to_owned())
            }
            stands => stands,
        }
    }
}

/// The two checkouts of the shop in one repository, as folders of it.
pub(super) fn in_a_repository(name: &str) -> Shop {
    let mut shop = Shop::new(name);
    let git = shop.world.home.folder().join(".git");
    std::fs::create_dir(git).expect("the folder of a repository");
    shop.scan();
    shop
}

/// The checkout is gone and holds its first session before and after each start, whatever the link leads to.
#[test]
fn a_link_of_a_repository_ends_no_wait() {
    for to in [To::Clone, To::Copy, To::Plain, To::Deep, To::Nowhere] {
        for is_seen in [false, true] {
            for comes in ALL {
                let mut shop = in_a_repository("kept-pulled");
                shop.goes(Goes::Moves);
                if is_seen {
                    shop.scan();
                }
                shop.links(to);
                let of = format!("{to:?}, seen before: {is_seen}, {comes:?}");
                shop.scan();
                let gone = shop.went();
                assert!(gone.is_some(), "{of}: {RULE}");
                assert_waits(&mut shop, &format!("{of}, before the start"));
                for start in ["the first start", "the second"] {
                    shop.starts_as(comes);
                    assert_waits(&mut shop, &format!("{of}, {start}"));
                    assert_eq!(shop.went(), gone, "{of}, {start}: {RULE}");
                }
                unlink(&shop.shop);
                assert_waits(&mut shop, &format!("{of}, the link went"));
            }
        }
    }
}

/// No start makes what the link leads to a root, in whichever way it comes to the checkouts.
#[test]
fn a_link_of_a_repository_makes_nothing_a_root() {
    for to in [To::Clone, To::Copy, To::Plain, To::Deep, To::Nowhere] {
        for comes in ALL {
            let mut shop = in_a_repository("kept-pulled-root");
            shop.goes(Goes::Moves);
            shop.links(to);
            for start in ["the first start", "the second"] {
                shop.starts_as(comes);
                shop.scan();
                let of = format!("{to:?}, {comes:?}, {start}");
                let roots = shop.watching().registry().repositories();
                assert_eq!(roots, [shop.clone.clone()], "{of}: {RULE}");
                assert!(shop.went().is_some(), "{of}: {RULE}");
                assert!(shop.world.kept().contains(&shop.shop), "{of}: {RULE}");
            }
        }
    }
}

/// Neither a scan nor a start asks for anything behind the link, by the name of the checkout or by the one of the folder
/// to which it leads.
#[test]
fn nothing_is_asked_behind_a_link_of_a_repository() {
    for starts in [false, true] {
        let mut shop = in_a_repository("kept-pulled-asks");
        let asked = Arc::new(Followed::default());
        let start = |shop: &mut Shop| {
            shop.watching = None;
            let (files, places) = (Arc::clone(&asked), Arc::clone(&asked));
            shop.watching = Some(shop.world.start_on(files, places).0);
        };
        if starts {
            shop.watching = None;
        } else {
            start(&mut shop);
        }
        shop.goes(Goes::Moves);
        let there = shop.links(To::Copy).expect("it leads to a folder");
        asked.forgets();
        if starts {
            start(&mut shop);
        }
        for scan in 0..3 {
            shop.scan();
            let behind = asked.behind(&shop.shop, &there);
            assert!(behind.is_empty(), "{starts}, {scan}: {behind:?}: {RULE}");
        }
        assert!(shop.went().is_some(), "{starts}: {RULE}");
    }
}

/// The folder comes back, and the checkout is one again as it was.
#[test]
fn a_checkout_is_one_again_once_the_link_of_the_repository_went() {
    for starts in [false, true] {
        let mut shop = in_a_repository("kept-pulled-back");
        let since = shop.times().since;
        shop.goes(Goes::Moves);
        shop.links(To::Copy);
        shop.scan();
        if starts {
            shop.starts_again();
        }
        shop.scan();
        unlink(&shop.shop);
        let left = shop.world.home.folder().join("left");
        std::fs::rename(left, &shop.shop).expect("the folder comes back");
        shop.scan();
        assert_eq!(shop.times(), Times::from(since), "{starts}: {RULE}");
        let roots = shop.watching().registry().repositories();
        assert!(roots.contains(&shop.shop), "{starts}: {RULE}");
        assert!(shop.first_waits(), "{starts}: {RULE}");
    }
}

/// What the daemon says of a link of a repository in what it said at a scan.
fn of_the_link(said: Option<String>) -> Option<String> {
    let said = said?;
    let mut parts = said.split("; ");
    let part = parts.find(|part| part.contains("a link of a repository"))?;
    Some(part.to_owned())
}

/// The daemon says which checkout is not read, with the link and the repository: once as the link comes, at the first
/// scan of each start, and again where the folder came back between. Each checkout is said for itself.
#[test]
fn a_link_of_a_repository_is_said_once() {
    let mut shop = in_a_repository("kept-pulled-said");
    let repository = shop.world.home.folder().to_owned();
    let repository = FilesOnDisk.canonical(&repository).expect("a folder");
    // Windows has two forms of a path, and either may be said.
    let short = |said: &str| said.replace(r"\\?\", "");
    let line = |of: &Path| {
        let [of, repository] = [of, &repository].map(|path| short(text(path).as_str()));
        format!(
            "hive daemon: 1 checkouts are not read while a link of a repository is on the way to them, since Hive follows no such link. The first of them is {of}, behind the link {of} in the repository {repository}"
        )
    };
    let plain = |said: Option<String>| of_the_link(said).map(|said| short(&said));
    let own = shop.shop.clone();
    shop.goes(Goes::Moves);
    assert_eq!(plain(shop.scan()), None, "no link is there: {RULE}");
    let left = shop.world.home.folder().join("left");
    for _ in 0..2 {
        shop.links(To::Copy);
        assert_eq!(plain(shop.scan()), Some(line(&own)), "{RULE}");
        for _ in 0..12 {
            assert_eq!(plain(shop.scan()), None, "it is said: {RULE}");
        }
        unlink(&own);
        std::fs::rename(&left, &own).expect("the folder comes back");
        assert_eq!(plain(shop.scan()), None, "{RULE}");
        shop.goes(Goes::Moves);
    }
    shop.links(To::Copy);
    shop.scan();
    shop.starts_again();
    assert_eq!(
        plain(shop.scan()),
        Some(line(&own)),
        "after a start: {RULE}"
    );
    let clone = shop.clone.clone();
    std::fs::remove_dir_all(&clone).expect("the folder goes");
    link_to_folder(&left, &clone);
    assert_eq!(
        plain(shop.scan()),
        Some(line(&clone)),
        "the other one: {RULE}"
    );
    assert_eq!(plain(shop.scan()), None, "{RULE}");
}

/// Each link of each checkout is said once: another one on the way is news, and the line counts what is new alone.
#[test]
fn another_link_on_the_way_to_a_checkout_is_said_as_well() {
    let world = World::new("kept-pulled-links");
    let mut watching = world.start_on_disk().0;
    let behind = |links: &[(&str, &str)]| -> Linked {
        let of = |(checkout, link): &(&str, &str)| {
            let (link, repository) = (PathBuf::from(link), PathBuf::from("work"));
            (PathBuf::from(checkout), LinkOf { link, repository })
        };
        links.iter().map(of).collect()
    };
    for (links, says) in [
        (&[("a", "a")][..], Some("1 checkouts")),
        (&[("a", "a")], None),
        (&[("a", "above")], Some("1 checkouts")),
        (
            &[("a", "above"), ("b", "b"), ("c", "c")],
            Some("2 checkouts"),
        ),
        (&[("b", "b"), ("c", "c")], None),
        (&[], None),
        (&[("c", "c")], Some("1 checkouts")),
    ] {
        let said = watching.behind_links(behind(links));
        assert_eq!(
            said.is_some(),
            says.is_some(),
            "{links:?}: {said:?}: {RULE}"
        );
        let counts = said
            .zip(says)
            .is_none_or(|(said, says)| said.contains(says));
        assert!(counts, "{links:?}: {RULE}");
    }
}

/// Nobody may know whether the folder that holds the link is one of a repository, or the system says nothing of the
/// link. The checkout is not gone until somebody
/// knows it, and a start asks for nothing behind the link.
#[test]
fn a_checkout_is_not_gone_behind_a_link_of_which_nobody_knows_whose_it_is() {
    for (starts, of_the_link) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut shop = in_a_repository("kept-pulled-unknown");
        let asked = Arc::new(Followed::default());
        let start = |shop: &mut Shop| {
            shop.watching = None;
            let (files, places) = (Arc::clone(&asked), Arc::clone(&asked));
            shop.watching = Some(shop.world.start_on(files, places).0);
        };
        if !starts {
            start(&mut shop);
        }
        shop.goes(Goes::Moves);
        let there = shop.links(To::Copy).expect("it leads to a folder");
        asked.forgets();
        if of_the_link {
            asked.says(&shop.shop, None);
        } else {
            asked.refuses.store(true, Ordering::SeqCst);
        }
        if starts {
            start(&mut shop);
        }
        for scan in 0..3 {
            shop.scan();
            let behind = asked.behind(&shop.shop, &there);
            assert!(!starts || behind.is_empty(), "{scan}: {behind:?}: {RULE}");
            let watching = shop.watching.as_ref().expect("a daemon runs");
            let times = times(&watching.since, &shop.shop);
            let went = times.and_then(|times| times.went);
            assert!(went.is_none(), "{starts}, {scan}: {RULE}");
            assert!(shop.world.kept().contains(&shop.shop), "{starts}: {RULE}");
        }
        asked.refuses.store(false, Ordering::SeqCst);
        asked.says(Path::new("nowhere"), None);
        shop.passes(60_000);
        let (_, looks) = shop.watching().scan_and_ask();
        assert_eq!(looks.recv(), Err(mpsc::RecvError), "nobody sends");
        assert!(shop.went().is_some(), "{starts}: {RULE}");
    }
}

/// The checkout is gone already as nobody may know any more whose the link is. It stays gone, and nothing behind the
/// link is asked for the policies of a new snapshot either.
#[test]
fn a_checkout_that_is_gone_stays_so_where_nobody_knows_whose_the_link_is() {
    let mut shop = in_a_repository("kept-pulled-gone");
    let asked = Arc::new(Followed::default());
    let (files, places) = (Arc::clone(&asked), Arc::clone(&asked));
    shop.watching = None;
    shop.watching = Some(shop.world.start_on(files, places).0);
    shop.goes(Goes::Moves);
    let there = shop.links(To::Copy).expect("it leads to a folder");
    shop.scan();
    let gone = shop.went();
    assert!(gone.is_some(), "{RULE}");
    asked.forgets();
    asked.refuses.store(true, Ordering::SeqCst);
    shop.world.declare("clone", (SHOP, "store"), None);
    for _ in 0..2 {
        shop.scan();
        let behind = asked.behind(&shop.shop, &there);
        assert!(behind.is_empty(), "{behind:?}: {RULE}");
        assert_eq!(shop.went(), gone, "{RULE}");
    }
    assert!(shop.first_waits(), "{RULE}");
}

/// So it is over a start: the checkout is on no drive that is away, and the work of its project goes by the other one.
#[test]
fn a_checkout_that_is_gone_is_on_no_drive_where_nobody_knows_whose_the_link_is() {
    let mut shop = in_a_repository("kept-pulled-hidden");
    shop.goes(Goes::Moves);
    shop.links(To::Copy);
    shop.scan();
    let asked = Arc::new(Followed::default());
    asked.refuses.store(true, Ordering::SeqCst);
    shop.watching = None;
    let (watching, said) = shop.world.start_on(Arc::clone(&asked) as _, asked as _);
    shop.watching = Some(watching);
    assert_eq!(said.taken(), "", "{RULE}");
    assert!(shop.first_waits(), "{RULE}");
    assert!(!shop.waits(id(SHOP), shop.began), "{RULE}");
}

impl Shop {
    /// The daemon starts for this person, who has a home elsewhere.
    fn starts_for(&mut self, person: Option<PathBuf>, places: Arc<dyn Resolve>) {
        self.starts_by(person, Arc::new(FilesOnDisk), places);
    }

    pub(super) fn starts_by(
        &mut self,
        person: Option<PathBuf>,
        files: Arc<dyn Files>,
        places: Arc<dyn Resolve>,
    ) {
        self.watching = None;
        let (said, _lines) = Diagnostics::new();
        let clock = Arc::clone(&self.world.clock) as Arc<dyn Clock>;
        let started = Watching::load(&self.world.hive(), ids(), clock, files, places, person);
        let reader = Box::new(self.world.store.reader());
        let mut started = started.keeping(&said, || reader);
        started.keeping.as_mut().expect("it keeps them").within = ANSWERED;
        started.known();
        self.watching = Some(started);
    }
}

/// The person keeps their own folder as a repository. It is none for the links in it: one that comes while the daemon
/// runs leaves the checkout a root, and a start reads what it leads to.
#[test]
fn a_link_in_the_folder_of_the_person_is_followed_as_ever() {
    let mut shop = in_a_repository("kept-persons");
    let person = Some(shop.world.home.folder().to_owned());
    let asked = Arc::new(Followed::default());
    shop.starts_for(person.clone(), Arc::clone(&asked) as Arc<dyn Resolve>);
    shop.goes(Goes::Moves);
    let there = shop.links(To::Copy).expect("it leads to a folder");
    for _ in 0..2 {
        assert_eq!(of_the_link(shop.scan()), None, "{RULE}");
        let roots = shop.watching().registry().repositories();
        assert!(roots.contains(&shop.shop), "{roots:?}: {RULE}");
        assert_eq!(shop.went(), None, "{RULE}");
    }
    // It has its project file, so a scan asks for no more there.
    asked.forgets();
    shop.scan();
    let named = asked.named.lock().unwrap_or_else(PoisonError::into_inner);
    assert!(named.is_empty(), "{named:?}: {RULE}");
    drop(named);
    shop.starts_for(person.clone(), Arc::new(Disk));
    let roots = shop.watching().registry().repositories();
    assert!(roots.contains(&there), "{roots:?}: {RULE}");
    // A command line reads the kept checkouts by the same rule.
    for (person, is_read) in [(person, true), (None, false)] {
        let files = OfFiles::read(&shop.world.hive(), ids(), &FilesOnDisk, person);
        let files = files.with_the_checkout_of(&text(&shop.clone), &FilesOnDisk);
        let snapshot = files.snapshot();
        let is_root = snapshot.roots().contains(&Root::Repository(there.clone()));
        assert_eq!(is_root, is_read, "{RULE}");
    }
}

/// Work of a project in the old folder waits for the file of the checkout to which a link of the person leads. A link
/// of a repository is not followed, so a launch there goes by the other checkouts of the project.
#[test]
fn work_of_a_project_goes_by_a_link_of_the_person_alone() {
    for is_the_persons in [true, false] {
        let mut shop = in_a_repository("kept-pulled-filed");
        let third = shop.world.declare("third", (SHOP, "shop"), None);
        let _ = shop.watching().checkouts(None).below(&text(&third));
        shop.scan();
        shop.goes(Goes::Deleted);
        shop.links(To::Clone);
        let person = Some(shop.world.home.folder().to_owned());
        shop.starts_for(person.filter(|_| is_the_persons), Arc::new(Disk));
        shop.scan();
        std::fs::remove_file(project_file(&shop.clone)).expect("the file goes");
        shop.scan();
        let policies = shop.watching().checkouts(None).policies();
        let given = policies.policy(&session(id(SHOP), shop.began), Some(&text(&shop.shop)));
        let waits = matches!(given, OfRoutes::Waits(_));
        assert_eq!(waits, is_the_persons, "{given:?}: {RULE}");
        assert!(shop.first_waits(), "{is_the_persons}: {RULE}");
    }
}

/// The link stands in the place of a folder above the checkout. Nothing is asked behind it either, by a scan or by a
/// start, and the line names the checkout with that link.
#[test]
fn a_link_of_a_repository_above_a_checkout_is_not_followed() {
    let world = World::new("kept-pulled-above");
    let web = world.declare("mono/apps/web", (CLIENTS, "clients"), None);
    let other = world.declare("mono/other/web", (SHOP, "shop"), None);
    let mono = world.write("mono/.git/config", "").with_file_name("");
    let mono = mono.parent().expect("the repository");
    let asked = Arc::new(Followed::default());
    let start = || world.start_on(Arc::clone(&asked) as _, Arc::clone(&asked) as _);
    let mut watching = start().0;
    let _ = watching.checkouts(None).below(&text(&web));
    world.scan(&mut watching);
    let apps = web.parent().expect("a folder");
    std::fs::rename(apps, world.home.folder().join("left")).expect("the folder goes");
    link_to_folder(&mono.join("other"), apps);
    let there = other.parent().expect("a folder");
    for starts in [false, true] {
        asked.forgets();
        if starts {
            drop(watching);
            watching = start().0;
        }
        let said = of_the_link(world.scan(&mut watching)).expect("it is said");
        let [said, named] = [
            said,
            format!(
                "The first of them is {}, behind the link {} in",
                web.display(),
                apps.display()
            ),
        ]
        .map(|said| said.replace(r"\\?\", ""));
        assert!(said.contains(&named), "{starts}: {said}: {RULE}");
        let behind = asked.behind(apps, there);
        assert!(behind.is_empty(), "{starts}: {behind:?}: {RULE}");
        assert!(went(&watching.since, &web).is_some(), "{starts}: {RULE}");
        assert!(
            watching.registry().repositories().is_empty(),
            "{starts}: {RULE}"
        );
    }
}

/// A world with a repository that the daemon sees at `seen`, and in it the checkout of a session and another one, by the
/// paths that the daemon has of them. `remakes` takes the first one away, or puts a link to the other in its place.
struct Away {
    world: World,
    asked: Arc<Followed>,
    web: PathBuf,
    other: PathBuf,
}

impl Away {
    fn new(name: &str, seen: &str, is_a_repository: bool) -> Self {
        let world = World::new(name);
        for one in ["web", "other"] {
            world.declare(&format!("mono/{one}"), (SHOP, one), None);
        }
        if is_a_repository {
            world.write("mono/.git/config", "");
        }
        let asked = Followed::seen(seen, &world.home.folder().join("mono"));
        let [web, other] = ["web", "other"].map(|one| Path::new(seen).join(one));
        Self {
            world,
            asked: Arc::new(asked),
            web,
            other,
        }
    }

    fn starts(&self) -> (Watching, Queue) {
        let (files, places) = (Arc::clone(&self.asked), Arc::clone(&self.asked));
        self.world.start_on(files, places)
    }

    fn links(&self) {
        let mono = self.world.home.folder().join("mono");
        std::fs::remove_dir_all(mono.join("web")).expect("the folder goes");
        link_to_folder(&mono.join("other"), &mono.join("web"));
        self.asked.forgets();
    }

    fn is_a_root(&self, watching: &Watching) -> bool {
        watching.registry().repositories().contains(&self.web)
    }
}

/// A session made a checkout on another machine a root, and a pull there puts a link in its place. The registry reads it
/// no more, so the daemon says so and knows that it is gone. It is one again once its folder is back, and after a start
/// it is on no drive that is away, though nothing on that machine is asked for then.
#[test]
fn a_checkout_on_another_machine_is_gone_behind_a_link_of_a_repository() {
    let away = Away::new("kept-pulled-away", SHARE, true);
    let mut watching = away.starts().0;
    let _ = watching.checkouts(None).below(&text(&away.web));
    away.world.scan(&mut watching);
    assert!(away.is_a_root(&watching), "the premise");
    let since = times(&watching.since, &away.web);
    for _ in 0..2 {
        away.links();
        let said = of_the_link(away.world.scan(&mut watching));
        assert!(said.is_some(), "{RULE}");
        assert_eq!(of_the_link(away.world.scan(&mut watching)), None, "{RULE}");
        let behind = away.asked.behind(&away.web, &away.other);
        assert!(behind.is_empty(), "{behind:?}: {RULE}");
        assert!(went(&watching.since, &away.web).is_some(), "{RULE}");
        assert!(!away.is_a_root(&watching), "{RULE}");

        unlink(&away.world.home.folder().join("mono/web"));
        away.world.declare("mono/web", (SHOP, "web"), None);
        for _ in 0..2 {
            away.world.scan(&mut watching);
        }
        assert!(away.is_a_root(&watching), "{RULE}");
        assert_eq!(times(&watching.since, &away.web), since, "{RULE}");
    }
    away.links();
    away.world.scan(&mut watching);
    drop(watching);
    away.asked.forgets();
    let (mut watching, said) = away.starts();
    away.world.scan(&mut watching);
    assert_eq!(said.taken(), "", "{RULE}");
    assert!(went(&watching.since, &away.web).is_some(), "{RULE}");
    let there = away.asked.behind(Path::new(SHARE), Path::new(SHARE));
    assert!(there.is_empty(), "{there:?}: {RULE}");
}

/// The same, and the word of the person has the files read between the link and the next scan, so the checkout is a root no
/// more before the daemon looks. It is said and known to be gone all the same, and a start says of no drive that it is away.
#[test]
fn a_checkout_on_another_machine_is_gone_behind_a_link_where_the_files_were_read_between() {
    let away = Away::new("kept-pulled-between", SHARE, true);
    let mut watching = away.starts().0;
    let _ = watching.checkouts(None).below(&text(&away.web));
    away.world.scan(&mut watching);
    away.links();
    assert!(watching.moves.reads_again(), "the files are read");
    assert!(!away.is_a_root(&watching), "the premise");
    for is_first in [true, false] {
        let said = of_the_link(away.world.scan(&mut watching));
        assert_eq!(said.is_some(), is_first, "{said:?}: {RULE}");
        assert!(went(&watching.since, &away.web).is_some(), "{RULE}");
    }
    let behind = away.asked.behind(&away.web, &away.other);
    assert!(behind.is_empty(), "{behind:?}: {RULE}");
    drop(watching);
    assert_eq!(away.starts().1.taken(), "", "{RULE}");
}

/// Below a distribution of WSL Windows says of a link neither what it is nor where it leads. Of one of a repository
/// nobody knows then whether the checkout is there: nothing is asked behind it, by a scan or by a start, and the checkout
/// is not gone. One of the person is followed by the system, and the checkout behind it is read as ever.
#[cfg(windows)]
#[test]
fn nothing_is_asked_behind_a_link_of_a_repository_in_a_distribution() {
    for is_a_repository in [true, false] {
        let away = Away::new(
            "kept-pulled-wsl",
            r"\\wsl.localhost\played\mono",
            is_a_repository,
        );
        let mut watching = away.starts().0;
        let _ = watching.checkouts(None).below(&text(&away.web));
        away.world.scan(&mut watching);
        assert!(away.is_a_root(&watching), "the premise");
        away.links();
        for starts in [false, true] {
            let of = format!("a repository: {is_a_repository}, {starts}");
            if starts {
                drop(watching);
                away.asked.forgets();
                let (started, said) = away.starts();
                watching = started;
                let is_away = said.taken().contains("1 kept checkouts cannot be read");
                assert_eq!(is_away, is_a_repository, "{of}: {RULE}");
            } else {
                // The checkout stays a root, for which the policies ask once with the news that it does not read.
                away.world.scan(&mut watching);
                away.asked.forgets();
            }
            for _ in 0..2 {
                let said = of_the_link(away.world.scan(&mut watching));
                assert_eq!(said, None, "{of}: {RULE}");
            }
            let behind = away.asked.behind(&away.web, &away.other);
            assert_eq!(
                behind.is_empty(),
                is_a_repository,
                "{of}: {behind:?}: {RULE}"
            );
            assert_eq!(went(&watching.since, &away.web), None, "{of}: {RULE}");
            let is_a_root = !(starts && is_a_repository);
            assert_eq!(away.is_a_root(&watching), is_a_root, "{of}: {RULE}");
            assert_eq!(
                away.world.kept(),
                std::slice::from_ref(&away.web),
                "{of}: {RULE}"
            );
        }
    }
}

/// The text of the link is none that Hive can write down. The checkout is gone behind it all the same, and the daemon
/// says so. After a start it is on no drive that is away.
#[cfg(target_os = "linux")]
#[test]
fn a_link_of_a_repository_whose_text_is_no_unicode_is_said_as_well() {
    use std::os::unix::ffi::OsStrExt as _;
    let mut shop = in_a_repository("kept-pulled-text");
    shop.goes(Goes::Moves);
    let text = std::ffi::OsStr::from_bytes(b"nowhere\xff");
    std::os::unix::fs::symlink(text, &shop.shop).expect("a link");
    assert!(of_the_link(shop.scan()).is_some(), "{RULE}");
    assert!(shop.went().is_some(), "{RULE}");
    let said = shop.starts_again();
    shop.scan();
    assert_eq!(said.taken(), "", "{RULE}");
    assert!(
        shop.first_waits() && !shop.waits(id(SHOP), shop.began),
        "{RULE}"
    );
}

/// The folder of the person lies on another machine. It is asked for all the same, to tell that a repository here is
/// none of theirs.
#[test]
fn a_link_of_a_repository_is_none_of_a_person_whose_folder_is_on_another_machine() {
    let mut shop = in_a_repository("kept-pulled-person");
    shop.goes(Goes::Moves);
    shop.links(To::Copy);
    let theirs = shop.world.write("theirs/a.txt", "");
    let theirs = theirs.parent().expect("a folder");
    let asked = Arc::new(Followed::seen(SHARE, theirs));
    let person = Some(PathBuf::from(SHARE));
    shop.starts_by(person, Arc::clone(&asked) as _, asked as _);
    assert!(shop.went().is_some(), "{RULE}");
}

/// The daemon and the registry go by one walk to each checkout in a scan.
#[test]
fn the_way_to_a_checkout_is_walked_once_in_a_scan() {
    let mut shop = in_a_repository("kept-walked-once");
    let asked = Arc::new(Followed::default());
    let (files, places) = (Arc::clone(&asked), Arc::clone(&asked));
    shop.watching = None;
    shop.watching = Some(shop.world.start_on(files, places).0);
    shop.scan();
    asked.forgets();
    shop.scan();
    let named = asked.named.lock().unwrap_or_else(PoisonError::into_inner);
    let walked = named.iter().filter(|path| **path == shop.shop).count();
    assert_eq!(walked, 1, "{RULE}");
}
