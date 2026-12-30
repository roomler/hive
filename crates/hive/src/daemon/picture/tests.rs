//! The picture of a disk that hangs, gives up or is slow by command. No test waits for real time: a place that the test
//! holds is late as soon as it is asked, and what a reader brings is waited for by the bell of the picture.

use std::collections::BTreeSet;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicUsize};

use hive_core::clock::SimulatedClock;
use hive_core::place::Spelling;
use hive_core::place::links::Stands;
use hive_registry::file::{Disk, Item, Memory as Files_, Stamp, Standing, Whose};
use hive_registry::kinds::every;
use hive_registry::registry::Registry;
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::Disk as Folders;
use hive_testkit::runner::home::Home;

use super::*;
use crate::daemon::hub::Checkouts;
use crate::daemon::router::{NoPolicies, Policies};

mod maze;
mod reported;
mod ways;

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/picture.rs";

/// Where the rule of the links is stated.
const WORLD: &str = "the module doc of crates/hive/src/daemon/picture/world.rs";

/// How long a test waits for what another thread does.
const SOON: Duration = Duration::from_secs(60);

/// How long it waits before it looks again. The clock of Windows goes by steps of about this length.
const ROUND: Duration = Duration::from_millis(16);

/// What the disk does with each question at or below a path.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::daemon) enum Does {
    /// It answers it once the test says so.
    Hangs,
    /// The same, and only the clock says that the place is late.
    Dawdles,
    /// It ends it with an error.
    GivesUp(io::ErrorKind),
    /// It ends it with this error of the system.
    Errs(i32),
    /// It answers as often as [`Played::left`] says, and then ends each with an error.
    Goes(io::ErrorKind),
    /// It ends one alone with an error, the last of as many as [`Played::left`] says.
    Blinks,
    /// It answers, and each question takes as long as a pass waits, by the clock.
    Slow,
    /// It ends the thread that asked.
    Panics,
}

/// The errors of the system at a disk that is broken or at a file that somebody holds, of which no rule knows whether they are an
/// answer.
#[cfg(windows)]
pub(in crate::daemon) const BROKEN: [i32; 4] = [1117, 1920, 21, 32];
#[cfg(unix)]
pub(in crate::daemon) const BROKEN: [i32; 4] = [libc::EIO, libc::ENXIO, libc::ENODEV, libc::EMFILE];

/// A disk that does what the test says.
#[derive(Default)]
pub(in crate::daemon) struct Played {
    files: Files_,
    does: Mutex<Vec<(PathBuf, Does)>>,
    turned: Condvar,
    asked: Mutex<Vec<PathBuf>>,
    asks: Condvar,
    /// The folders that a link leads to, each under the link.
    links: Mutex<Vec<(PathBuf, PathBuf)>>,
    /// The folder from which on the driver gives no final path, and the number of the error that it gives.
    nameless: Mutex<Option<(PathBuf, i32)>>,
    /// At which of those errors the folder goes away, where that is not 0, and how many are left until then.
    goes_at: AtomicUsize,
    /// The same for the driver that gives a final path from then on.
    names_at: AtomicUsize,
    has_drives: bool,
    /// Each path that was asked for with a link on it, which the system would have followed ([`Case`]).
    followed: Mutex<Vec<PathBuf>>,
    left: AtomicUsize,
    /// The clock of the daemon, which a slow folder moves.
    clock: Mutex<Option<SimulatedClock>>,
}

impl Played {
    /// Whether the way to a path hangs.
    fn hangs(&self, path: &Path) -> bool {
        let real = self.real(path);
        let does = lock(&self.does);
        let mut hang = does.iter().filter(|(_, does)| *does == Does::Hangs);
        hang.any(|(at, _)| real.starts_with(at))
    }

    /// Where a path lies.
    fn real(&self, path: &Path) -> PathBuf {
        let links = lock(&self.links);
        let mut real = links.iter().filter_map(|(link, to)| {
            let below = path.strip_prefix(link).ok()?;
            // A path that is joined with an empty one ends in a separator.
            let is_itself = below.as_os_str().is_empty();
            Some(if is_itself {
                to.clone()
            } else {
                // The paths of the test are those of macOS, whatever system runs it.
                to.join(below)
                    .display()
                    .to_string()
                    .replace('\\', "/")
                    .into()
            })
        });
        real.next().unwrap_or_else(|| path.to_owned())
    }

    /// Puts a link to `to` in the place of the folder `link`, which lies there from now on, or of the link there.
    pub(in crate::daemon) fn leads(&self, link: &str, to: &str) {
        if let Ok(bytes) = self.files.read(&file(link)) {
            self.files.write(&file(to), &bytes);
            self.files.remove(&file(link));
        }
        // A folder of these files is there for as long as something lies in it.
        let beside = Path::new(link).with_file_name("beside");
        self.files.write(&beside, b"");
        let mut links = lock(&self.links);
        links.retain(|(at, _)| at != Path::new(link));
        links.push((link.into(), to.into()));
    }

    /// Has the disk do `next` at `path` from now on, or answer.
    pub(in crate::daemon) fn turns(&self, path: &str, next: Option<Does>) {
        let mut does = lock(&self.does);
        does.retain(|(at, _)| at != Path::new(path));
        does.extend(next.map(|next| (PathBuf::from(path), next)));
        drop(does);
        self.turned.notify_all();
    }

    /// Holds that the system has no link to follow on `path`, or on the way to it where it is asked for `itself`.
    fn follows_none(&self, path: &Path, itself: bool) {
        let links = lock(&self.links);
        let on_it = |link: &PathBuf| path.starts_with(link) && !(itself && path == link);
        if links.iter().any(|(link, _)| on_it(link)) {
            lock(&self.followed).push(path.to_owned());
        }
    }

    fn asks(&self, path: &Path) -> io::Result<()> {
        self.follows_none(path, false);
        self.asks_itself(&self.real(path))
    }

    fn asks_itself(&self, path: &Path) -> io::Result<()> {
        self.follows_none(path, true);
        lock(&self.asked).push(path.to_owned());
        self.asks.notify_all();
        let held = lock(&self.does);
        let is_held =
            |held: &mut Vec<_>| matches!(does(held, path), Some(Does::Hangs | Does::Dawdles));
        let held = self.turned.wait_while(held, is_held);
        let does = does(&held.unwrap_or_else(PoisonError::into_inner), path);
        match does {
            Some(Does::GivesUp(kind)) => Err(io::Error::from(kind)),
            Some(Does::Errs(raw)) => Err(io::Error::from_raw_os_error(raw)),
            Some(Does::Goes(kind)) => takes_one(&self.left)
                .then_some(())
                .ok_or_else(|| kind.into()),
            Some(Does::Blinks)
                if takes_one(&self.left) && self.left.load(Ordering::SeqCst) == 0 =>
            {
                Err(io::ErrorKind::HostUnreachable.into())
            }
            Some(Does::Slow) => {
                if let Some(clock) = lock(&self.clock).as_ref() {
                    moves(clock, SOON);
                }
                Ok(())
            }
            Some(Does::Panics) => panic!("a question of the test panics"),
            _ => Ok(()),
        }
    }

    /// How many questions were asked at or below `path` since the last call.
    fn count(&self, path: &str) -> usize {
        self.count_from(path, 0)
    }

    /// The same, once there are `least`. A place that hangs is late before its thread asked anything.
    fn count_from(&self, path: &str, least: usize) -> usize {
        let is_short = |asked: &mut Vec<PathBuf>| {
            asked.iter().filter(|one| one.starts_with(path)).count() < least
        };
        let asked = self
            .asks
            .wait_timeout_while(lock(&self.asked), SOON, is_short);
        let (mut asked, _) = asked.unwrap_or_else(PoisonError::into_inner);
        let before = asked.len();
        asked.retain(|one| !one.starts_with(path));
        before - asked.len()
    }
}

/// Has the clock go on by `by`.
fn moves(clock: &SimulatedClock, by: Duration) {
    let millis = u64::try_from(by.as_millis()).expect("a time");
    clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
}

/// Takes one of what is left, where something is.
fn takes_one(left: &AtomicUsize) -> bool {
    let one_less = |left: usize| left.checked_sub(1);
    left.try_update(Ordering::SeqCst, Ordering::SeqCst, one_less)
        .is_ok()
}

fn does(does: &[(PathBuf, Does)], path: &Path) -> Option<Does> {
    let mut does = does.iter();
    does.find_map(|(at, does)| path.starts_with(at).then_some(*does))
}

/// What the files say where the system says "not found", which is no error of theirs.
fn or_nothing<T: Default>(
    asked: io::Result<()>,
    says: impl FnOnce() -> io::Result<T>,
) -> io::Result<T> {
    match asked {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
        Ok(()) => says(),
    }
}

impl Files for Played {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let folder = &plain(folder);
        or_nothing(self.asks(folder), || self.files.items(folder))
    }

    /// The items as the disk lists them, each link in the folder as a link.
    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        let mut items = self.items(folder)?;
        let links = lock(&self.links);
        let here = links
            .iter()
            .filter(|(link, _)| link.parent() == Some(&*plain(folder)));
        for name in here.filter_map(|(link, _)| link.file_name()?.to_str()) {
            items.retain(|item| item.name != name);
            items.push(Item {
                name: name.into(),
                lossy: false,
                link: true,
                folder: false,
                stamp: None,
            });
        }
        Ok(items)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        let file = &plain(file);
        or_nothing(self.asks(file), || self.files.stamp(file))
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        let file = &plain(file);
        self.asks(file)?;
        self.files.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        let path = plain(path);
        self.asks(&path)?;
        let real = self.real(&path);
        let mut nameless = lock(&self.nameless);
        match &*nameless {
            Some((from, raw)) if real.starts_with(from) => {
                if takes_one(&self.goes_at) && self.goes_at.load(Ordering::SeqCst) == 0 {
                    let gone = Does::GivesUp(io::ErrorKind::TimedOut);
                    self.turns(from.to_str().expect("a text"), Some(gone));
                }
                let error = Err(io::Error::from_raw_os_error(*raw));
                if takes_one(&self.names_at) && self.names_at.load(Ordering::SeqCst) == 0 {
                    *nameless = None;
                }
                error
            }
            _ => self.files.standing(&real).map(|_| real),
        }
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        let path = &plain(path);
        self.follows_none(path, true);
        let links = lock(&self.links);
        if let Some((_, to)) = links.iter().find(|(link, _)| link == path) {
            // It goes with the drive on which it lies.
            return match does(&lock(&self.does), path) {
                Some(Does::Goes(kind)) if !takes_one(&self.left) => Err(kind.into()),
                _ => Ok(Standing::Link(to.clone())),
            };
        }
        drop(links);
        let path = &self.real(path);
        self.asks_itself(path)?;
        self.files.standing(path)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        let file = &plain(file);
        self.asks_itself(file)?;
        self.files.read(file)
    }
}

/// A path as a test writes it: the picture asks Windows for the form of a canonical path.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_str().expect("a text");
    let share = text
        .strip_prefix(r"\\?\UNC\")
        .map(|text| format!(r"\\{text}"));
    let plain = share.unwrap_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(text).into());
    plain.into()
}

impl Resolve for Played {
    /// The paths of a test are those of macOS on every system that runs it, but where it names drives.
    fn system(&self) -> System {
        if self.has_drives {
            System::Windows
        } else {
            System::MacOs
        }
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let Ok(there) = self.canonical(Path::new(folder.as_str())) else {
            return Resolution::default();
        };
        // The nearest folder that holds `.git`, where it is a folder. No error is told, as by the ingest itself.
        let mut above = there.ancestors().filter(|above| above.parent().is_some());
        let stands = |above: &&Path| self.stands(&format!("{}/.git", above.display()));
        let checkout = above.find(|above| stands(above) != Stands::Nothing);
        let checkout = checkout.filter(|above| stands(above) == Stands::Folder);
        Resolution {
            resolved: Some(named(&there)),
            checkout: checkout.map(named),
            ..Resolution::default()
        }
    }

    fn stands(&self, path: &str) -> Stands {
        match Files::standing(self, Path::new(path)) {
            Ok(Standing::Folder) => Stands::Folder,
            Ok(Standing::File(_)) => Stands::File,
            Ok(Standing::Link(to)) => Stands::Link(to.display().to_string()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Stands::Nothing,
            Err(_) => Stands::Other,
        }
    }
}

/// A picture of `disk`, the files and the places of a test, which waits for each answer until its [`bell`] rings.
pub(in crate::daemon) fn over(
    disk: (Arc<dyn Files>, Arc<dyn Resolve>),
    person: Person,
    clock: &SimulatedClock,
) -> Picture {
    let bounds = Bounds {
        within: SOON,
        is_late_at_once: Arc::new(|_| false),
    };
    let reads: Reads = Arc::new(|_, _, _| ());
    Picture::within(disk, reads, person, Arc::new(clock.clone()), bounds)
}

/// Waits until nothing at all is read by `picture`.
pub(in crate::daemon) fn is_at_rest(picture: &Picture) {
    let of = &picture.of;
    let state = lock(&of.state);
    let waited = (of.came).wait_timeout_while(state, SOON, |state| state.out() > 0);
    let (_state, waited) = waited.unwrap_or_else(PoisonError::into_inner);
    assert!(!waited.timed_out(), "something is read still: {RULES}");
}

/// What a disk of a test calls where it hangs, with the folders for which it does: each of them that `picture` reads takes too
/// long then, and nobody waits for real time.
pub(in crate::daemon) type Bell = Box<dyn Fn(&dyn Fn(&Path) -> bool) + Send + Sync>;

pub(in crate::daemon) fn bell(picture: &Picture) -> Bell {
    let of = Arc::downgrade(&picture.of);
    Box::new(move |hangs| {
        let Some(of) = of.upgrade() else {
            return;
        };
        let mut state = lock(&of.state);
        for (place, folder) in state.under_way() {
            if hangs(&folder) {
                state.is_late(place, of.clock.now());
            }
        }
        of.start(&mut state);
        drop(state);
        of.came.notify_all();
    })
}

/// A picture of a played disk, with the clock of its daemon. In the end it holds that no question went out with a link on
/// its path, so each test that has links holds it.
pub(in crate::daemon) struct Case {
    pub(in crate::daemon) disk: Arc<Played>,
    clock: SimulatedClock,
    pub(in crate::daemon) picture: Picture,
    /// How often somebody was woken.
    woken: Arc<(Mutex<usize>, Condvar)>,
}

impl Drop for Case {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let followed = lock(&self.disk.followed);
            assert!(followed.is_empty(), "{followed:?}: {WORLD}");
        }
    }
}

