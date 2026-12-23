//! The lock of a home: one daemon for each home.
//!
//! A daemon holds the lock of the file [`LOCK_FILE`] in its home from the first act of its start to
//! the last act of its stop. A second daemon of the same home finds the lock held and ends at once,
//! before it opens the store or binds a port ([`HomeLock::take`]), with an error that names the
//! home. The lock is the system's own lock of a file, which the standard library takes with
//! `File::try_lock`: `flock` on macOS and Linux, `LockFileEx` on Windows. The system lets go of it
//! when the process ends, however it ends, so a crash, `kill -9` or a loss of power leaves no lock
//! behind, and the next start takes it.
//!
//! # A lock that is held and no daemon's
//!
//! The lock is of the open file, and a process that is being started has a copy of each open file of
//! the one that starts it, on macOS and Linux, until it runs its own program. So a lock whose file was
//! only closed stays held for as long as such a copy is there: for milliseconds, or for as long as a
//! program hangs that does not begin, as one on a network folder that does not answer. Hence
//! [`HomeLock`] unlocks as it goes, which lets go for every copy. A daemon that was killed unlocks
//! nothing. A look at the lock ([`HomeLock::probe`]) holds it for an instant as well, on every system,
//! and not only a command looks: so does each client whose connection the port of a daemon refuses.
//! So a start that finds the lock held looks again for a while before it says that the home is held
//! (the module doc of `listen.rs`, The start).
//!
//! The file holds nothing. Windows lets no other process read a range of a file that is locked, so
//! what a command line reads of a running daemon is in `daemon.json` ([`super::kept`]), never here.
//! The file stays in the home after the stop.
//!
//! The lock comes before the store, so the refusal of a second writer of the database
//! (`OpenError::Busy` of the store on SQLite) is a second line that a daemon of this build never
//! reaches. A home on a share of a network, where the lock of a file may not hold, is refused by
//! the store when it opens.

use core::fmt;
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use super::spool::is_named;

/// The name of the file in the home whose lock the daemon of the home holds.
pub const LOCK_FILE: &str = "daemon.lock";

/// The lock of a home, held while it lives. It unlocks at its drop, for every copy of its open file
/// too, and the system lets go of it when the process ends (the module doc, A lock that is held and
/// no daemon's).
#[derive(Debug)]
pub struct HomeLock {
    /// The open file whose lock is held.
    file: File,
    /// Its path, for what the daemon says.
    path: PathBuf,
}

/// Why the lock of a home was not taken.
#[derive(Debug)]
pub enum NotTaken {
    /// Another process holds it: a daemon of this home runs.
    Held(PathBuf),
    /// The file could not be made or locked.
    Io(io::Error),
}

impl fmt::Display for NotTaken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Held(path) => write!(
                f,
                "a daemon of this home runs already: another process holds the lock of {}",
                path.display()
            ),
            Self::Io(error) => write!(f, "the lock of the home was not taken: {error}"),
        }
    }
}

impl std::error::Error for NotTaken {}

impl From<NotTaken> for io::Error {
    fn from(not_taken: NotTaken) -> Self {
        match not_taken {
            NotTaken::Held(_) => Self::new(io::ErrorKind::AddrInUse, not_taken),
            NotTaken::Io(error) => error,
        }
    }
}

impl HomeLock {
    /// Takes the lock of the home, which exists already, and makes its file where it is missing. It
    /// never waits: a lock that another process holds is [`NotTaken::Held`] at once.
    pub fn take(home: &Path) -> Result<Self, NotTaken> {
        let path = home.join(LOCK_FILE);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(NotTaken::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self { file, path }),
            Err(TryLockError::WouldBlock) => Err(NotTaken::Held(path)),
            Err(TryLockError::Error(error)) => Err(NotTaken::Io(error)),
        }
    }

    /// Whether a process holds the lock of the home now. It takes the lock and lets go of it at
    /// once, so a daemon that starts in that instant finds it held, and looks again (the module doc,
    /// A lock that is held and no daemon's).
    pub fn probe(home: &Path) -> io::Result<bool> {
        match Self::take(home) {
            Ok(_taken) => Ok(false),
            Err(NotTaken::Held(_)) => Ok(true),
            Err(NotTaken::Io(error)) => Err(error),
        }
    }

    /// The path of the file whose lock is held.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the lock file at the path of the home is still the one whose lock this is: it is not
    /// where the folder of the home, or the file alone, was removed or replaced since. A system that
    /// does not say is no sign of that.
    pub fn stands(&self) -> bool {
        is_named(&self.file, &self.path).unwrap_or(true)
    }

    /// Lets go of the lock: the last act of a stop.
    pub fn release(&self) -> io::Result<()> {
        self.file.unlock()
    }
}

impl Drop for HomeLock {
    /// Unlocks, where the close of the file alone would leave the lock to a copy of it. After
    /// [`HomeLock::release`] nothing is locked any more, and what the system says is no matter.
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::process::{Child, ChildStdout, Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    use hive_testkit::runner::home::Home;

    use super::*;

    /// The variable that names the home whose lock [`holder`] takes.
    const HOLDS: &str = "HIVE_LOCK_HOLDER_HOME";

    /// The name of [`holder`] among the tests of the executable.
    const HOLDER: &str = "daemon::lock::tests::holder";

    /// How long a test waits for its holder to say that it took the lock, a channel timeout: far
    /// past what a system takes to start a program.
    const WAIT: Duration = Duration::from_secs(60);

    /// A program that holds the lock of a home: this test executable, which runs [`holder`] alone.
    /// It says `taken` once it holds the lock, and holds it until its input ends.
    fn holding(home: &Path) -> (Child, BufReader<ChildStdout>) {
        let mut child = Command::new(std::env::current_exe().expect("the test knows its program"))
            .args([HOLDER, "--exact", "--ignored", "--nocapture", "--quiet"])
            .env(HOLDS, home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|why| panic!("the holder does not start: {why}"));
        let out = BufReader::new(child.stdout.take().expect("the holder's output"));
        (child, out)
    }

    /// Waits within [`WAIT`] until the holder says that it holds the lock.
    fn held_by(child: &mut Child, out: BufReader<ChildStdout>) {
        let (said, says) = mpsc::channel();
        std::thread::spawn(move || {
            let taken = out
                .lines()
                .map_while(Result::ok)
                .any(|line| line.trim() == "taken");
            let _ = said.send(taken);
        });
        if says.recv_timeout(WAIT) != Ok(true) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the holder did not say within {WAIT:?} that it took the lock");
        }
    }

