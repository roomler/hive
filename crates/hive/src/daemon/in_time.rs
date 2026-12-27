//! Questions to the file system that end in time ([`InTime`]): a folder on a drive that hangs, or on a share that is
//! away, may never answer, and whoever asks for many folders in turn waits for the others with it.
//!
//! - **A question is asked on a thread beside the one that waits**, which goes on after [`WITHIN`]. The system stops no
//!   question, so one without an answer keeps its thread until it comes back.
//! - **A place that gave no answer is silent**, with all that lies below it: the next question there gets none at
//!   once, and no thread more. So each silent place is waited for once, and holds one thread.
//! - **When it answers** it is asked again as any other. An answer that says that nobody knows, as the error by which
//!   a system gives up a share after half a minute, is none: the next question is then asked beside whoever asks, who
//!   waits for nothing, until one is answered.
//! - **What no answer means** is an error of the kind `TimedOut` for a file or a folder, which the registry takes as it
//!   takes a drive that is away: what it read there stands. A folder of a project or of a profile does not resolve.
//!   What is asked of one checkout is one place, and in the home each path is one.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;

use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_registry::file::{Files, Item, Stamp, Standing};
use hive_store::ingest::places::{Resolution, Resolve};

/// How long a question is waited for. A test that asks a file system which answers waits longer, however busy the
/// machine is.
const WITHIN: Duration = Duration::from_secs(if cfg!(test) { 60 } else { 2 });

/// The folder in which a checkout keeps its definition files, and what says of which repository it is.
const IN_A_CHECKOUT: [&str; 2] = [".hive", ".git"];

/// A question with what becomes of its answer, and how its thread is handed the next one. The thread keeps no way
/// to itself, so it ends with whoever asks.
struct Job {
    does: Box<dyn FnOnce() + Send>,
    next: mpsc::Sender<Job>,
}

/// How long a question about a path is waited for.
type Within = Arc<dyn Fn(&Path) -> Duration + Send + Sync>;

/// Asks questions that end in time (the module doc). A clone asks with the same threads, and knows the same places.
#[derive(Clone)]
pub struct InTime {
    within: Within,
    silent: Arc<Mutex<Vec<Silent>>>,
    /// The threads that wait for a question.
    idle: Arc<Mutex<Vec<mpsc::Sender<Job>>>>,
    /// How often a silent place answered.
    back: Arc<AtomicU64>,
}

/// A place that gave no answer.
struct Silent {
    at: PathBuf,
    /// Whether a question to it is under way.
    is_asked: bool,
}

impl Default for InTime {
    fn default() -> Self {
        Self::within(|_| WITHIN)
    }
}

impl std::fmt::Debug for InTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let silent = lock(&self.silent).len();
        f.debug_struct("InTime").field("silent", &silent).finish()
    }
}

/// Says at its end that no question to a silent place is under way any more, also where the question panicked or no
/// thread took it.
struct Ends {
    of: InTime,
    at: PathBuf,
    answered: bool,
}

impl Drop for Ends {
    fn drop(&mut self) {
        let mut silent = lock(&self.of.silent);
        let Some(own) = silent.iter().position(|one| one.at == self.at) else {
            return;
        };
        if self.answered {
            silent.remove(own);
            self.of.back.fetch_add(1, Ordering::SeqCst);
        } else {
            silent[own].is_asked = false;
        }
    }
}

impl InTime {
    /// Asks each question for as long as `within` says of its path.
    pub fn within(within: impl Fn(&Path) -> Duration + Send + Sync + 'static) -> Self {
        Self {
            within: Arc::new(within),
            silent: Arc::default(),
            idle: Arc::default(),
            back: Arc::default(),
        }
    }

    /// How often a silent place answered until now.
    pub fn back(&self) -> u64 {
        self.back.load(Ordering::SeqCst)
    }

    /// Whether `path` lies at or below a silent place to which a question is under way.
    pub fn is_silent(&self, path: &Path) -> bool {
        let silent = lock(&self.silent);
        let mut silent = silent.iter();
        silent.any(|one| one.is_asked && path.starts_with(&one.at))
    }