impl Case {
    /// A case with a file in each of `folders`.
    pub(in crate::daemon) fn with<'a>(folders: impl IntoIterator<Item = &'a str>) -> Self {
        Self::within(folders, SOON)
    }

    /// The same, where a pass waits no longer than `within` of real time.
    fn within<'a>(folders: impl IntoIterator<Item = &'a str>, within: Duration) -> Self {
        let folders: Vec<&str> = folders.into_iter().collect();
        let disk = Arc::new(Played {
            has_drives: folders.iter().any(|folder| folder.contains('\\')),
            ..Played::default()
        });
        for folder in folders {
            disk.files.write(&file(folder), b"1");
        }
        let at = "2026-03-01T09:00:00.000Z".parse().expect("a time");
        let clock = SimulatedClock::new(at);
        *lock(&disk.clock) = Some(clock.clone());
        let held = Arc::clone(&disk);
        let bounds = Bounds {
            within,
            is_late_at_once: Arc::new(move |path| held.hangs(path)),
        };
        let reads: Reads = Arc::new(|folder, files, places| {
            let _ = files.items(folder);
            let _ = places.resolve(&named(folder));
        });
        let picture = Picture::within(
            (Arc::clone(&disk) as _, Arc::clone(&disk) as _),
            reads,
            Person {
                homes: vec!["/home/hive".into(), "/home/dev/.claude".into()],
                whose: Whose::of(Some("/home/dev".into())),
            },
            Arc::new(clock.clone()),
            bounds,
        );
        let woken = Arc::new((Mutex::new(0), Condvar::new()));
        let counts = Arc::clone(&woken);
        picture.on_answer(move || {
            *lock(&counts.0) += 1;
            counts.1.notify_all();
        });
        Self {
            disk,
            clock,
            picture,
            woken,
        }
    }

    /// Waits until `is` holds of what the readers know.
    fn until(&self, is: impl Fn(&State) -> bool) {
        let of = &self.picture.of;
        let state = lock(&of.state);
        let waited = of.came.wait_timeout_while(state, SOON, |state| !is(state));
        let (_state, waited) = waited.unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "it never came: {RULES}");
    }

    /// Waits until nothing at all is read.
    pub(in crate::daemon) fn is_at_rest(&self) {
        self.until(|state| state.out() == 0);
    }

    /// Waits until each reading that is out hangs, and is late.
    pub(in crate::daemon) fn has_told(&self) {
        self.until(|state| state.in_time() == 0);
    }

    /// Waits until each reading that is out hangs at its first question to something in `folder`.
    fn hang_all_at(&self, folder: &str) {
        let (_never, waits) = std::sync::mpsc::channel::<()>();
        for _ in 0..SOON.as_millis() / ROUND.as_millis() {
            let out = lock(&self.picture.of.state).out();
            let asked = lock(&self.disk.asked);
            if asked.iter().filter(|one| one.starts_with(folder)).count() == out {
                return;
            }
            drop(asked);
            let _ = waits.recv_timeout(ROUND);
        }
        panic!("something else is read: {RULES}");
    }

    /// Waits until nothing of `folder` is read.
    pub(in crate::daemon) fn is_back(&self, folder: &str) {
        self.until(|state| !state.is_out(Path::new(folder)));
    }

    /// The bytes of the file in each of `folders`, as one pass has them.
    fn pass<'a>(&self, folders: impl IntoIterator<Item = &'a str>) -> Vec<Result<String, No>> {
        let pass = self.picture.pass();
        folders
            .into_iter()
            .map(|folder| looks(&pass, folder))
            .collect()
    }

    /// The same once what was silent answers. Nobody waits for the next reading of one that came too late, so all of it is
    /// read by the pass after the next.
    fn pass_once_it_is_back<'a>(
        &self,
        folders: impl IntoIterator<Item = &'a str>,
    ) -> Vec<Result<String, No>> {
        self.until(|state| state.silent().is_empty());
        let folders: Vec<&str> = folders.into_iter().collect();
        self.pass(folders.iter().copied());
        self.is_at_rest();
        self.pass(folders)
    }

    /// Waits until somebody was woken as often as the least of `times`, and holds that it was no more often than the most.
    fn hears(&self, times: std::ops::RangeInclusive<usize>) {
        let (woken, comes) = &*self.woken;
        let waited = comes.wait_timeout_while(lock(woken), SOON, |woken| *woken < *times.start());
        let (woken, _) = waited.unwrap_or_else(PoisonError::into_inner);
        assert!(times.contains(&woken), "{woken}: {RULES}");
    }

    fn woken(&self) -> usize {
        *lock(&self.woken.0)
    }

    /// Where a folder lies, as somebody has it who must not wait, or nothing where nobody knows.
    fn placed(&self, folder: &str) -> Option<Resolution> {
        let known = self.picture.placed(&named(Path::new(folder)));
        known.ok().map(|known| known.given)
    }

    fn threads(&self) -> usize {
        Arc::strong_count(&lock(&self.picture.of.state).idle.threads) - 1
    }

    pub(in crate::daemon) fn writes(&self, path: &str, text: &str) {
        self.disk.files.write(Path::new(path), text.as_bytes());
    }

    /// Whether the disk was asked for something in `folder` since the last time that this was asked.
    pub(in crate::daemon) fn was_asked(&self, folder: &str) -> bool {
        let asked = std::mem::take(&mut *lock(&self.disk.asked));
        asked.iter().any(|one| one.starts_with(folder))
    }

    /// The clock by which the picture goes.
    pub(in crate::daemon) fn own_clock(&self) -> SimulatedClock {
        self.clock.clone()
    }

    /// Checkouts of a registry that takes so long to add the first one that each answer of the disk is too old by then.
    pub(in crate::daemon) fn is_slow_to_add_a_checkout(&self) -> Arc<SlowOnce> {
        Arc::new(SlowOnce {
            clock: self.own_clock(),
            was: AtomicBool::new(false),
        })
    }

    pub(in crate::daemon) fn passes_by(&self, by: Duration) {
        moves(&self.clock, by);
    }

    /// The names of what is silent now.
    fn silent(&self) -> Vec<String> {
        let silent = self.picture.silent().into_iter();
        silent.map(|one| one.at.display().to_string()).collect()
    }
}

/// What [`Case::is_slow_to_add_a_checkout`] gives.
pub(in crate::daemon) struct SlowOnce {
    clock: SimulatedClock,
    was: AtomicBool,
}

impl SlowOnce {
    pub(in crate::daemon) fn was(&self) -> bool {
        self.was.load(Ordering::SeqCst)
    }
}

impl Checkouts for SlowOnce {
    fn below(&self, _: &hive_core::place::Folder) -> Option<Arc<dyn Declarations>> {
        if !self.was.swap(true, Ordering::SeqCst) {
            moves(&self.clock, 2 * LATELY);
        }
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }
}

/// The file in a checkout of the test.
fn file(folder: &str) -> PathBuf {
    Path::new(folder).join(".hive").join("project.toml")
}

fn named(folder: &Path) -> Folder {
    Folder::new(folder.to_str().expect("a text")).expect("a folder")
}

/// Why somebody has nothing of what he asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum No {
    /// The system says so.
    Said(io::ErrorKind),
    /// Nobody knows.
    Unknown,
}

const GONE: No = No::Said(io::ErrorKind::NotFound);

/// What `asks` has of a pass or of the memory. That nobody knows is said by the files, and beside what was made of them.
fn of<T: std::fmt::Debug>(
    view: &dyn Answers,
    asks: impl FnOnce(&dyn Files) -> io::Result<T>,
) -> Result<T, No> {
    match asked::made(view, |files, _| asks(files)) {
        Ok(given) => given.map_err(|error| {
            assert_eq!(NotRead::of(&error), None, "{RULES}");
            No::Said(error.kind())
        }),
        Err(unsure) => {
            let error = unsure.made.expect_err("nobody knows");
            assert_eq!(NotRead::of(&error), Some(&unsure.met), "{RULES}");
            Err(No::Unknown)
        }
    }
}

/// What a scan does with one checkout: it lists it and reads its file where that is there.
fn looks(view: &dyn Answers, folder: &str) -> Result<String, No> {
    let file = file(folder);
    of(view, |files| {
        files.canonical(Path::new(folder))?;
        if files.items(file.parent().expect("a folder"))?.is_empty() {
            return Ok("nothing".to_owned());
        }
        let bytes = files.read(&file)?;
        Ok(String::from_utf8(bytes).expect("a text"))
    })
}

fn says(text: &str) -> Result<String, No> {
    Ok(text.to_owned())
}

/// Who must not wait asks no disk, also where nothing is known. That is told apart from a folder that is not there, and
/// whoever was told hears when the folder answers.
#[test]
fn the_memory_asks_no_disk_and_tells_unknown_from_not_there() {
    let case = Case::with(["/work/shop"]);
    let (shop, gone) = (Path::new("/work/shop"), Path::new("/work/gone"));
    case.disk.turns("/work", Some(Does::Hangs));
    let memory = case.picture.memory();
    let items = of(&memory, |files| files.items(shop));
    assert_eq!(items, Err(No::Unknown), "{RULES}");
    let both = [shop, gone].map(named);
    let unsure = memory.made(|_, places| both.each_ref().map(|one| places.resolve(one)));
    let unsure = unsure.expect_err("nobody read them");
    assert_eq!(unsure.made, [Resolution::default(), Resolution::default()]);
    assert_eq!(unsure.met.at, shop, "the first of them: {RULES}");
    let stands = memory.made(|_, places| places.stands("/work/gone"));
    assert_eq!(stands.expect_err("nobody knows").made, Stands::Other);
    for folder in ["/work/shop", "/work/gone"] {
        assert_eq!(case.placed(folder), None, "{RULES}");
    }
    assert_eq!(case.woken(), 0, "{RULES}");

    case.disk.turns("/work", None);
    case.until(|state| !state.is_out(shop) && !state.is_out(gone));
    let there = Resolution {
        resolved: Some(named(shop)),
        ..Resolution::default()
    };
    assert_eq!(case.placed("/work/shop"), Some(there), "{RULES}");
    let nothing = Resolution::default();
    let gone = case.placed("/work/gone");
    assert_eq!(gone, Some(nothing), "not there: {RULES}");
    let memory = case.picture.memory();
    let known = memory.made(|_, places| both.each_ref().map(|one| places.resolve(one)));
    assert!(known.is_ok(), "{RULES}");
    // Once for each question at the most.
    case.hears(1..=4);
}

/// What is known is given with the time at which it was brought, and with whether the folder gives an answer still.
#[test]
fn what_is_known_says_how_old_it_is() {
    let case = Case::with(["/work/shop"]);
    let (shop, beside) = (named(Path::new("/work/shop")), named(Path::new("/work")));
    let began = case.clock.now();
    let known = || {
        let picture = &case.picture;
        let both = [picture.placed(&shop), picture.placed_beside(&shop, &beside)];
        both.map(|known| known.ok().map(|known| (known.brought, known.is_silent)))
    };
    assert_eq!(known(), [None, None], "{RULES}");
    case.is_at_rest();
    assert_eq!(known(), [Some((began, false)); 2], "{RULES}");
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/work", Some(gives_up));
    for _ in 0..3 {
        case.passes_by(AGAIN);
        case.pass([""; 0]);
        known();
        case.is_at_rest();
    }
    assert_eq!(known(), [Some((began, true)); 2], "{RULES}");
    case.disk.turns("/work", None);
    case.passes_by(AGAIN);
    case.pass([""; 0]);
    known();
    case.is_at_rest();
    assert_eq!(known(), [Some((case.clock.now(), false)); 2], "{RULES}");
}

/// Whoever was told that a folder is unknown hears when it answers, also where the system gave it up meanwhile and nobody
/// asked for it since.
#[test]
fn a_folder_that_somebody_waits_for_is_asked_until_it_answers() {
    let case = Case::with(["/work/shop", "/work/till"]);
    let gives_up = Does::GivesUp(io::ErrorKind::HostUnreachable);
    case.disk.turns("/work/shop", Some(gives_up));
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    case.is_back("/work/shop");
    for _ in 0..3 {
        case.passes_by(AGAIN);
        case.disk.count("/work/shop");
        case.pass(["/work/till"]);
        case.is_back("/work/shop");
        assert!(case.disk.count("/work/shop") > 0, "{RULES}");
    }
    assert_eq!(case.woken(), 0, "{RULES}");
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    case.pass(["/work/till"]);
    case.is_back("/work/shop");
    case.hears(1..=1);
    assert!(case.placed("/work/shop").is_some(), "{RULES}");
}

/// What the system says by which number: the first are answers, by the others nobody knows.
#[test]
fn an_error_of_the_system_is_an_answer_or_none_by_its_number() {
    #[cfg(windows)]
    let (answers, none) = (
        [2, 3, 5, 123].as_slice(),
        [
            15, 21, 51, 53, 55, 59, 64, 65, 67, 121, 1117, 1167, 1231, 1232,
        ]
        .as_slice(),
    );
    #[cfg(unix)]
    let (answers, none) = (
        [libc::ENOENT, libc::EACCES, libc::ENOTDIR, libc::ELOOP].as_slice(),
        [
            libc::EIO,
            libc::ENXIO,
            libc::ENODEV,
            libc::ESTALE,
            libc::ETIMEDOUT,
            libc::ENOTCONN,
            libc::EHOSTDOWN,
            libc::EHOSTUNREACH,
        ]
        .as_slice(),
    );
    for (numbers, is_one) in [(answers, true), (none, false)] {
        for raw in numbers {
            let error = io::Error::from_raw_os_error(*raw);
            assert_eq!(
                world::is_an_answer(&error),
                is_one,
                "{raw}, {error}: {RULES}"
            );
            // No reader says of what nobody knows that it is not there.
            let gives = *raw;
            let files = Says(move |_: &Path| Err(io::Error::from_raw_os_error(gives)));
            let read = Question::Read(PathBuf::from("/work/shop"));
            if !is_one {
                assert!(brings(files, [read])[0].is_err(), "{raw}: {RULES}");
            }
        }
    }
}

/// The drive (15), the server (53) or the share (67) is not there as a reading begins, which Windows says as "not found", and it is
/// back at any question after that. What is known is what is there, or nobody knows: never that nothing is.
#[cfg(windows)]
#[test]
fn what_is_back_within_a_reading_was_not_gone_by_an_error_that_is_no_answer() {
    for asked in ways::each_about(Path::new("/work/shop/a.md")) {
        let played = |raw: i32, away: usize| {
            let left = AtomicUsize::new(away);
            let files = Says(move |_: &Path| match takes_one(&left) {
                true => Err(io::Error::from_raw_os_error(raw)),
                false => Ok(()),
            });
            brings(files, [asked.clone()]).remove(0)
        };
        let whole = played(0, 0);
        assert!(whole.is_ok(), "the premise: {whole:?}");
        for (raw, away) in [15, 53, 67]
            .into_iter()
            .flat_map(|raw| (1..20).map(move |away| (raw, away)))
        {
            let given = played(raw, away);
            let is_right = given.is_err() || given == whole;
            assert!(is_right, "{asked:?}, {raw} for {away}, {given:?}: {WORLD}");
        }
    }
}