    /// The program of the tests of this module that holds a lock in a process of its own: it does
    /// nothing without its variable.
    #[test]
    #[ignore = "a helper program of block B14 that the tests of this module start; it does nothing without its variable"]
    fn holder() {
        let Some(home) = std::env::var_os(HOLDS) else {
            return;
        };
        let lock = HomeLock::take(Path::new(&home))
            .unwrap_or_else(|why| panic!("the holder does not take the lock: {why}"));
        println!("taken");
        let _ = io::Write::flush(&mut io::stdout());
        let mut rest = Vec::new();
        let _ = io::Read::read_to_end(&mut io::stdin(), &mut rest);
        drop(lock);
    }

    #[test]
    fn a_second_lock_of_one_home_is_refused_at_once() {
        let home = Home::new("lock-second").expect("a home of the test");
        let first = HomeLock::take(home.folder()).expect("the first take");
        match HomeLock::take(home.folder()) {
            Err(NotTaken::Held(path)) => assert_eq!(path, home.folder().join(LOCK_FILE)),
            other => panic!("a second take in one process is refused as held: {other:?}"),
        }
        assert!(
            HomeLock::probe(home.folder()).expect("the probe reads the lock"),
            "the probe finds the lock held"
        );
        drop(first);
        let (mut child, out) = holding(home.folder());
        held_by(&mut child, out);
        let second = HomeLock::take(home.folder());
        drop(child.stdin.take());
        let _ = child.wait();
        match second {
            Err(held @ NotTaken::Held(_)) => {
                let error = io::Error::from(held);
                assert_eq!(error.kind(), io::ErrorKind::AddrInUse);
                assert!(
                    error.to_string().contains(LOCK_FILE),
                    "the refusal names the file of the lock: {error}"
                );
            }
            other => panic!("a take beside another process's lock is refused as held: {other:?}"),
        }
    }

    #[test]
    fn a_lock_whose_process_was_killed_is_taken_again() {
        let home = Home::new("lock-killed").expect("a home of the test");
        let (mut child, out) = holding(home.folder());
        held_by(&mut child, out);
        assert!(
            matches!(HomeLock::take(home.folder()), Err(NotTaken::Held(_))),
            "the lock of the living holder is held"
        );
        child.kill().expect("the holder is killed");
        child.wait().expect("the killed holder ends");
        let taken = HomeLock::take(home.folder())
            .unwrap_or_else(|why| panic!("the lock of a killed process is taken again: {why}"));
        taken.release().expect("the lock is let go");
    }

    /// A process that is being started has a copy of the open file, as the clone here is one: the lock
    /// is free all the same, once it was dropped as once it was released.
    #[test]
    fn a_lock_that_goes_is_free_though_a_copy_of_its_file_is_open() {
        let home = Home::new("lock-copy").expect("a home of the test");
        for how in ["dropped", "released"] {
            let lock = HomeLock::take(home.folder()).expect("the lock is taken");
            let copy = lock.file.try_clone().expect("a copy of the open file");
            if how == "dropped" {
                drop(lock);
            } else {
                lock.release().expect("the lock is let go");
            }
            assert!(
                !HomeLock::probe(home.folder()).expect("the probe"),
                "a lock that was {how} is held by the copy of its file"
            );
            drop(copy);
        }
    }

    /// The lock knows its file from another of the same name, and from none.
    #[test]
    fn a_lock_whose_file_is_gone_or_another_stands_no_more() {
        let home = Home::new("lock-stands").expect("a home of the test");
        let lock = HomeLock::take(home.folder()).expect("the lock is taken");
        assert!(lock.stands());
        let file = home.folder().join(LOCK_FILE);
        std::fs::remove_file(&file).expect("the file goes under its lock");
        assert!(!lock.stands(), "no file is there");
        let other = HomeLock::take(home.folder()).expect("the lock of a new file");
        assert!(!lock.stands(), "another file is there");
        assert!(other.stands());
    }

    #[test]
    fn a_released_lock_is_taken_again_and_the_file_stays() {
        let home = Home::new("lock-released").expect("a home of the test");
        assert!(
            !HomeLock::probe(home.folder()).expect("the probe of a free lock"),
            "no process holds the lock of a new home"
        );
        let lock = HomeLock::take(home.folder()).expect("the first take");
        assert_eq!(lock.path(), home.folder().join(LOCK_FILE));
        lock.release().expect("the lock is let go");
        assert!(
            home.folder().join(LOCK_FILE).is_file(),
            "the file of the lock stays after the release"
        );
        let again = HomeLock::take(home.folder()).expect("the released lock is taken again");
        drop(again);
        assert!(
            !HomeLock::probe(home.folder()).expect("the probe after the drop"),
            "a dropped lock is free"
        );
    }
}