    /// What `asks` gives of `path`, which lies in the place `at`, or `None` where no answer came in time. `knows` says
    /// whether an answer is one.
    pub fn ask<T: Send + 'static>(
        &self,
        (path, at): (&Path, &Path),
        knows: fn(&T) -> bool,
        asks: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let known = {
            let mut silent = lock(&self.silent);
            let known = silent.iter_mut().find(|one| path.starts_with(&one.at));
            match known {
                Some(one) if one.is_asked => return None,
                Some(one) => {
                    one.is_asked = true;
                    Some(one.at.clone())
                }
                None => None,
            }
        };
        let waits = known.is_none();
        let at = known.unwrap_or_else(|| at.to_owned());
        let (gives, given) = mpsc::channel();
        let mut ends = Ends {
            of: self.clone(),
            at: at.clone(),
            answered: false,
        };
        self.hand(Box::new(move || {
            let answer = asks();
            ends.answered = knows(&answer);
            // Before the end is said: whoever finds no answer under the lock of the places has none yet.
            let _ = gives.send(answer);
            drop(ends);
        }));
        if !waits {
            return None;
        }
        match given.recv_timeout((self.within)(path)) {
            Ok(answer) => Some(answer),
            // The question panicked, or no thread took it.
            Err(mpsc::RecvTimeoutError::Disconnected) => None,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let mut silent = lock(&self.silent);
                match given.try_recv() {
                    Ok(answer) => Some(answer),
                    Err(mpsc::TryRecvError::Disconnected) => None,
                    Err(mpsc::TryRecvError::Empty) => {
                        silent.push(Silent { at, is_asked: true });
                        None
                    }
                }
            }
        }
    }

    /// Gives `job` to a thread that waits for one, or to a new one. Where none starts nobody answers.
    fn hand(&self, does: Box<dyn FnOnce() + Send>) {
        let idle = lock(&self.idle).pop();
        let next = idle.unwrap_or_else(|| self.starts());
        let given = next.clone();
        let _ = given.send(Job { does, next });
    }

    /// A new thread that takes questions.
    fn starts(&self) -> mpsc::Sender<Job> {
        let (gives, jobs) = mpsc::channel::<Job>();
        let idle = Arc::downgrade(&self.idle);
        let thread = std::thread::Builder::new().name("hive-asks".to_owned());
        let _ = thread.spawn(move || {
            while let Ok(Job { does, next }) = jobs.recv() {
                does();
                let Some(idle) = idle.upgrade() else {
                    return;
                };
                lock(&idle).push(next);
            }
        });
        gives
    }
}

/// Files or folders whose questions end in time.
pub struct Asked<T: ?Sized> {
    of: Arc<T>,
    asks: InTime,
    /// The home by each of its paths, whose own name may be the one of the folder in a checkout.
    homes: Vec<PathBuf>,
}

impl<T: ?Sized> Asked<T> {
    /// What `of` says, asked by `asks` in the daemon of the home at `homes`.
    pub fn new(of: Arc<T>, asks: InTime, homes: Vec<PathBuf>) -> Self {
        Self { of, asks, homes }
    }
}

impl Asked<dyn Files> {
    fn ask<T: Send + 'static>(
        &self,
        path: &Path,
        asks: impl FnOnce(&dyn Files, &Path) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let (of, own) = (Arc::clone(&self.of), path.to_owned());
        let knows = |answer: &io::Result<T>| {
            let error = answer.as_ref().err().map(io::Error::kind);
            error.is_none_or(|kind| kind == io::ErrorKind::NotFound)
        };
        let at = self.place_of(path);
        let answer = (self.asks).ask((path, at), knows, move || asks(of.as_ref(), &own));
        answer.unwrap_or_else(|| Err(io::Error::from(io::ErrorKind::TimedOut)))
    }

    /// The checkout of a definition file or of a folder of them, and any other path itself.
    fn place_of<'a>(&self, path: &'a Path) -> &'a Path {
        if self.homes.iter().any(|home| path.starts_with(home)) {
            return path;
        }
        let is_in_one = |name: &std::ffi::OsStr| IN_A_CHECKOUT.iter().any(|own| name == *own);
        let mut above = path.ancestors();
        let own = above.find(|one| one.file_name().is_some_and(is_in_one));
        own.and_then(Path::parent).unwrap_or(path)
    }
}

impl Files for Asked<dyn Files> {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.ask(folder, |of, folder| of.items(folder))
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.ask(file, |of, file| of.stamp(file))
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.ask(file, |of, file| of.read(file))
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.ask(path, |of, path| of.canonical(path))
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        self.ask(folder, |of, folder| of.entries(folder))
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        self.ask(path, |of, path| of.standing(path))
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.ask(file, |of, file| of.read_here(file))
    }
}

impl Asked<dyn Resolve> {
    fn ask<T: Send + 'static>(
        &self,
        path: &str,
        asks: impl FnOnce(&dyn Resolve) -> T + Send + 'static,
    ) -> Option<T> {
        let (of, path) = (Arc::clone(&self.of), Path::new(path));
        (self.asks).ask((path, path), |_| true, move || asks(of.as_ref()))
    }
}

impl Resolve for Asked<dyn Resolve> {
    fn system(&self) -> System {
        self.of.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        let own = folder.clone();
        let said = self.ask(folder.as_str(), move |of| of.resolve(&own));
        said.unwrap_or_default()
    }

    /// The one question that is not bounded, since `may` ends with whoever asks: [`Resolve::resolve_named`], which
    /// asks it, is asked as a whole.
    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        self.of.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> Stands {
        let own = path.to_owned();
        let said = self.ask(path, move |of| of.stands(&own));
        said.unwrap_or(Stands::Other)
    }