/// A folder answers, and one file in it gives no answer. That is no news to whoever was told that nobody knows it, and it
/// is asked again with each pass and not in between. Once it answers he hears of it.
#[test]
fn an_answer_to_something_else_is_no_news() {
    let case = Case::with(["/work/shop"]);
    let own = "/work/shop/.hive/project.toml";
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns(own, Some(gives_up));
    let reads = || of(&case.picture.memory(), |files| files.read(Path::new(own)));
    // What answers is known, and is brought again each time.
    let place = || case.placed("/work/shop").is_some();
    place();
    case.hears(1..=1);
    for _ in 0..10 {
        assert_eq!(reads(), Err(No::Unknown), "{RULES}");
        assert!(place(), "{RULES}");
        case.is_at_rest();
        case.disk.count(own);
        drop(case.picture.pass());
        case.is_at_rest();
        assert_eq!(case.disk.count(own), 2, "once, and once more: {RULES}");
        case.passes_by(Duration::from_secs(2));
    }
    assert_eq!(case.silent(), [""; 0], "the folder answers: {RULES}");
    assert_eq!(case.woken(), 1, "{RULES}");
    case.disk.turns(own, None);
    drop(case.picture.pass());
    case.hears(2..=2);
    assert_eq!(reads(), Ok(b"1".to_vec()), "{RULES}");
}

/// A question that never has an answer is asked with each pass for as long as somebody asks it, and then no more, also where
/// the rest of its folder is asked for still.
#[test]
fn what_nobody_asks_any_more_is_let_go() {
    let case = Case::with(["/work/shop"]);
    let own = "/work/shop/.hive/project.toml";
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns(own, Some(gives_up));
    let given = of(&case.picture.memory(), |files| files.read(Path::new(own)));
    assert_eq!(given, Err(No::Unknown), "{RULES}");
    case.placed("/work/shop");
    let is_asked = || {
        case.is_at_rest();
        case.disk.count(own);
        drop(case.picture.pass());
        assert!(case.placed("/work/shop").is_some(), "{RULES}");
        case.is_at_rest();
        case.disk.count(own) > 0
    };
    assert!(is_asked(), "{RULES}");
    for _ in 0..FORGOTTEN_AFTER {
        is_asked();
    }
    assert!(!is_asked(), "{RULES}");
}

/// Somebody asks for more of a folder while a reading of it is out. That is read as soon as this one ends, and he hears of it
/// before anybody begins a pass.
#[test]
fn what_was_asked_while_a_reading_was_out_is_read_after_it() {
    let case = Case::with(["/work/shop"]);
    case.disk.turns("/work/shop", Some(Does::Hangs));
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    let own = file("/work/shop");
    let reads = || of(&case.picture.memory(), |files| files.read(&own));
    assert_eq!(reads(), Err(No::Unknown), "{RULES}");
    case.disk.turns("/work/shop", None);
    let read = Question::Read(own.clone());
    case.until(|state| state.says(&read).is_ok());
    assert_eq!(reads(), Ok(b"1".to_vec()), "{RULES}");
}

/// The thread that asked for somebody ends with the question. He hears of the answer all the same.
#[test]
fn whoever_was_told_hears_after_a_question_that_panicked() {
    let case = Case::with(["/work/shop", "/work/till"]);
    case.disk.turns("/work/shop", Some(Does::Panics));
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    case.is_back("/work/shop");
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    case.pass(["/work/till"]);
    case.hears(1..=1);
    assert!(case.placed("/work/shop").is_some(), "{RULES}");
}

/// Whoever listens panics at what he hears. The next news is told all the same.
#[test]
fn a_listener_that_panics_hears_the_next_news() {
    let case = Case::with(["/work/shop-0", "/work/shop-1", "/work/shop-2"]);
    let (tells, hears) = std::sync::mpsc::channel();
    let tells = Mutex::new(tells);
    case.picture.on_answer(move || {
        let _ = lock(&tells).send(());
        panic!("a listener of the test panics");
    });
    for folder in ["/work/shop-0", "/work/shop-1", "/work/shop-2"] {
        assert_eq!(case.placed(folder), None, "{RULES}");
        let heard = hears.recv_timeout(SOON);
        assert!(heard.is_ok(), "{folder}: {RULES}");
    }
}

/// A second folder answers while whoever listens is busy with the first. He is told of it afterwards.
#[test]
fn news_that_comes_while_one_is_told_is_told_next() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    for folder in both {
        case.disk.turns(folder, Some(Does::Hangs));
        assert_eq!(case.placed(folder), None, "{RULES}");
    }
    let (tells, hears) = std::sync::mpsc::channel();
    let (goes_on, waits) = std::sync::mpsc::channel::<()>();
    let ends = Mutex::new((tells, waits));
    case.picture.on_answer(move || {
        let (tells, waits) = &*lock(&ends);
        let _ = tells.send(());
        let _ = waits.recv_timeout(SOON);
    });
    case.disk.turns(both[0], None);
    assert!(hears.recv_timeout(SOON).is_ok(), "the first: {RULES}");
    case.disk.turns(both[1], None);
    case.is_back(both[1]);
    let _ = goes_on.send(());
    assert!(hears.recv_timeout(SOON).is_ok(), "the second: {RULES}");
    let _ = goes_on.send(());
}

/// A folder that gave no answer yet is told as one that was never read, whatever the error said, and not as one that is
/// not there.
#[test]
fn a_folder_that_was_given_up_and_never_read_is_unknown() {
    let case = Case::with(["/work/shop"]);
    let gives_up = Does::GivesUp(io::ErrorKind::HostUnreachable);
    case.disk.turns("/work/shop", Some(gives_up));
    let items = |files: &dyn Files| files.items(Path::new("/work/shop/.hive"));
    assert_eq!(of(&case.picture.memory(), items), Err(No::Unknown));
    case.is_back("/work/shop");
    assert_eq!(of(&case.picture.memory(), items), Err(No::Unknown));
    assert_eq!(of(&case.picture.pass(), items), Err(No::Unknown));
    let shop = Path::new("/work/shop");
    let looks = || (case.picture.look(shop, WITHIN), case.placed("/work/shop"));
    assert_eq!(looks(), (Looked::Unknown, None), "{RULES}");
    let unsure = case.picture.memory().made(|files, _| items(files).is_ok());
    let met = unsure.expect_err("nobody knows").met;
    assert!(met.why.is_some(), "{met} says why: {RULES}");

    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    let (looked, placed) = looks();
    assert_eq!(looked, Looked::Now, "{RULES}");
    assert!(placed.is_some(), "{RULES}");
    let gives_up = Does::GivesUp(io::ErrorKind::HostUnreachable);
    case.disk.turns("/work/shop", Some(gives_up));
    assert_eq!(looks(), (Looked::Before, placed), "{RULES}");
}

/// Whoever was told of a healthy folder that nobody read it yet hears once it is read.
#[test]
fn whoever_asks_first_hears_of_the_answer() {
    let case = Case::with(["/work/shop"]);
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    case.hears(1..=1);
    assert!(case.placed("/work/shop").is_some(), "{RULES}");
    case.is_at_rest();
    assert_eq!(case.woken(), 1, "{RULES}");
}

/// A pass has one time for all of its questions. What it waited for in vain is late, whatever the clock says.
#[test]
fn a_pass_has_one_time_for_all_its_questions() {
    let case = Case::with(["/work/shop"]);
    let pass = case.picture.pass();
    assert_eq!(pass.left(), SOON, "{RULES}");
    case.passes_by(SOON / 4);
    assert_eq!(pass.left(), SOON - SOON / 4, "{RULES}");
    case.passes_by(SOON);
    assert_eq!(pass.left(), Duration::ZERO, "{RULES}");

    let case = Case::within(["/work/shop"], Duration::from_millis(1));
    case.disk.turns("/work/shop", Some(Does::Dawdles));
    let pass = case.picture.pass();
    assert!(looks(&pass, "/work/shop").is_err(), "{RULES}");
    assert_eq!(pass.left(), Duration::ZERO, "{RULES}");
    let mut state = lock(&case.picture.of.state);
    let now = case.clock.now();
    let before = state.wait_begins() - 1;
    state.wait_is_over(before, now);
    assert_eq!(state.silent(), [], "it began after that wait: {RULES}");
    state.wait_is_over(before + 1, now);
    assert_eq!(state.silent().len(), 1, "{RULES}");
    drop(state);
    case.disk.turns("/work/shop", None);
}

/// A pass whose first wait took its whole time waits for nothing that is asked after it.
#[test]
fn a_pass_that_waited_in_vain_at_its_begin_waits_no_more() {
    let case = Case::within(["/work/shop", "/work/new"], Duration::from_millis(20));
    // Until all of it was read in time, so that the next pass waits for it.
    loop {
        let pass = case.picture.pass();
        let is_read = looks(&pass, "/work/shop").is_ok();
        case.is_at_rest();
        if is_read && !pass.is_spent.load(Ordering::SeqCst) {
            break;
        }
    }
    case.disk.turns("/work/shop", Some(Does::Dawdles));
    let pass = case.picture.pass();
    assert_eq!(pass.left(), Duration::ZERO, "{RULES}");
    case.disk.turns("/work/new", Some(Does::Dawdles));
    assert_eq!(looks(&pass, "/work/new"), Err(No::Unknown), "{RULES}");
    assert_eq!(case.silent(), ["/work/shop"], "nobody waited: {RULES}");
    for folder in ["/work/shop", "/work/new"] {
        case.disk.turns(folder, None);
    }
}

/// A folder of which each reading takes longer than a pass waits is waited for once, and its answers come all the same.
#[test]
fn a_folder_that_is_only_slow_is_waited_for_once() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    case.pass(both);
    case.pass(both);
    for round in 0..5_u32 {
        let text = format!("{round}");
        for folder in both {
            case.disk.files.write(&file(folder), text.as_bytes());
        }
        case.disk.turns("/work/shop", Some(Does::Hangs));
        drop(case.picture.pass());
        case.disk.turns("/work/shop", None);
        case.is_at_rest();
        // The next reading is as slow, and the clock does not say so yet.
        case.disk.turns("/work/shop", Some(Does::Dawdles));
        let given = case.pass(both);
        assert!(given[0].is_ok(), "{round}: {RULES}");
        assert_eq!(given[1], says(&text), "{round}: {RULES}");
        assert_eq!(case.silent(), [""; 0], "nobody waited for it: {RULES}");
        case.disk.turns("/work/shop", None);
        case.is_at_rest();
        assert_eq!(case.pass(both)[0], says(&text), "{round}: {RULES}");
    }
}

/// Each reading of a folder takes too long, by the clock alone where nobody waited for it. One pass waits for it in all, and
/// what it brings is there for a later one.
#[test]
fn a_folder_that_is_slow_each_time_is_waited_for_once() {
    let case = Case::with(["/work/shop"]);
    for _ in 0..2 {
        case.pass(["/work/shop"]);
    }
    case.disk.turns("/work/shop", Some(Does::Slow));
    let kept = &case.picture.of;
    let mut waits = 0;
    for _ in 0..20 {
        let mut state = lock(&kept.state);
        let now = case.clock.now();
        state.is_overdue(now);
        let pass = state.pass_begins(now);
        // As the scan asks each time.
        let items = Question::Items(Path::new("/work/shop").join(".hive"));
        state.last.is_used(&items, pass);
        waits += usize::from(state.awaits_any());
        state.awaits_none();
        kept.start(&mut state);
        drop(state);
        case.is_at_rest();
    }
    assert_eq!(waits, 1, "{RULES}");
    case.disk.files.write(&file("/work/shop"), b"2");
    for _ in 0..2 {
        case.pass(["/work/shop"]);
        case.is_at_rest();
    }
    assert_eq!(case.pass(["/work/shop"]), [says("2")], "{RULES}");
}

/// Files that do for each question what the test says.
struct Says<F>(F);

impl<F: Fn(&Path) -> io::Result<()> + Send + Sync> Files for Says<F> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        (self.0)(folder).map(|()| Vec::new())
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        match (self.0)(file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            asked => asked.map(|()| None),
        }
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        (self.0)(file).map(|()| Vec::new())
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        (self.0)(path).map(|()| path.to_owned())
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        (self.0)(path).map(|()| Standing::Folder)
    }
}

/// What a reading of `questions` brings from `files`, which is one of the place of the first of them.
fn brings(
    files: impl Files + 'static,
    questions: impl IntoIterator<Item = Question>,
) -> Vec<asked::Outcome> {
    let world = World::new(
        Arc::new(files),
        Arc::new(Finds),
        Person::default(),
        ways::stands_still(),
    );
    let mut questions = questions.into_iter().peekable();
    let own = own(questions.peek().expect("a question"));
    let count = AtomicU64::new(0);
    let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
    for question in questions {
        let _ = reading.answer(question);
    }
    let brought = reading.ends().brought.into_iter();
    brought.map(|one| one.outcome).collect()
}

/// The place of a question about a folder itself.
fn own(asked: &Question) -> asked::Own {
    asked::Own::new(System::here(), asked.path(), By::Given)
}

/// Places that find each folder and no checkout.
struct Finds;

impl Resolve for Finds {
    fn system(&self) -> System {
        System::MacOs
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        Resolution {
            resolved: Some(folder.clone()),
            ..Resolution::default()
        }
    }
}

/// The share goes while the checkout is searched for that holds a folder. What was found by then is no answer.
#[test]
fn a_share_that_goes_in_the_search_for_a_checkout_is_told() {
    let shop = Path::new("/work/shop");
    for (says, is_known) in [
        (None, true),
        (Some(io::ErrorKind::NotFound), true),
        (Some(io::ErrorKind::HostUnreachable), false),
    ] {
        let files = Says(move |path: &Path| match says {
            Some(kind) if path.starts_with(shop) => Err(kind.into()),
            _ => Ok(()),
        });
        let world = World::new(
            Arc::new(files),
            Arc::new(Finds),
            Person::default(),
            ways::stands_still(),
        );
        let count = AtomicU64::new(0);
        let asked = Question::Resolve(named(shop));
        let own = own(&asked);
        let given = asked::Reading::new(&world, &count, (&own, None), &|_| true).answer(asked);
        assert_eq!(given.is_ok(), is_known, "{says:?}: {RULES}");
    }
}

/// The share goes in the middle of a reading. What the system says is not there after that is no answer, though the way to
/// it was there a moment ago, and nor is what it said before.
#[test]
fn a_share_that_goes_in_the_middle_of_a_reading_takes_nothing_with_it() {
    let shop = Path::new("/work/share/shop");
    // The walk to the shop asks two, the shop is one, the way to what is not there one more, and the end the last.
    let each = [(1, false), (2, false), (3, false), (4, false), (5, true)];
    let gone = shop.with_file_name("gone");
    let of_what_is_gone = [
        Question::Stamp(gone.clone()),
        Question::Standing(gone.clone()),
        Question::Stands(gone.to_str().expect("a text").into()),
    ];
    let each = each.into_iter();
    let cases = each.flat_map(|(goes_after, is_known)| {
        let of_it = of_what_is_gone.clone().into_iter();
        of_it.map(move |asked| (goes_after, is_known, asked))
    });
    for (goes_after, is_known, asked) in cases {
        let left = AtomicUsize::new(goes_after);
        let files = Says(move |path: &Path| {
            if path == Path::new("/work") {
                return Ok(());
            }
            let is_there = takes_one(&left) || !path.starts_with("/work/share");
            match path.ends_with("gone") {
                true => Err(io::ErrorKind::NotFound.into()),
                false if is_there => Ok(()),
                false => Err(io::ErrorKind::HostUnreachable.into()),
            }
        });
        let brought = brings(files, [Question::Canonical(shop.to_owned()), asked]);
        let are_known: Vec<bool> = brought.iter().map(Result::is_ok).collect();
        let is_as_it_is = are_known.iter().all(|one| *one == is_known);
        assert!(is_as_it_is, "{goes_after}, {brought:?}: {RULES}");
    }
}

/// The share gives up after some answers of a reading. The scan goes by what it had of the folder before, by whichever
/// of its names it asks.
#[test]
fn a_share_that_goes_after_some_answers_takes_no_answer_of_before() {
    let shops = ["/work/shop", "/work/Shop"].into_iter();
    let cases = shops.flat_map(|shop| (0..10).map(move |n| (shop, n % 5, n < 5)));
    for (shop, goes_after, asks_where_first) in cases {
        let names = ["/work/shop", "/work/Shop"];
        let case = Case::with(names);
        for link in names {
            case.disk.files.write(&file(link), b"1");
            case.disk.leads(link, "/share/shop");
        }
        if asks_where_first {
            case.pass(["/work/shop"]);
        } else {
            // What stands there says nothing of the share, and it was all that anybody asked so far.
            let stands = |files: &dyn Files| files.standing(Path::new("/work/shop"));
            assert!(of(&case.picture.pass(), stands).is_ok(), "the premise");
        }
        let looks_and_lists = |case: &Case| {
            let pass = case.picture.pass();
            let stands = of(&pass, |files| files.standing(Path::new(shop))).is_ok();
            (stands, looks(&pass, shop))
        };
        assert_eq!(looks_and_lists(&case), (true, says("1")), "{RULES}");
        case.disk.left.store(goes_after, Ordering::SeqCst);
        case.disk
            .turns("/share", Some(Does::Goes(io::ErrorKind::HostUnreachable)));
        for _ in 0..2 {
            let given = looks_and_lists(&case);
            assert_eq!(given, (true, says("1")), "{shop}, {goes_after}: {RULES}");
        }
        assert_eq!(
            case.silent(),
            ["/work/shop"],
            "{shop}, {goes_after}: {RULES}"
        );
    }
}

/// A file names a folder that the person has too, and which is a link to another machine. Nobody asks that machine for the
/// file, so that answer says nothing of the folder of the person, whose machine goes away.
#[test]
fn a_folder_that_a_file_names_says_nothing_of_the_one_of_the_person() {
    let case = Case::with(["/work/shop", "/net/cedar/shop"]);
    case.disk.leads("/work/shop", "/net/cedar/shop");
    let (shop, beside) = ("/work/shop", named(Path::new("/work/files")));
    let of_the_file = || {
        let known = case.picture.placed_beside(&named(Path::new(shop)), &beside);
        known.map(|known| (known.given.resolved, known.is_silent))
    };
    assert!(of_the_file().is_err(), "{RULES}");
    case.is_at_rest();
    assert_eq!(of_the_file(), Ok((None, false)), "{RULES}");
    for _ in 0..2 {
        assert_eq!(case.pass([shop]), [says("1")], "{RULES}");
    }
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/net/cedar", Some(gives_up));
    for _ in 0..3 {
        assert_eq!(case.pass([shop]), [says("1")], "{RULES}");
        assert_eq!(of_the_file(), Ok((None, false)), "{RULES}");
        case.is_at_rest();
        case.passes_by(AGAIN);
    }
    assert_eq!(case.silent(), [shop], "{RULES}");
}

/// One file of a folder gives no answer while the folder gives one, and it was written since. Nobody knows what is in it, so
/// what was in it before is not given beside the stamp of now.
#[test]
fn a_file_that_gives_no_answer_in_a_folder_that_does_is_unknown() {
    let case = Case::with(["/work/shop"]);
    assert_eq!(case.pass(["/work/shop"]), [says("1")], "{RULES}");
    case.disk.files.write(&file("/work/shop"), b"2");
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    let own = "/work/shop/.hive/project.toml";
    case.disk.turns(own, Some(gives_up));
    for _ in 0..3 {
        let given = case.pass(["/work/shop"]);
        assert_eq!(given, [Err(No::Unknown)], "{RULES}");
        assert_eq!(case.silent(), [""; 0], "the folder answers: {RULES}");
    }
    // Now the whole of it goes away, and what was in the file is no better known by that.
    case.disk.turns(own, None);
    case.disk.turns("/work/shop", Some(gives_up));
    for _ in 0..3 {
        let given = case.pass(["/work/shop"]);
        assert_eq!(given, [Err(No::Unknown)], "{RULES}");
        assert_eq!(case.silent(), ["/work/shop"], "{RULES}");
    }
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    assert_eq!(case.pass(["/work/shop"]), [says("2")], "{RULES}");
}

/// A volume goes, and its mount point goes too or stands empty. Nobody knows then where the links lead that led to it, so
/// a scan that goes on by what it had of them has that of the folders behind them too, and of those on the way. It is the
/// same where a repository holds the links, and what stands there was asked for first, which follows none of them.
#[test]
fn a_folder_behind_a_link_is_not_gone_while_the_link_leads_nowhere() {
    let ends = ["/mnt/nas/shop", "/mnt/nas/till"];
    let links = ["/work/shop", "/work/till"];
    let each = ["/mnt/nas", "/mnt/nas/shop"].map(|gone| [(gone, false), (gone, true)]);
    for (gone, is_kept) in each.into_iter().flatten() {
        let case = Case::with(ends.into_iter().chain(links).chain(["/mnt/here"]));
        if is_kept {
            case.disk.files.write(Path::new("/work/.git/HEAD"), b"");
        }
        for (link, end) in links.into_iter().zip(ends) {
            case.disk.leads(link, end);
        }
        let scans = |case: &Case| {
            let pass = case.picture.pass();
            for link in links.into_iter().filter(|_| is_kept) {
                let _ = of(&pass, |files| files.standing(Path::new(link)));
            }
            let real = of(&pass, |files| files.canonical(Path::new(links[0])));
            let way = of(&pass, |files| files.standing(Path::new("/mnt/nas")));
            (real.ok(), way.ok(), looks(&pass, ends[0]))
        };
        let known = (Some(ends[0].into()), Some(Standing::Folder), says("1"));
        for _ in 0..2 {
            assert_eq!(scans(&case), known, "{RULES}");
        }
        case.disk
            .turns(gone, Some(Does::GivesUp(io::ErrorKind::NotFound)));
        for _ in 0..3 {
            assert_eq!(scans(&case), known, "{gone}, {is_kept}: {RULES}");
            case.passes_by(AGAIN);
        }
        // The person makes a folder of the link, and nobody else says that the volume is to come back.
        lock(&case.disk.links).clear();
        case.pass(links);
        case.is_at_rest();
        case.passes_by(AGAIN);
        let _ = scans(&case);
        case.passes_by(AGAIN);
        let (_, _, end) = scans(&case);
        assert_eq!(end, Err(GONE), "{gone}, {is_kept}: {RULES}");
    }
}

/// A link in a checkout leads nowhere. The checkout is read as ever.
#[test]
fn a_link_that_leads_nowhere_holds_up_nothing_beside_it() {
    let case = Case::with(["/work", "/work/shop", "/work/real"]);
    case.disk.leads("/work/shop", "/work/real");
    let gives_up = Does::GivesUp(io::ErrorKind::NotFound);
    for round in 0..6_u32 {
        let text = format!("{round}");
        case.disk.files.write(&file("/work"), text.as_bytes());
        let given = case.pass(["/work/shop", "/work"]);
        assert_eq!(given[0], says("1"), "{round}: {RULES}");
        assert_eq!(given[1], says(&text), "{round}: {RULES}");
        case.disk.turns("/work/real", Some(gives_up));
        case.passes_by(AGAIN);
    }
}

/// Folders that nobody read yet lie beside as many dead ones as are asked at most. They are read within some minutes.
#[test]
fn a_new_folder_waits_for_no_dead_one_to_come_back() {
    let named = |name: &str, many: usize| {
        (0..many)
            .map(|n| format!("/work/{name}-{n}"))
            .collect::<Vec<_>>()
    };
    let (dead, good) = (named("a", 3 * MISSES), named("b", 20));
    let case = Case::with(dead.iter().chain(&good).map(String::as_str));
    for folder in &dead {
        case.disk.turns(folder, Some(Does::Hangs));
    }
    for _ in 0..4 {
        case.pass(dead.iter().map(String::as_str));
    }
    let all = || dead.iter().chain(&good).map(String::as_str);
    for _ in 0..3 {
        case.pass(all());
        case.passes_by(AGAIN);
    }
    let given = case.pass(good.iter().map(String::as_str));
    assert_eq!(given, vec![says("1"); 20], "{RULES}");
    let threads = case.threads();
    assert!(threads <= 2 * LANES + LATE / 2, "{threads}: {RULES}");
}

/// Whoever is woken takes his time. The others are read meanwhile.
#[test]
fn a_slow_listener_holds_no_reader() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns("/work/shop", Some(gives_up));
    case.pass(both);
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    let gate = Arc::new(Mutex::new(()));
    let (held, waits) = (lock(&gate), Arc::clone(&gate));
    let (tells, hears) = std::sync::mpsc::channel();
    case.picture.on_answer(move || {
        let _ = tells.send(());
        drop(lock(&waits));
    });
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    case.pass(["/work/shop"]);
    hears.recv_timeout(SOON).expect("somebody is woken");
    for round in 0..10_u32 {
        let text = round.to_string();
        case.disk.files.write(&file("/work/till"), text.as_bytes());
        let pass = case.picture.pass();
        assert_eq!(looks(&pass, "/work/till"), says(&text), "{RULES}");
        assert!(!pass.is_spent.load(Ordering::SeqCst), "it waited: {RULES}");
    }
    drop(held);
}

/// The clock is set back by an hour. What was to be asked again in a minute is asked in no more than that.
#[test]
fn a_clock_that_is_set_back_puts_nothing_off() {
    let case = Case::with(["/work/shop"]);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.passes_by(GIVEN_UP);
    case.disk.turns("/work/shop", Some(gives_up));
    case.pass(["/work/shop"]);
    case.disk.turns("/work/shop", None);
    case.clock
        .set("2026-03-01T09:00:00.000Z".parse().expect("a time"));
    assert_eq!(case.pass(["/work/shop"]), [says("1")], "{RULES}");
}

/// The way to a folder leads through a link of this node. A folder that is gone behind it is gone, and one behind a link
/// that leads nowhere is not.
#[test]
fn what_is_gone_behind_a_link_of_this_node_is_gone() {
    let case = Case::with(["/srv/work/shop"]);
    for (link, to) in [("/here", "/srv"), ("/out", "/Volumes/Out")] {
        case.disk.leads(link, to);
    }
    let stands = |path: &str| {
        of(&case.picture.pass(), |files| {
            files.standing(Path::new(path))
        })
    };
    assert_eq!(stands("/here/work/shop"), Ok(Standing::Folder), "{RULES}");
    assert_eq!(stands("/here/gone/shop"), Err(GONE), "{RULES}");
    assert_eq!(stands("/out/gone/shop"), Err(No::Unknown), "{RULES}");
}

/// The clock is set back by an hour while a folder is read. The reading is late no later than any other.
#[test]
fn a_reading_is_late_by_a_clock_that_was_set_back() {
    let case = Case::with(["/work/shop"]);
    case.passes_by(GIVEN_UP);
    case.disk.turns("/work/shop", Some(Does::Dawdles));
    assert_eq!(case.placed("/work/shop"), None, "{RULES}");
    case.clock
        .set("2026-03-01T09:00:00.000Z".parse().expect("a time"));
    drop(case.picture.pass());
    assert_eq!(case.silent(), [""; 0], "{RULES}");
    case.passes_by(SOON);
    drop(case.picture.pass());
    assert_eq!(case.silent(), ["/work/shop"], "{RULES}");
    case.disk.turns("/work/shop", None);
}