    fn resolve_named(&self, folder: &Folder, beside: &Folder) -> Resolution {
        let own = (folder.clone(), beside.clone());
        let said = self.ask(folder.as_str(), move |of| of.resolve_named(&own.0, &own.1));
        said.unwrap_or_default()
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/in_time.rs";

    /// How long the test waits for what another thread does.
    const SOON: Duration = Duration::from_secs(30);

    /// Files of which each question waits while the test holds `gate`, counted, and gives the `error` or nothing.
    #[derive(Default)]
    struct Gate {
        gate: Mutex<()>,
        hangs: AtomicBool,
        asked: AtomicUsize,
        error: Mutex<Option<io::ErrorKind>>,
    }

    impl Files for Gate {
        fn items(&self, _: &Path) -> io::Result<Vec<Item>> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            drop(lock(&self.gate));
            let error = *lock(&self.error);
            error.map_or(Ok(Vec::new()), |kind| Err(io::Error::from(kind)))
        }

        fn stamp(&self, _: &Path) -> io::Result<Option<Stamp>> {
            panic!("a question of the test panics")
        }

        fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
            Ok(Vec::new())
        }

        fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
            Ok(path.to_owned())
        }
    }

    /// The files of `gate` in the home `/work/.hive`, asked in no time where they hang.
    fn asked(gate: &Arc<Gate>) -> (Asked<dyn Files>, InTime) {
        let hangs = Arc::clone(gate);
        let asks = InTime::within(move |_| {
            let hangs = hangs.hangs.load(Ordering::SeqCst);
            if hangs { Duration::ZERO } else { SOON }
        });
        let of = Arc::clone(gate) as Arc<dyn Files>;
        let homes = vec![PathBuf::from("/work/.hive")];
        (Asked::new(of, asks.clone(), homes), asks)
    }

    /// Waits until `is` says so.
    fn until(is: impl Fn() -> bool) {
        let (_never, waits) = mpsc::channel::<()>();
        for _ in 0..3_000 {
            if is() {
                return;
            }
            let _ = waits.recv_timeout(Duration::from_millis(10));
        }
        panic!("it never came: {RULES}");
    }

    /// The kind of the error that the files give for the folder `at`, or `None` where they answer.
    fn error(files: &Asked<dyn Files>, at: &str) -> Option<io::ErrorKind> {
        files.items(Path::new(at)).err().map(|error| error.kind())
    }

    /// A place without an answer is asked once, whatever is asked of it, and the others answer meanwhile. An error by
    /// which the system gives it up is no answer, and nobody waits for the next one. Once it answers it is asked as
    /// any other.
    #[test]
    fn a_silent_place_is_waited_for_once_and_holds_up_no_other() {
        let gate = Arc::new(Gate::default());
        let (files, asks) = asked(&gate);
        let silent = Some(io::ErrorKind::TimedOut);
        let count = || gate.asked.load(Ordering::SeqCst);

        let held = lock(&gate.gate);
        gate.hangs.store(true, Ordering::SeqCst);
        for at in [
            "/work/shop/.hive/roles",
            "/work/shop/.hive",
            "/work/shop/.git",
            "/work/shop",
        ] {
            assert_eq!(error(&files, at), silent, "{at}: {RULES}");
        }
        assert!(
            files
                .read(Path::new("/work/shop/.hive/project.toml"))
                .is_err(),
            "{RULES}"
        );
        assert!(asks.is_silent(Path::new("/work/shop/web")), "{RULES}");
        gate.hangs.store(false, Ordering::SeqCst);
        assert!(files.read(Path::new("/work/shop2")).is_ok(), "{RULES}");
        until(|| count() == 1);

        // The system gives the share up.
        *lock(&gate.error) = Some(io::ErrorKind::HostUnreachable);
        drop(held);
        until(|| !asks.is_silent(Path::new("/work/shop")));
        assert_eq!(
            (asks.back(), error(&files, "/work/shop")),
            (0, silent),
            "{RULES}"
        );
        until(|| count() == 2 && !asks.is_silent(Path::new("/work/shop")));

        *lock(&gate.error) = Some(io::ErrorKind::NotFound);
        assert_eq!(error(&files, "/work/shop"), silent, "{RULES}");
        until(|| asks.back() == 1);
        assert_eq!(
            error(&files, "/work/shop"),
            Some(io::ErrorKind::NotFound),
            "{RULES}"
        );
    }

    /// The home may have the name of the folder in a checkout, and the folder above it is no checkout then.
    #[test]
    fn a_folder_of_the_home_without_an_answer_silences_no_folder_beside_the_home() {
        let gate = Arc::new(Gate::default());
        let (files, asks) = asked(&gate);
        let held = lock(&gate.gate);
        gate.hangs.store(true, Ordering::SeqCst);
        let silent = Some(io::ErrorKind::TimedOut);
        assert_eq!(
            error(&files, "/work/.hive/projects/shop"),
            silent,
            "{RULES}"
        );
        for at in ["/work/shop", "/work/.hive/projects/till", "/work/.hive"] {
            assert!(!asks.is_silent(Path::new(at)), "{at}: {RULES}");
        }
        drop(held);
    }

    /// A question that panics gives no answer, and silences nothing.
    #[test]
    fn a_question_that_panics_silences_nothing() {
        let (files, asks) = asked(&Arc::default());
        let shop = Path::new("/work/shop");
        assert!(files.stamp(shop).is_err(), "{RULES}");
        assert!(!asks.is_silent(shop), "{RULES}");
        assert!(files.items(shop).is_ok(), "{RULES}");
    }
}