/// What a repository holds, and what a file names, is asked for name by name, and a link is read and never followed. A pull
/// puts links to another machine where folders were. Nothing is asked of that machine for any reason for which a reader
/// asks: as somebody asks who walked the old way, ahead of a pass, in the turn of a folder that gives no answer, for the
/// whole folder, and at the end of a reading.
#[test]
fn nothing_that_a_repository_holds_has_another_machine_asked() {
    let shops: Vec<String> = (0..2 * MISSES).map(|n| format!("/work/a-{n}")).collect();
    let dead: Vec<String> = (0..MISSES).map(|n| format!("/work/b-{n}")).collect();
    let held = ["{}/.hive/roles", "{}/parts/deep/roles", "{}/part/.hive"];
    let turned = ["{}/.hive/roles", "{}/parts", "{}/part"];
    let elsewhere = "/net/cedar/work";
    let of_each = |texts: &[&str]| {
        let of = |shop: &String| texts.iter().map(|text| text.replace("{}", shop)).collect();
        shops
            .iter()
            .flat_map(|shop| -> Vec<String> { of(shop) })
            .collect::<Vec<_>>()
    };
    let case = Case::with(dead.iter().map(String::as_str));
    for shop in &shops {
        case.disk
            .files
            .write(&Path::new(shop).join(".git/HEAD"), b"");
    }
    for folder in of_each(&held).iter().chain(&of_each(&["{}/named"])) {
        let file = Path::new(folder).join("reviewer.md");
        case.disk.files.write(&file, b"a role");
    }
    for file in ["reviewer.md", "deep/roles/reviewer.md", ".hive/reviewer.md"] {
        let file = Path::new(elsewhere).join(file);
        case.disk.files.write(&file, b"another role");
    }
    let to_cedar = |links: &[String]| {
        let links = links.iter().map(|link| (link.into(), elsewhere.into()));
        lock(&case.disk.links).extend(links);
    };
    let beside = named(Path::new("/work/files"));
    // How many of the questions have an answer.
    let asks = |view: &dyn Answers| {
        let is_known = |is: Result<bool, Unsure<bool>>| usize::from(is == Ok(true));
        let mut known = 0;
        for folder in of_each(&held) {
            let folder = Path::new(&folder);
            let file = folder.join("reviewer.md");
            let text = file.to_str().expect("a text");
            known += is_known(asked::made(view, |files, _| files.entries(folder).is_ok()));
            known += is_known(asked::made(view, |files, _| files.standing(&file).is_ok()));
            known += is_known(asked::made(view, |files, _| files.read_here(&file).is_ok()));
            let stands = asked::made(view, |_, places| places.stands(text) == Stands::File);
            known += is_known(stands);
        }
        for folder in of_each(&["{}/named"]) {
            let folder = named(Path::new(&folder));
            let resolves = |_: &dyn Files, places: &dyn Resolve| {
                places.resolve_named(&folder, &beside).resolved.is_some()
            };
            known += is_known(asked::made(view, resolves));
        }
        known
    };
    let all = 13 * shops.len();
    for _ in 0..2 {
        asks(&case.picture.pass());
    }
    assert_eq!(asks(&case.picture.memory()), all, "the premise");
    case.is_at_rest();
    assert_eq!(case.disk.count(elsewhere), 0, "the premise");

    to_cedar(&of_each(&turned));
    to_cedar(&of_each(&["{}/named"]));
    let passes = || {
        case.pass(dead.iter().map(String::as_str));
        case.is_at_rest();
        case.passes_by(AGAIN);
    };
    let is_asked_nothing = |why: &str| {
        case.is_at_rest();
        let asked = lock(&case.disk.asked).clone();
        let asked = asked.iter().find(|path| path.starts_with(elsewhere));
        assert_eq!(asked, None, "{why}: {RULES}");
    };
    passes();
    is_asked_nothing("ahead of a pass");
    asks(&case.picture.memory());
    asks(&case.picture.pass());
    is_asked_nothing("by whoever walked the old way");
    for shop in &shops {
        case.picture.look(Path::new(shop), WITHIN);
    }
    is_asked_nothing("for the whole folder");
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    for folder in &dead {
        case.disk.turns(folder, Some(gives_up));
    }
    for _ in 0..3 {
        asks(&case.picture.memory());
        passes();
    }
    // What nobody asked before, at such a link and behind one.
    to_cedar(&["/work/a-0/new".to_owned()]);
    for new in ["/work/a-0/new", "/work/a-0/new/deep"] {
        let _ = case.picture.placed_beside(&named(Path::new(new)), &beside);
        let _ = of(&case.picture.memory(), |files| {
            files.entries(Path::new(new))
        });
    }
    for folder in &shops {
        case.disk.turns(folder, Some(gives_up));
    }
    for _ in 0..8 * shops.len() {
        passes();
    }
    is_asked_nothing("in the turn of a folder that gives no answer");
    for folder in dead.iter().chain(&shops) {
        case.disk.turns(folder, None);
    }
    for _ in 0..3 {
        passes();
        asks(&case.picture.memory());
    }
    is_asked_nothing("once they answer again");

    // The person puts the folders back.
    lock(&case.disk.links).clear();
    for _ in 0..3 {
        passes();
        asks(&case.picture.memory());
    }
    case.is_at_rest();
    assert_eq!(asks(&case.picture.memory()), all, "{RULES}");
}

/// The place whose turn it is below a quiet folder is a link that leads elsewhere. The next one there has its turn then, and
/// all of the folder is read once it answers.
#[test]
fn a_quiet_folder_goes_on_to_the_next_where_its_place_lies_elsewhere() {
    let dead: Vec<String> = (0..LANES).map(|n| format!("/work/a-{n}")).collect();
    let link = "/work/link";
    let case = Case::with(dead.iter().map(String::as_str).chain([link]));
    case.disk.leads(link, "/Volumes/Here/link");
    let items = |folder: &str| Question::Items(Path::new(folder).join(".hive"));
    let asks = |folder: &str| {
        let items = |files: &dyn Files| files.items(&Path::new(folder).join(".hive"));
        of(&case.picture.memory(), items).is_ok()
    };
    for folder in &dead {
        case.disk.turns(folder, Some(Does::Dawdles));
        assert!(!asks(folder), "{RULES}");
    }
    assert!(!asks(link), "{RULES}");
    let is_read = |state: &State| state.says(&items(link)).is_ok();
    assert!(!is_read(&lock(&case.picture.of.state)), "it has no lane");
    // The others are late now, and the turn is that of the link.
    case.passes_by(SOON);
    drop(case.picture.pass());
    case.until(is_read);
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    for folder in &dead {
        case.disk.turns(folder, Some(gives_up));
    }
    case.is_at_rest();
    assert_eq!(case.silent(), ["/work"], "{RULES}");
    for folder in &dead {
        case.disk.turns(folder, None);
    }
    for _ in 0..2 {
        case.passes_by(AGAIN);
        drop(case.picture.pass());
        case.is_at_rest();
    }
    assert!(dead.iter().all(|folder| asks(folder)), "{RULES}");
    assert_eq!(case.silent(), [""; 0], "{RULES}");
}

/// A checkout that is a link is asked no more often than another one.
#[test]
fn a_link_that_leads_somewhere_costs_no_question_more() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    case.disk.leads("/work/shop", "/srv/shop");
    for _ in 0..3 {
        case.pass(both);
        case.is_at_rest();
    }
    case.disk.count("/");
    assert_eq!(case.pass(both), [says("1"), says("1")], "{RULES}");
    let (link, plain) = (case.disk.count("/srv/shop"), case.disk.count("/work/till"));
    assert!(plain > 0, "the premise");
    assert_eq!(link, plain, "{RULES}");
}

/// The person has a link lead elsewhere. Where it led before is a folder as any other from then on: it is gone where it is
/// not there, whatever becomes of the link.
#[test]
fn where_a_link_led_before_is_a_folder_as_any_other() {
    let (link, before, now) = ("/work/shop", "/mnt/nas/shop", "/mnt/new/shop");
    let case = Case::with([link, now, "/mnt/nas/till", "/mnt/here"]);
    case.disk.leads(link, before);
    let gone = Some(Does::GivesUp(io::ErrorKind::NotFound));
    assert_eq!(case.pass([link, before]), [says("1"), says("1")], "{RULES}");
    lock(&case.disk.links).clear();
    case.disk.leads(link, now);
    case.disk.files.write(&file(now), b"1");
    assert_eq!(case.pass([link, before]), [says("1"), says("1")], "{RULES}");
    case.disk.turns("/mnt/new", gone);
    case.disk.turns(before, gone);
    for _ in 0..3 {
        let given = case.pass([link, before]);
        assert_eq!(given, [says("1"), Err(GONE)], "{RULES}");
        case.passes_by(AGAIN);
    }
}

/// The person makes a folder of a link to a share. It lies where it stands from then on, also where nobody asked for its
/// canonical path, so it is read while the share gives no answer.
#[test]
fn a_link_that_became_a_folder_lies_where_it_stands() {
    let (link, share) = ("/work/shop", "/Volumes/Share");
    let others: Vec<String> = (0..MISSES).map(|n| format!("{share}/till-{n}")).collect();
    let others = || others.iter().map(String::as_str);
    let case = Case::with(others().chain([link]));
    case.disk.leads(link, "/Volumes/Share/shop");
    let files = Path::new(link).join(".hive");
    let lists = || {
        let items = of(&case.picture.pass(), |disk| disk.entries(&files));
        items.map(|items| items.len())
    };
    assert_eq!(lists(), Ok(1), "{RULES}");
    lock(&case.disk.links).clear();
    case.disk.files.write(&file(link), b"1");
    assert_eq!(lists(), Ok(1), "{RULES}");
    case.pass(others());
    case.disk
        .turns(share, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    for _ in 0..3 {
        case.pass(others());
        case.is_at_rest();
    }
    assert_eq!(case.silent(), [share], "{RULES}");
    case.disk.files.write(&files.join("a.md"), b"1");
    let _ = lists();
    assert_eq!(lists(), Ok(2), "{RULES}");
}

/// Links that were never read lead to a share that gives no answer, as at a start of the daemon, and lie beside folders that
/// do. The first of them say it of the share by the text of the link, and no other holds up anything, whether somebody
/// asks for them or a file names them.
#[test]
fn links_to_a_dead_share_hold_up_nothing_that_lies_beside_them() {
    let links: Vec<String> = (0..60).map(|n| format!("/work/a-{n}")).collect();
    let good: Vec<String> = (0..20).map(|n| format!("/work/b-{n}")).collect();
    let all = || links.iter().chain(&good).map(String::as_str);
    let beside = named(Path::new("/work/files"));
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    for (does, by_a_file) in [
        (gives_up, false),
        (Does::Dawdles, false),
        (gives_up, true),
        (Does::Dawdles, true),
    ] {
        let case = Case::with(all());
        for (n, link) in links.iter().enumerate() {
            case.disk.leads(link, &format!("/Volumes/Share/shop-{n}"));
        }
        case.disk.turns("/Volumes/Share", Some(does));
        let asks = |folder: &str| {
            if by_a_file {
                let folder = named(Path::new(folder));
                return case.picture.placed_beside(&folder, &beside).is_ok();
            }
            let items = |files: &dyn Files| files.items(&Path::new(folder).join(".hive"));
            of(&case.picture.memory(), items).is_ok()
        };
        let unread = all().filter(|folder| !asks(folder)).count();
        assert!(unread >= links.len(), "the premise");
        if does == Does::Dawdles {
            // Twice as many as there are lanes ask the share, each for as long as a pass waits.
            for _ in 0..2 {
                case.hang_all_at("/Volumes/Share");
                case.passes_by(SOON);
                drop(case.picture.pass());
            }
        }
        case.until(|state| state.in_time() == 0);
        assert!(good.iter().all(|folder| asks(folder)), "{does:?}: {RULES}");
        case.until(|state| state.in_time() == 0);
        assert_eq!(case.silent(), ["/Volumes/Share"], "{does:?}: {RULES}");
        let threads = case.threads();
        assert!(threads <= 2 * LANES + 2 * MISSES, "{threads}: {RULES}");
        case.disk.turns("/Volumes/Share", None);
        case.is_at_rest();
        for _ in 0..3 {
            case.passes_by(AGAIN);
            drop(case.picture.pass());
            case.is_at_rest();
        }
        // What a file names is asked for anew where its answer is old.
        let _ = all().filter(|folder| asks(folder)).count();
        case.is_at_rest();
        assert!(all().all(asks), "{does:?}: {RULES}");
    }
}

/// A checkout without an answer keeps what was brought of it, holds one thread for as long as it hangs, and takes
/// nothing from the others: each pass reads them anew. Once it answers, the next pass has it as any other.
#[test]
fn a_checkout_that_hangs_keeps_its_last_answers_and_one_thread() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    assert_eq!(case.pass(both), [says("1"), says("1")], "{RULES}");
    let before = case.threads();

    case.disk.turns("/work/shop", Some(Does::Hangs));
    for folder in both {
        case.disk.files.write(&file(folder), b"2");
    }
    case.disk.count("/work/shop");
    for round in 0..1_000 {
        let given = case.pass(both);
        assert_eq!(given, [says("1"), says("2")], "round {round}: {RULES}");
    }
    assert_eq!(
        case.disk.count_from("/work/shop", 1),
        1,
        "asked once: {RULES}"
    );
    assert!(
        case.threads() <= before + 1,
        "{} after {before}: {RULES}",
        case.threads()
    );
    assert_eq!(case.silent(), ["/work/shop"], "{RULES}");

    case.disk.turns("/work/shop", None);
    case.is_back("/work/shop");
    assert_eq!(case.pass(both), [says("2"), says("2")], "{RULES}");
    assert_eq!(case.silent(), [""; 0], "{RULES}");
}

/// A checkout that needs longer than a pass waits is late each time, and is read all the same.
#[test]
fn a_slow_checkout_is_there_for_the_pass_after() {
    let case = Case::with(["/work/shop"]);
    case.disk.turns("/work/shop", Some(Does::Hangs));
    let given = case.pass(["/work/shop"]);
    assert_eq!(given, [Err(No::Unknown)], "never read: {RULES}");
    let mut given = Vec::new();
    for round in 1..=12_u8 {
        // The disk comes to an end between two passes.
        case.disk
            .files
            .write(&file("/work/shop"), &[b'0' + round / 10, b'0' + round % 10]);
        case.disk.turns("/work/shop", None);
        case.is_back("/work/shop");
        case.disk.turns("/work/shop", Some(Does::Hangs));
        given.extend(case.pass(["/work/shop"]));
    }
    case.disk.turns("/work/shop", None);
    let given: BTreeSet<String> = given.into_iter().filter_map(Result::ok).collect();
    assert!(given.len() > 1, "it stands still at {given:?}: {RULES}");
}

/// A share that the system gives up gave no answer: what was known stands, nobody hears that it answers, and it is
/// asked again after a minute alone. An answer is news once, whatever it says.
#[test]
fn an_error_by_which_the_system_gives_up_is_no_answer() {
    let case = Case::with(["/work/shop"]);
    assert_eq!(case.pass(["/work/shop"]), [says("1")], "{RULES}");
    assert_eq!(
        case.picture.look(Path::new("/work/shop"), WITHIN),
        Looked::Now,
        "{RULES}"
    );
    let known = case.placed("/work/shop");
    assert!(known.is_some(), "{RULES}");

    for kind in [io::ErrorKind::HostUnreachable, io::ErrorKind::TimedOut] {
        case.disk.turns("/work/shop", Some(Does::GivesUp(kind)));
        case.passes_by(AGAIN);
        case.disk.count("/work/shop");
        for _ in 0..100 {
            assert_eq!(case.pass(["/work/shop"]), [says("1")], "{kind}: {RULES}");
            assert_eq!(case.placed("/work/shop"), known, "{kind}: {RULES}");
            assert_eq!(
                case.picture.look(Path::new("/work/shop"), WITHIN),
                Looked::Before,
                "{RULES}"
            );
        }
        let asked = case.disk.count("/work/shop");
        assert!(
            (1..=8).contains(&asked),
            "{asked} questions in one minute: {RULES}"
        );
        assert_eq!(case.silent(), ["/work/shop"], "{RULES}");
    }
    // Till was never read, so whoever asks for it hears of it.
    assert_eq!(case.placed("/work/till"), None, "{RULES}");
    case.hears(1..=1);

    case.disk.turns("/work/shop", None);
    case.disk.files.remove(&file("/work/shop"));
    case.disk.files.write(Path::new("/work/till/readme"), b"");
    case.passes_by(AGAIN);
    let gone = case.pass(["/work/shop"]);
    assert_eq!(gone, [Err(GONE)], "{RULES}");
    assert_eq!(
        case.picture.look(Path::new("/work/shop"), WITHIN),
        Looked::Now,
        "{RULES}"
    );
    let nothing = Resolution::default();
    assert_eq!(case.placed("/work/shop"), Some(nothing), "{RULES}");
    case.is_at_rest();
    let woken = case.woken();
    assert_eq!(
        woken, 1,
        "nobody was told that the shop is unknown: {RULES}"
    );
}

/// "Not there" is no answer where the way to it is not there either, as on a drive that is out.
#[cfg(windows)]
#[test]
fn nothing_is_there_only_where_the_way_to_it_is() {
    let folders = [r"Q:\shop", r"C:\work\shop"];
    let case = Case::with(folders);
    assert_eq!(case.pass(folders), [says("1"), says("1")], "{RULES}");
    let by_a_file = || {
        let (shop, beside) = (named(Path::new(folders[0])), named(Path::new(r"C:\work")));
        let known = case.picture.placed_beside(&shop, &beside);
        case.is_at_rest();
        known.map(|known| (known.given.resolved.is_some(), known.is_silent))
    };
    assert!(by_a_file().is_err(), "{RULES}");
    assert_eq!(by_a_file(), Ok((true, false)), "{RULES}");
    case.disk.files.remove(&file(folders[1]));
    case.disk
        .files
        .write(Path::new(r"C:\work\till\readme"), b"");
    // The system says "not found" of every folder of the drive, and of the drive.
    let gone = io::ErrorKind::NotFound;
    case.disk.turns("Q:", Some(Does::GivesUp(gone)));
    assert_eq!(case.pass(folders), [says("1"), Err(GONE)], "{RULES}");
    let _ = by_a_file();
    assert_eq!(by_a_file(), Ok((true, true)), "{RULES}");
}

/// Nor is it one where a link on the way leads to nothing, as to a folder of a drive that is out.
#[cfg(unix)]
#[test]
fn nothing_is_there_only_where_the_way_to_it_is() {
    let home = Home::new("picture-way").expect("a folder of the test");
    let home = std::fs::canonicalize(home.folder()).expect("it is there");
    std::os::unix::fs::symlink(home.join("out"), home.join("link")).expect("a link");
    let world = World::new(
        Arc::new(Disk),
        Arc::new(Folders),
        Person::default(),
        ways::stands_still(),
    );
    let count = AtomicU64::new(0);
    for (folder, is_an_answer) in [("link/shop", false), ("gone/shop", true)] {
        let path = home.join(folder);
        for question in [
            Question::Standing(path.clone()),
            Question::Canonical(path.clone()),
            Question::Entries(path.clone()),
            Question::Stamp(path.clone()),
            Question::Resolve(named(&path)),
        ] {
            let own = own(&question);
            let reading = asked::Reading::new(&world, &count, (&own, None), &|_| true);
            let _ = reading.answer(question.clone());
            let mut brought = reading.ends().brought.into_iter();
            let answers = brought.any(|one| one.question == question && one.outcome.is_ok());
            assert_eq!(answers, is_an_answer, "{question:?}: {RULES}");
        }
    }
}

/// What a scan asks each time is brought together, before it asks: then the disk is asked nothing more.
#[test]
fn a_pass_brings_at_once_what_the_pass_before_asked() {
    let folders: Vec<String> = (0..20).map(|n| format!("/work/shop-{n}")).collect();
    let all = || folders.iter().map(String::as_str);
    let case = Case::with(all());
    case.pass(all());
    let pass = case.picture.pass();
    assert!(case.disk.count("/work") > 0, "{RULES}");
    for folder in all() {
        let canonical = of(&pass, |files| files.canonical(Path::new(folder)));
        assert!(canonical.is_ok(), "{RULES}");
        let items = of(&pass, |files| files.items(&Path::new(folder).join(".hive")));
        assert_eq!(items.expect("it answers").len(), 1, "{RULES}");
    }
    assert_eq!(case.disk.count("/work"), 0, "{RULES}");
    // A scan reads every file again after some passes, whatever its stamp says.
    let file = file("/work/shop-1");
    assert!(of(&pass, |files| files.read(&file)).is_ok(), "{RULES}");
    for _ in 1..VERIFY_EVERY {
        case.pass(["/work/shop-2"]);
    }
    let pass = case.picture.pass();
    assert!(case.disk.count("/work/shop-1") > 0, "{RULES}");
    assert!(of(&pass, |files| files.read(&file)).is_ok(), "{RULES}");
    assert_eq!(case.disk.count("/work/shop-1"), 0, "{RULES}");
}

/// Folders that are new or were late take no reader of those that answer.
#[test]
fn new_folders_that_are_slow_take_no_lane_of_the_others() {
    let slow: Vec<String> = (0..2 * LANES).map(|n| format!("/work/a-{n}")).collect();
    let case = Case::with(slow.iter().map(String::as_str).chain(["/work/till"]));
    assert_eq!(case.pass(["/work/till"]), [says("1")], "{RULES}");
    for folder in &slow {
        case.disk.turns(folder, Some(Does::Dawdles));
        let memory = case.picture.memory();
        let items = of(&memory, |files| files.items(Path::new(folder)));
        assert_eq!(items, Err(No::Unknown), "{RULES}");
    }
    case.disk.files.write(&file("/work/till"), b"2");
    let pass = case.picture.pass();
    assert_eq!(looks(&pass, "/work/till"), says("2"), "{RULES}");
    assert!(!pass.is_spent.load(Ordering::SeqCst), "it waited: {RULES}");
    for folder in &slow {
        case.disk.turns(folder, None);
    }
}

/// Since when a folder gives no answer: since the last place below it went, and not since one that was dead for long.
/// Where one place answers again, that of the others stays.
#[test]
fn since_when_a_folder_is_quiet() {
    let on = |folder: &str| {
        (0..MISSES)
            .map(|n| format!("/Volumes/Share/{folder}/shop-{n}"))
            .collect::<Vec<_>>()
    };
    let folders = [on("a"), on("b")].concat();
    let all = || folders.iter().map(String::as_str);
    let case = Case::with(all());
    case.pass(all());
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    let since = || {
        let silent = case.picture.silent();
        let silent = silent
            .into_iter()
            .map(|one| (one.at.display().to_string(), one.since));
        silent.collect::<Vec<_>>()
    };
    let old = case.clock.now();
    case.disk.turns(&folders[0], Some(gives_up));
    case.pass(all());
    assert_eq!(since(), [(folders[0].clone(), old)], "{RULES}");
    case.passes_by(GIVEN_UP);
    let went = case.clock.now();
    case.disk.turns(&folders[0], None);
    case.disk.turns("/Volumes/Share", Some(gives_up));
    for _ in 0..3 {
        case.pass(all());
        case.is_at_rest();
    }
    let share = "/Volumes/Share".to_owned();
    assert_eq!(since(), [(share, went)], "{RULES}");
    case.disk.turns("/Volumes/Share", None);
    case.disk.turns("/Volumes/Share/b", Some(gives_up));
    for _ in 0..2 * folders.len() {
        case.passes_by(AGAIN);
        case.pass(all());
        case.is_at_rest();
    }
    let rest = "/Volumes/Share/b".to_owned();
    assert_eq!(since(), [(rest, went)], "{RULES}");
}

/// A reading for which nobody waits is late by the clock, so that a pass waits for it no more, and it takes the lane of
/// no other.
#[test]
fn a_reading_for_which_nobody_waits_is_late_by_the_clock() {
    let slow: Vec<String> = (0..LANES).map(|n| format!("/work/a-{n}")).collect();
    let slow = || slow.iter().map(String::as_str);
    let case = Case::with(slow().chain(["/work/till"]));
    for _ in 0..2 {
        case.pass(slow().chain(["/work/till"]));
    }
    for folder in slow() {
        case.disk.turns(folder, Some(Does::Dawdles));
        // As if a pass had begun since, so that the memory has it brought anew.
        lock(&case.picture.of.state).last.pass += 1;
        let items = |files: &dyn Files| files.items(&Path::new(folder).join(".hive"));
        assert!(of(&case.picture.memory(), items).is_ok(), "{RULES}");
    }
    assert_eq!(case.silent(), [""; 0], "nobody waited yet: {RULES}");
    // The next pass has them brought again, as the last one asked for them.
    for folder in slow() {
        let mut state = lock(&case.picture.of.state);
        let pass = state.last.pass;
        let items = Question::Items(Path::new(folder).join(".hive"));
        state.last.is_used(&items, pass);
    }
    case.passes_by(SOON);
    case.disk.files.write(&file("/work/till"), b"2");
    let pass = case.picture.pass();
    assert_eq!(looks(&pass, "/work/till"), says("2"), "{RULES}");
    assert!(!pass.is_spent.load(Ordering::SeqCst), "it waited: {RULES}");
    let silent = case.silent();
    assert!(
        silent == ["/work"] || silent.len() == LANES,
        "{silent:?}: {RULES}"
    );
    for folder in slow() {
        case.disk.turns(folder, None);
    }
}

/// Whatever the folders do, and in whatever order: the counts of the readers are right, the threads have their bound,
/// no pass gives a folder that never answered as one that is not there, and in the end all of it is read.
#[test]
fn whatever_the_folders_do_the_readers_end_where_they_began() {
    for seed in 1..=4_u64 {
        any_order(seed);
    }
}

fn any_order(seed: u64) {
    let shares = (0..7).map(|n| format!("/Volumes/share-{n}"));
    let volumes: Vec<String> = ["/work".to_owned()].into_iter().chain(shares).collect();
    let folders: Vec<String> = (volumes.iter())
        .flat_map(|volume| (0..8).map(move |n| format!("{volume}/shop-{n}")))
        .collect();
    let all = || folders.iter().map(String::as_str);
    let case = Case::with(all());
    let mut drawn = seed;
    let mut draws = |below: usize| {
        drawn = drawn
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(seed | 1);
        usize::try_from(drawn >> 40).expect("a small number") % below
    };
    let (mut known, mut found) = (BTreeSet::new(), 0);
    for round in 0..300 {
        // A folder that hangs from now on is late from its next reading on, and one that began before is not.
        case.until(|state| state.in_time() == 0);
        let at = &folders[draws(folders.len())];
        match draws(8) {
            0 | 1 => case.disk.turns(at, Some(Does::Hangs)),
            2 => case
                .disk
                .turns(at, Some(Does::GivesUp(io::ErrorKind::TimedOut))),
            3 => case.disk.turns(&volumes[1 + draws(7)], Some(Does::Hangs)),
            4 => case.disk.turns(&volumes[draws(8)], None),
            _ => case.disk.turns(at, None),
        }
        match draws(4) {
            0 => {
                case.picture.look(Path::new(at), WITHIN);
            }
            1 => {
                case.placed(at);
            }
            _ => {}
        }
        // Somebody asks for a folder that is not there, or of which nobody knows.
        let new = format!("{}/new-{}", volumes[draws(8)], draws(20));
        let memory = case.picture.memory();
        let new = of(&memory, |files| files.standing(Path::new(&new)));
        assert!(matches!(new, Err(GONE | No::Unknown)), "{new:?}: {RULES}");
        found += usize::from(new == Err(GONE));
        for (folder, given) in all().zip(case.pass(all())) {
            match given {
                Ok(text) => {
                    assert_eq!(text, "1", "seed {seed}, round {round}, {folder}: {RULES}");
                    known.insert(folder);
                }
                Err(no) => {
                    let is_new = !known.contains(folder);
                    assert_eq!(no, No::Unknown, "seed {seed}, {folder}: {RULES}");
                    assert!(
                        is_new,
                        "seed {seed}, round {round}, {folder} was known: {RULES}"
                    );
                }
            }
        }
        lock(&case.picture.of.state).is_sound();
        assert!(
            case.threads() <= 2 * LANES + LATE + 1,
            "seed {seed}: {RULES}"
        );
        case.passes_by(Duration::from_secs(20));
    }
    assert!(found > 0, "the premise: some are found");
    for at in all().chain(volumes.iter().map(String::as_str)) {
        case.disk.turns(at, None);
    }
    for folder in all() {
        case.disk.files.write(&file(folder), b"2");
    }
    for _ in 0..4 {
        case.is_at_rest();
        case.passes_by(AGAIN);
        case.pass(all());
    }
    assert_eq!(
        case.pass(all()),
        vec![says("2"); folders.len()],
        "seed {seed}: {RULES}"
    );
    assert_eq!(case.silent(), [""; 0], "seed {seed}: {RULES}");
}

/// An answer that comes late says how it was when it was asked for, and is as old as that.
#[test]
fn a_late_answer_is_as_old_as_its_question() {
    let case = Case::with(["/work/shop"]);
    let shop = named(Path::new("/work/shop"));
    case.disk.turns("/work/shop", Some(Does::Hangs));
    let began = case.clock.now();
    assert!(case.picture.placed(&shop).is_err(), "{RULES}");
    case.hang_all_at("/work/shop");
    case.passes_by(AGAIN);
    case.disk.turns("/work/shop", None);
    case.is_at_rest();
    let known = case.picture.placed(&shop).map(|known| known.brought);
    assert_eq!(known.ok(), Some(began), "{RULES}");
}

/// The late answer to a question never takes the place of what a later question brought.
#[test]
fn a_late_answer_puts_nothing_newer_back() {
    let case = Case::with(["/work/shop"]);
    let shop = Path::new("/work/shop");
    let question = Question::Read(file("/work/shop"));
    let brought = |asked: u64, text: &str| asked::Brought {
        question: question.clone(),
        asked,
        at: case.clock.now(),
        outcome: Ok(Answer::Bytes(text.as_bytes().into())),
        answers: true,
    };
    assert_eq!(case.picture.look(shop, WITHIN), Looked::Now, "{RULES}");
    let mut state = lock(&case.picture.of.state);
    let place = case.picture.of.place(&mut state, &question);
    for (asked, text, stands) in [(7, "7", "7"), (5, "5", "7"), (9, "9", "9"), (8, "8", "9")] {
        state.last.takes(place, brought(asked, text));
        let stands = Answer::Bytes(stands.as_bytes().into());
        let said = state.says(&question).map(|known| known.given);
        assert_eq!(said, Ok(stands), "{asked}: {RULES}");
    }
}

/// Hundreds of checkouts on a share that goes away are waited for once, by a handful of threads, and are asked no more
/// but by one place now and then. The checkouts on another volume are read in each pass. Once the share answers, all
/// of it is read again.
#[test]
fn a_share_that_goes_away_holds_a_handful_of_threads_whatever_lies_on_it() {
    let on = |volume: &str| {
        (0..300)
            .map(|n| format!("{volume}/shop-{n}"))
            .collect::<Vec<_>>()
    };
    let (away, here) = (on("/Volumes/Share"), on("/work"));
    let all = || away.iter().chain(&here).map(String::as_str);
    let case = Case::with(all());
    let ones = vec![says("1"); 600];
    assert_eq!(case.pass(all()), ones, "{RULES}");
    assert_eq!(case.pass(all()), ones, "{RULES}");
    let most = 2 * LANES;
    assert!(case.threads() <= most, "{}: {RULES}", case.threads());

    case.disk.turns("/Volumes/Share", Some(Does::Hangs));
    for folder in all() {
        case.disk.files.write(&file(folder), b"2");
    }
    case.disk.count("/Volumes/Share");
    let given: Vec<_> = [vec![says("1"); 300], vec![says("2"); 300]].concat();
    for _ in 0..20 {
        assert_eq!(case.pass(all()), given, "{RULES}");
    }
    assert_eq!(
        case.disk.count_from("/Volumes/Share", 2 * MISSES),
        2 * MISSES,
        "{RULES}"
    );
    assert_eq!(
        case.silent(),
        ["/Volumes/Share"],
        "once for all of it: {RULES}"
    );
    for _ in 0..10 {
        case.passes_by(AGAIN);
        assert_eq!(case.pass(all()), given, "{RULES}");
    }
    let threads = case.threads();
    assert!(threads <= most + 2 * MISSES, "{threads}: {RULES}");

    case.disk.turns("/Volumes/Share", None);
    let given = case.pass_once_it_is_back(all());
    assert_eq!(given, vec![says("2"); 600], "{RULES}");
}

/// More folders than make the one above them quiet give up at once, and others beside them answer. Those are read in each
/// pass, or in the one after where the dead ones were asked first.
#[test]
fn a_few_dead_folders_beside_good_ones_hold_up_no_other() {
    let named = |name: &str, many: usize| {
        (0..many)
            .map(|n| format!("/work/{name}-{n}"))
            .collect::<Vec<_>>()
    };
    for last in [0, MISSES] {
        let (dead, good, last) = (named("a", 2 * MISSES), named("b", 20), named("c", last));
        let all = || dead.iter().chain(&last).chain(&good).map(String::as_str);
        let in_turn = || dead.iter().chain(&good).chain(&last).map(String::as_str);
        let case = Case::with(all());
        assert!(case.pass(in_turn()).iter().all(Result::is_ok), "{RULES}");
        for folder in dead.iter().chain(&last) {
            let gives_up = Does::GivesUp(io::ErrorKind::NotConnected);
            case.disk.turns(folder, Some(gives_up));
        }
        let gone = dead.len() + last.len();
        for round in 0..50_u32 {
            let text = format!("{round}");
            for folder in &good {
                case.disk.files.write(&file(folder), text.as_bytes());
            }
            let mut given = case.pass(all());
            if !last.is_empty() {
                case.is_at_rest();
                given = case.pass(all());
            }
            assert_eq!(given[..gone], vec![says("1"); gone], "{RULES}");
            assert_eq!(given[gone..], vec![says(&text); 20], "{RULES}");
            case.passes_by(Duration::from_secs(2));
        }
    }
}

/// Checkouts whose folders are links to a share, or lie below one, go away with the share, and those beside them that lie
/// here do not. What stands at a link is no answer of the folder to which it leads.
#[test]
fn what_lies_behind_a_link_goes_by_where_it_lies() {
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    for (does, below_one) in [
        (Does::Hangs, false),
        (gives_up, false),
        (Does::Hangs, true),
        (gives_up, true),
    ] {
        let folder = if below_one { "/work/all" } else { "/work" };
        let links: Vec<String> = (0..60).map(|n| format!("{folder}/a-{n}")).collect();
        let here: Vec<String> = (0..20).map(|n| format!("/work/b-{n}")).collect();
        let all = || links.iter().chain(&here).map(String::as_str);
        let case = Case::with(all());
        if below_one {
            // The text of no checkout says it, but the disk alone.
            for n in 0..links.len() {
                let there = format!("/Volumes/Share/a-{n}");
                case.disk.files.write(&file(&there), b"1");
                let other = format!("/Volumes/Share/A-{n}");
                case.disk.files.write(&file(&other), b"1");
            }
            case.disk.leads(folder, "/Volumes/Share");
            // Somebody asked for each by another spelling first, so the place has that one.
            for link in &links {
                let other = link.replace("/a-", "/A-");
                let stands = |files: &dyn Files| files.standing(Path::new(&other));
                let _ = of(&case.picture.memory(), stands);
            }
            case.is_at_rest();
        } else {
            for (n, link) in links.iter().enumerate() {
                case.disk.leads(link, &format!("/Volumes/Share/shop-{n}"));
            }
        }
        assert_eq!(case.pass(all()), vec![says("1"); 80], "{RULES}");
        case.disk.turns("/Volumes/Share", Some(does));
        for round in 0..50_u32 {
            let text = format!("{round}");
            for folder in &here {
                case.disk.files.write(&file(folder), text.as_bytes());
            }
            let given = case.pass(all());
            assert_eq!(given[..60], vec![says("1"); 60], "{RULES}");
            assert_eq!(given[60..], vec![says(&text); 20], "{RULES}");
            let memory = case.picture.memory();
            for link in &links {
                let _ = of(&memory, |files| files.standing(Path::new(link)));
            }
            if does != Does::Hangs {
                case.is_at_rest();
            }
            assert_eq!(case.silent(), ["/Volumes/Share"], "{does:?}: {RULES}");
            case.passes_by(AGAIN);
        }
        let threads = case.threads();
        assert!(threads <= 2 * LANES + 2 * MISSES, "{threads}: {RULES}");
        case.disk.turns("/Volumes/Share", None);
    }
}

/// Checkouts that lie a few in each of many folders of a share go away as one.
#[test]
fn a_share_with_many_folders_goes_away_as_one() {
    let in_each = |of: usize| {
        let folder = move |n| format!("/Volumes/Share/{}/shop-{n}", n / of);
        (0..120).map(folder).collect::<Vec<_>>()
    };
    for of in [1, 2, MISSES, 3 * MISSES] {
        let away = in_each(of);
        let all = || away.iter().map(String::as_str).chain(["/work/till"]);
        let case = Case::with(all());
        assert_eq!(case.pass(all()), vec![says("1"); 121], "{RULES}");
        case.disk.turns("/Volumes/Share", Some(Does::Hangs));
        for round in 0..10_u32 {
            let text = format!("{round}");
            case.disk.files.write(&file("/work/till"), text.as_bytes());
            let given = case.pass(all());
            assert_eq!(given[..120], vec![says("1"); 120], "{of}: {RULES}");
            assert_eq!(given[120], says(&text), "{of}: {RULES}");
        }
        assert_eq!(case.silent(), ["/Volumes/Share"], "{of}: {RULES}");
        let threads = case.threads();
        assert!(
            threads <= 2 * LANES + 4 * MISSES,
            "{of}, {threads}: {RULES}"
        );
        case.disk.turns("/Volumes/Share", None);
    }
}

/// Once a second place gave no answer for a quiet folder, nobody waits for the next one that is asked for it.
#[test]
fn nobody_waits_for_what_is_asked_of_a_folder_that_is_away() {
    let folders: Vec<String> = (0..=MISSES + 1)
        .map(|n| format!("/work/shop-{n}"))
        .collect();
    let all = || folders.iter().map(String::as_str);
    let case = Case::with(all());
    assert_eq!(case.pass(all()), vec![says("1"); folders.len()], "{RULES}");
    // The last one is asked first for the folder, and then the one before it.
    for (n, folder) in folders.iter().enumerate() {
        let is_next = n == MISSES;
        let does = if is_next { Does::Dawdles } else { Does::Hangs };
        case.disk.turns(folder, Some(does));
    }
    for _ in 0..3 {
        let pass = case.picture.pass();
        for folder in all() {
            assert_eq!(looks(&pass, folder), says("1"), "{RULES}");
        }
        assert!(!pass.is_spent.load(Ordering::SeqCst), "it waited: {RULES}");
        assert_eq!(case.silent(), ["/work"], "{RULES}");
        case.until(|state| state.is_out(Path::new(&folders[MISSES])));
    }
    for folder in all() {
        case.disk.turns(folder, None);
    }
}

/// More folders hang, each for itself, than there are readers for. Nobody knows which of the others would answer, so
/// what was brought last of them stands, no pass waits for them, and all is read again once the folders answer.
#[test]
fn more_dead_folders_than_readers_cost_no_pass_its_time() {
    let dead: Vec<String> = (0..60).map(|n| format!("/work/a-{n}")).collect();
    let good: Vec<String> = (0..20).map(|n| format!("/work/b-{n}")).collect();
    let all = || dead.iter().chain(&good).map(String::as_str);
    let case = Case::with(all());
    assert_eq!(case.pass(all()), vec![says("1"); 80], "{RULES}");
    for folder in &dead {
        case.disk.turns(folder, Some(Does::Hangs));
    }
    for _ in 0..50 {
        assert_eq!(case.pass(all()), vec![says("1"); 80], "{RULES}");
        lock(&case.picture.of.state).is_sound();
        case.passes_by(Duration::from_secs(20));
    }
    for _ in 0..20 {
        let pass = case.picture.pass();
        for folder in all() {
            assert_eq!(looks(&pass, folder), says("1"), "{RULES}");
        }
        assert!(
            !pass.is_spent.load(Ordering::SeqCst),
            "it waited in vain: {RULES}"
        );
    }
    let threads = case.threads();
    assert!(threads <= 2 * LANES + LATE + 1, "{threads}: {RULES}");
    for folder in all() {
        case.disk.files.write(&file(folder), b"2");
    }
    for folder in &dead {
        case.disk.turns(folder, None);
    }
    let given = case.pass_once_it_is_back(all());
    assert_eq!(given, vec![says("2"); 80], "{RULES}");
}

/// Two threads that look at one place at once leave one silent place, and none once it answers.
#[test]
fn two_who_ask_one_place_wait_for_one_reading() {
    let case = Case::with(["/work/shop"]);
    case.disk.turns("/work/shop", Some(Does::Hangs));
    let shop = Path::new("/work/shop");
    std::thread::scope(|threads| {
        let look = || case.picture.look(shop, WITHIN);
        let both = [threads.spawn(look), threads.spawn(look)];
        for one in both {
            assert_eq!(one.join().expect("it ends"), Looked::Unknown, "{RULES}");
        }
    });
    assert_eq!((case.threads(), case.silent().len()), (1, 1), "{RULES}");
    case.disk.turns("/work/shop", None);
    case.is_back("/work/shop");
    assert_eq!(case.silent().len(), 0, "{RULES}");
    assert_eq!(case.picture.look(shop, WITHIN), Looked::Now, "{RULES}");
}

/// One folder under two spellings is one place, which is waited for once.
#[test]
fn a_place_has_one_key_however_it_is_spelled() {
    let case = Case::with(["/work/shop"]);
    let of = &case.picture.of;
    let mut state = lock(&of.state);
    let mut place =
        |folder: &str| of.place(&mut state, &Question::Canonical(PathBuf::from(folder)));
    let own = place("/work/shop");
    for spelling in ["/work/shop/", "/work//shop", "/work/./shop"] {
        assert_eq!(place(spelling), own, "{spelling}: {RULES}");
    }
    assert_ne!(place("/work/shop2"), own, "{RULES}");
    drop(state);
    let windows = |text: &str| {
        let folder = named(Path::new(text));
        Spelling::of(System::Windows, &folder).key().to_owned()
    };
    assert_eq!(
        windows(r"\\?\C:\work\shop"),
        windows(r"C:\work\shop"),
        "{RULES}"
    );
}

/// Which question is of which place: the files of a checkout are one, and each folder of the home is one.
#[test]
fn a_checkout_is_one_place_and_a_folder_of_the_home_is_one() {
    let case = Case::with([]);
    for (path, place) in [
        ("/work/shop/.hive/roles/reviewer.md", "/work/shop"),
        ("/work/shop/.git", "/work/shop"),
        ("/work/shop/web", "/work/shop/web"),
        ("/home/hive", "/home/hive"),
        ("/home/hive/rules.toml", "/home/hive/rules.toml"),
        ("/home/hive/roles/reviewer.md", "/home/hive/roles"),
        (
            "/home/hive/projects/shop/project.toml",
            "/home/hive/projects/shop",
        ),
        ("/home/hive/projects", "/home/hive/projects"),
    ] {
        let own = case.picture.of.place_of(Path::new(path));
        assert_eq!(own, Path::new(place), "{path}: {RULES}");
    }
}

/// A reading that panics brought nothing. Its place is asked again after a minute, and the others go on.
#[test]
fn a_question_that_panics_is_no_answer_and_ends_one_thread() {
    let both = ["/work/shop", "/work/till"];
    let case = Case::with(both);
    case.disk.turns("/work/shop", Some(Does::Panics));
    let none = Err(No::Unknown);
    for _ in 0..10 {
        assert_eq!(case.pass(both), [none.clone(), says("1")], "{RULES}");
    }
    assert_eq!(case.disk.count("/work/shop"), 1, "{RULES}");
    case.disk.turns("/work/shop", None);
    case.passes_by(AGAIN);
    assert_eq!(case.pass(both), [says("1"), says("1")], "{RULES}");
}

/// A question that never comes back is given up after an hour, and its place is asked again beside it. The threads that
/// such places hold have a bound, whatever the time.
#[test]
fn a_question_that_never_comes_back_is_given_up() {
    let case = Case::with(["/work/shop", "/work/till"]);
    let both = ["/work/shop", "/work/till"];
    assert_eq!(case.pass(both), [says("1"), says("1")], "{RULES}");
    case.disk.count("/work/shop");
    case.disk.turns("/work/shop", Some(Does::Hangs));
    assert_eq!(case.pass(both), [says("1"), says("1")], "{RULES}");
    for hours in 1..=24 {
        case.passes_by(GIVEN_UP);
        case.disk
            .files
            .write(&file("/work/till"), hours.to_string().as_bytes());
        assert_eq!(
            case.pass(both),
            [says("1"), says(&hours.to_string())],
            "{RULES}"
        );
    }
    let most = 1 + 2 * MISSES;
    assert_eq!(case.disk.count_from("/work/shop", most), most, "{RULES}");
    let threads = case.threads();
    assert!(threads <= 2 * LANES + most, "{threads}: {RULES}");
    case.disk.files.write(&file("/work/shop"), b"2");
    case.disk.turns("/work/shop", None);
    case.is_back("/work/shop");
    assert_eq!(case.pass(both), [says("2"), says("24")], "{RULES}");
}

/// Six shares that go away one after the other hold up no folder that answers. More of them take no more threads than
/// there are readers, and no pass waits for what has none. All is read again once they answer.
#[test]
fn the_readers_have_a_bound_in_all() {
    let shares: Vec<String> = (0..12).map(|n| format!("/Volumes/share-{n}")).collect();
    let on = |share: &str| {
        (0..2 * MISSES + 1)
            .map(|n| format!("{share}/shop-{n}"))
            .collect::<Vec<_>>()
    };
    let away: Vec<String> = shares.iter().flat_map(|share| on(share)).collect();
    let here = on("/Volumes/Here");
    let all = || away.iter().chain(&here).map(String::as_str);
    let case = Case::with(all());
    assert_eq!(case.pass(all()), vec![says("1"); all().count()], "{RULES}");
    for (n, share) in shares.iter().enumerate() {
        case.disk.turns(share, Some(Does::Hangs));
        let text = format!("{n}");
        for folder in &here {
            case.disk.files.write(&file(folder), text.as_bytes());
        }
        let pass = case.picture.pass();
        for folder in &away {
            assert_eq!(looks(&pass, folder), says("1"), "{RULES}");
        }
        for folder in &here {
            let given = looks(&pass, folder);
            assert!(
                n >= 6 || given == says(&text),
                "{n} are away, {given:?}: {RULES}"
            );
        }
        assert!(
            !pass.is_spent.load(Ordering::SeqCst),
            "{n} are away, and it waited: {RULES}"
        );
        lock(&case.picture.of.state).is_sound();
        case.passes_by(AGAIN);
    }
    let threads = case.threads();
    assert!(threads <= 2 * LANES + LATE + 1, "{threads}: {RULES}");
    for folder in all() {
        case.disk.files.write(&file(folder), b"2");
    }
    for share in &shares {
        case.disk.turns(share, None);
    }
    let given = case.pass_once_it_is_back(all());
    assert_eq!(given, vec![says("2"); all().count()], "{RULES}");
}

/// A folder below which nothing answers is away. One that somebody makes in it is waited for all the same.
#[test]
fn a_new_folder_beside_dead_ones_is_waited_for() {
    let folders: Vec<String> = (0..=MISSES).map(|n| format!("/work/shop-{n}")).collect();
    let all = || folders.iter().map(String::as_str);
    for does in [Does::GivesUp(io::ErrorKind::TimedOut), Does::Hangs] {
        let case = Case::with(all().chain(["/work/new"]));
        assert_eq!(case.pass(all()), vec![says("1"); folders.len()], "{RULES}");
        for folder in &folders {
            case.disk.turns(folder, Some(does));
        }
        for _ in 0..3 {
            case.pass(all());
        }
        assert_eq!(case.silent(), ["/work"], "{does:?}: {RULES}");
        let looked = case.picture.look(Path::new("/work/new"), WITHIN);
        assert_eq!(looked, Looked::Now, "{does:?}: {RULES}");
        for folder in &folders {
            case.disk.turns(folder, None);
        }
    }
}

/// More places lie below a folder that went away than there are readers for them. Those that nobody asked since are as
/// silent as the others.
#[test]
fn what_is_known_below_a_quiet_folder_is_silent() {
    let folders: Vec<String> = (0..4 * MISSES).map(|n| format!("/work/shop-{n}")).collect();
    let case = Case::with(folders.iter().map(String::as_str));
    for folder in &folders {
        case.placed(folder);
        case.is_at_rest();
    }
    let are_silent = || {
        let known = |folder: &String| case.picture.placed(&named(Path::new(folder)));
        let known = folders.iter().map(known);
        known
            .filter(|known| known.as_ref().expect("it was read").is_silent)
            .count()
    };
    assert_eq!(are_silent(), 0, "{RULES}");
    case.is_at_rest();
    case.disk.turns("/work", Some(Does::Hangs));
    case.pass(folders[..MISSES].iter().map(String::as_str));
    assert_eq!(case.silent(), ["/work"], "{RULES}");
    assert_eq!(are_silent(), folders.len(), "{RULES}");
}

/// Somebody kept what he made while a folder was silent. That does not last where the folder answered since he began, also before he
/// asked for it, nor where only the one above it is quiet and another place there gives an answer.
#[test]
fn a_silence_ends_with_the_first_answer() {
    let folders: Vec<String> = (0..4 * MISSES).map(|n| format!("/work/shop-{n}")).collect();
    let case = Case::with(folders.iter().map(String::as_str));
    let without_one = |folder: &String, mut silence: Silence| {
        let of = Search::lies(named(Path::new(folder)), None);
        case.picture.is_without(&mut silence, &of);
        silence
    };
    // By the one that answered last the disk is asked whether the quiet one is back. Nobody asks for the other one.
    let (last, other) = (&folders[4 * MISSES - 1], &folders[2 * MISSES]);
    let without = |silence: Silence| without_one(last, silence);
    let before = case.picture.silence();
    for folder in &folders {
        case.placed(folder);
        case.is_at_rest();
    }
    assert!(!case.picture.is_still(&without(before)), "{RULES}");
    case.disk.turns("/work", Some(Does::Hangs));
    case.pass(folders[..MISSES].iter().map(String::as_str));
    assert_eq!(case.silent(), ["/work"], "{RULES}");
    let silences = [last, other].map(|folder| without_one(folder, case.picture.silence()));
    for silence in &silences {
        assert!(case.picture.is_still(silence), "{RULES}");
    }
    case.disk.turns("/work", None);
    case.is_at_rest();
    assert_eq!(case.silent(), [""; 0], "{RULES}");
    for silence in &silences {
        assert!(!case.picture.is_still(silence), "{RULES}");
    }
}

/// Every reader that may stay with a late place has one when somebody asks for a new folder below a quiet one. The quiet
/// one answers before the turn of the new one comes, and then the new one is read once, as any other.
#[test]
fn a_new_folder_that_waited_for_a_reader_is_read_once() {
    let on = |share: usize| (0..MISSES).map(move |n| format!("/Volumes/share-{share}/shop-{n}"));
    let away = LATE / MISSES;
    let folders: Vec<String> = (0..=away).flat_map(on).collect();
    let all = || {
        folders
            .iter()
            .map(String::as_str)
            .chain(["/Volumes/Here/shop"])
    };
    let case = Case::with(all());
    case.pass(all());
    for share in 0..away {
        for folder in on(share) {
            case.disk.turns(&folder, Some(Does::Hangs));
        }
        case.pass(all());
    }
    assert_eq!(lock(&case.picture.of.state).out(), LATE, "{RULES}");
    let quiet = format!("/Volumes/share-{away}");
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    case.disk.turns(&quiet, Some(gives_up));
    case.pass(all());
    case.until(|state| state.out() == LATE);
    let new = format!("{quiet}/new");
    let asked = Question::Standing(PathBuf::from(&new));
    let told = of(&case.picture.memory(), |files| {
        files.standing(Path::new(&new))
    });
    assert_eq!(told, Err(No::Unknown), "{RULES}");
    case.disk.turns(&quiet, None);
    case.disk.turns(&folders[0], None);
    case.until(|state| state.says(&asked).is_ok());
    case.until(|state| state.out() == LATE - 1);
    lock(&case.picture.of.state).is_sound();
    for folder in &folders {
        case.disk.turns(folder, None);
    }
}

/// Folders that were never read lie beside some that give no answer, and are asked after them. They are read at once all
/// the same, not after minutes.
#[test]
fn new_folders_beside_dead_ones_are_found_at_once() {
    let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
    for does in [gives_up, Does::Hangs] {
        let named = |name: &str, many: usize| {
            (0..many)
                .map(|n| format!("/work/{name}-{n}"))
                .collect::<Vec<_>>()
        };
        let (first, good, last) = (named("a", MISSES), named("b", 3), named("c", 3));
        let all = || first.iter().chain(&good).chain(&last).map(String::as_str);
        let case = Case::with(all());
        for folder in first.iter().chain(&last) {
            case.disk.turns(folder, Some(does));
        }
        let asks = |folder: &str| {
            let memory = case.picture.memory();
            of(&memory, |files| {
                files.items(&Path::new(folder).join(".hive"))
            })
            .is_ok()
        };
        for folder in all() {
            assert!(
                !asks(folder) || good.iter().any(|one| one == folder),
                "{RULES}"
            );
        }
        case.until(|state| {
            good.iter().all(|folder| {
                let items = Question::Items(Path::new(folder).join(".hive"));
                state.says(&items).is_ok()
            })
        });
        for folder in all() {
            case.disk.turns(folder, None);
        }
    }
}

/// The system gives up a share, and later one of the checkouts on it lies elsewhere, whichever it is: it is found, as
/// each is asked in its turn.
#[test]
fn each_place_of_a_quiet_folder_has_its_turn() {
    let folders: Vec<String> = (0..2 * MISSES).map(|n| format!("/work/shop-{n}")).collect();
    let all = || folders.iter().map(String::as_str);
    for found in &folders {
        let case = Case::with(all());
        assert_eq!(case.pass(all()), vec![says("1"); folders.len()], "{RULES}");
        let gives_up = Does::GivesUp(io::ErrorKind::TimedOut);
        for folder in &folders {
            case.disk.turns(folder, Some(gives_up));
        }
        case.pass(all());
        case.is_at_rest();
        assert_eq!(case.silent(), ["/work"], "{RULES}");
        case.disk.turns(found, None);
        case.disk.files.write(&file(found), b"2");
        for _ in 0..folders.len() {
            case.passes_by(AGAIN);
            case.pass(all());
            case.is_at_rest();
        }
        let given = case.pass([found.as_str()]);
        assert_eq!(given, [says("2")], "{found}: {RULES}");
    }
}

/// What nobody asks for any more is forgotten, but not of a place that gives no answer.
#[test]
fn an_answer_that_nobody_asks_for_is_forgotten() {
    let case = Case::with(["/work/shop", "/work/till", "/work/away"]);
    assert_eq!(
        case.pass(["/work/till", "/work/away"]),
        [says("1"), says("1")],
        "{RULES}"
    );
    case.disk.turns("/work/away", Some(Does::Hangs));
    let shop = || case.pass(["/work/shop"]);
    for _ in 0..4 * FORGOTTEN_AFTER {
        assert_eq!(shop(), [says("1")], "{RULES}");
    }
    let kept = lock(&case.picture.of.state).kept();
    assert_eq!(kept, (6, 2), "the shop and what is away: {RULES}");
    // Nor is what never gave an answer kept, though its folder gives none now.
    let shares: Vec<String> = (0..100)
        .map(|n| format!("/Volumes/share-{n}/shop"))
        .collect();
    let asks = |does| {
        case.disk.turns("/Volumes", Some(does));
        let memory = case.picture.memory();
        for folder in &shares {
            let items = of(&memory, |files| files.items(Path::new(folder)));
            assert_eq!(items, Err(No::Unknown), "{RULES}");
            assert_eq!(case.placed(folder), None, "{RULES}");
        }
    };
    asks(Does::GivesUp(io::ErrorKind::TimedOut));
    for _ in 0..2 {
        for _ in 0..2 * FORGOTTEN_AFTER {
            assert_eq!(shop(), [says("1")], "{RULES}");
        }
        // One that is still in line is kept.
        case.until(|state| state.in_time() == 0);
    }
    let kept = lock(&case.picture.of.state).kept();
    assert_eq!(kept, (6, 2), "{RULES}");
    assert_eq!(case.silent(), ["/work/away"], "{RULES}");
    asks(Does::Hangs);
    case.passes_by(GIVEN_UP);
    for _ in 0..4 * FORGOTTEN_AFTER {
        assert_eq!(shop(), [says("1")], "{RULES}");
    }
    let most = 2 + 2 * LANES + LATE + 1;
    let (_, places) = lock(&case.picture.of.state).kept();
    assert!(places <= most, "{places} are kept: {RULES}");
    lock(&case.picture.of.state).is_sound();
    case.disk.turns("/Volumes", None);
    // That of what is away is out still.
    case.until(|state| state.given_up() == 1);
    lock(&case.picture.of.state).is_sound();
    assert_eq!(case.pass(["/work/away"]), [says("1")], "{RULES}");
    case.disk.turns("/work/away", None);
}

/// With the picture its threads end.
#[test]
fn the_threads_end_with_the_picture() {
    let case = Case::with(["/work/shop"]);
    assert_eq!(case.pass(["/work/shop"]), [says("1")], "{RULES}");
    let threads = Arc::downgrade(&lock(&case.picture.of.state).idle.threads);
    drop(case);
    let (_never, waits) = std::sync::mpsc::channel::<()>();
    for _ in 0..SOON.as_millis() {
        if threads.strong_count() == 0 {
            return;
        }
        let _ = waits.recv_timeout(Duration::from_millis(1));
    }
    panic!("{} threads are left: {RULES}", threads.strong_count());
}

/// A registry that scans the disk through a picture finds at each scan what it finds on the disk itself, whatever is
/// written, renamed and removed meanwhile.
#[test]
fn a_registry_reads_through_a_picture_what_the_disk_says() {
    let home = Home::new("picture").expect("a folder of the test");
    let home = std::fs::canonicalize(home.folder()).expect("it is there");
    let checkouts: Vec<PathBuf> = (0..6).map(|n| home.join(format!("shop-{n}"))).collect();
    let writes = |n: usize, name: &str| {
        let folder = checkouts[n].join(".hive");
        std::fs::create_dir_all(folder.join("roles")).expect("a folder of the test");
        let id = format!("01980000-0000-7000-8000-00000000000{n}");
        let text = format!("id = \"{id}\"\nname = \"{name}\"\n");
        std::fs::write(folder.join("project.toml"), text).expect("a file of the test");
    };
    for n in 0..5 {
        writes(n, "shop");
    }
    let clock = SimulatedClock::new("2026-03-01T09:00:00.000Z".parse().expect("a time"));
    let picture = Picture::within(
        (Arc::new(Disk), Arc::new(Folders)),
        Arc::new(|_, _, _| {}),
        Person {
            homes: vec![home.join("home")],
            ..Person::default()
        },
        Arc::new(clock.clone()),
        Bounds {
            within: SOON,
            ..Bounds::default()
        },
    );
    let registry = |files: &dyn Files| {
        let mut registry = Registry::new(every(), &home.join("home"));
        registry.load(files, clock.now());
        for checkout in &checkouts {
            registry.add_repository(checkout, files);
        }
        registry
    };
    let mut plain = registry(&Disk);
    let pictured = picture.pass().made(|files, _| registry(files));
    let mut pictured = pictured.expect("all of it is read");
    let steps: [&dyn Fn(); 6] = [
        &|| {},
        &|| writes(0, "till"),
        &|| std::fs::remove_file(checkouts[1].join(".hive").join("project.toml")).expect("it goes"),
        &|| writes(5, "new"),
        &|| std::fs::rename(&checkouts[2], home.join("moved")).expect("it moves"),
        &|| {
            std::fs::write(checkouts[3].join(".hive").join("project.toml"), "no toml =")
                .expect("it is written")
        },
    ];
    for (n, step) in steps.iter().enumerate() {
        step();
        for _ in 0..=VERIFY_EVERY {
            plain.scan(&Disk, clock.now());
            let pass = picture.pass();
            let scanned = pass.made(|files, _| pictured.scan(files, clock.now()));
            assert!(scanned.is_ok(), "{RULES}");
        }
        let said = |registry: &Registry| {
            let snapshot = registry.current();
            let problems: Vec<String> = snapshot
                .problems()
                .iter()
                .map(|one| format!("{one:?}"))
                .collect();
            (snapshot.files(), problems)
        };
        assert_eq!(said(&pictured), said(&plain), "step {n}: {RULES}");
        assert!(said(&plain).0 > 0, "the premise: files are read");
    }
}
