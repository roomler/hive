//! Whether a file that the person allowed stands now where they allowed it: the look at the disk right before a call is
//! judged (`docs/concepts/sanitizer.md`, the rules).
//!
//! The person said yes to a path, and what lies there can be put in the place of another file: a link to a file with
//! secrets, a link in the place of a folder on the way, or a second name of such a file. None of them is what the person
//! allowed. So a file stands where all of this holds:
//!
//! - **The path leads to itself.** The system leads through every link, junction and drive that stands for a folder, and
//!   gives back the same path, letter for letter.
//! - **It is a plain file with one name.** A hard link is a name of a file as good as any other, and no path shows it,
//!   so a file with two names does not stand.
//! - **It lies in the checkout in which the session runs**, or in the folder of the session where that is in no checkout,
//!   and no other checkout and no other project lies between the two. The project of a session is what a file of its
//!   repository says, and whoever writes a repository can write the id of any project there. The folder in which the
//!   session runs is what Hive found.
//! - **The session still runs in that checkout.** Hive records the checkout of a folder once, and the folder can become a
//!   checkout or a project of its own later, or a link to another place. So the look begins where that folder leads now,
//!   and none lies between it and that top either. The top itself still leads to itself, since a link in its place can
//!   lead to the checkout of the file.
//!
//! **What is not known does not stand**: a file that the disk says nothing of, a folder on the way that cannot be looked
//! at, and a session whose folder is not known.
//!
//! The look is on a thread apart, and a call waits [`WITHIN`] for it, since a path of a drive that is away can take
//! minutes to give no answer. No more than [`LOOKS`] wait so at a time, and while they do no file stands.
//!
//! **What is left**: the harness reads the file after the look. Who changes the path between the two has what the
//! harness gets read, as with every file that no rule names. What is found in it is masked in either case. And no look
//! shows that another file was mounted over this one, which takes the rights of the administrator.

use std::fs::{self, Metadata};
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive_core::place::{Folder, Spelling, System};
use hive_rules::sanitizer::denied::AllowedPath;
use hive_store::ingest::places::disk::canonical;

/// How long a call waits for the disk. A test that expects a file to stand waits longer, since the machine that runs it can
/// be busy with many others.
pub const WITHIN: Duration = if cfg!(test) {
    Duration::from_secs(60)
} else {
    Duration::from_millis(250)
};

/// How many looks run at a time. One whose disk gives no answer runs until it does.
pub const LOOKS: usize = 4;

/// What stands at the top of a checkout and of a project. What lies below one of them, itself below the top of the
/// checkout of the session, is of another checkout or another project.
const TOPS: [&str; 2] = [".git", ".hive/project.toml"];

/// Where a session runs, as Hive found it when the session was started. The folder in which it works now is another one
/// after a `cd`, and what the harness says of that one opens nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Runs {
    /// The folder in which it was started.
    pub folder: Folder,
    /// The top of the checkout of that folder, or the folder itself where that was in no checkout.
    pub top: Folder,
}

/// Who says whether a file stands for a session.
pub type Look = Arc<dyn Fn(&AllowedPath, &Runs) -> bool + Send + Sync>;

/// Whether files stand, by the disk.
#[derive(Clone)]
pub struct Stands {
    look: Look,
    within: Duration,
    running: Arc<AtomicUsize>,
}

/// The place of a look among [`LOOKS`], which it gives back at its end, also where it ends on a fault.
struct Running(Arc<AtomicUsize>);

impl Running {
    /// One more, or `None` where there is no place.
    fn one_of(running: &Arc<AtomicUsize>) -> Option<Self> {
        let one = Self(Arc::clone(running));
        (running.fetch_add(1, Ordering::SeqCst) < LOOKS).then_some(one)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Default for Stands {
    /// By the disk of this machine.
    fn default() -> Self {
        Self::by(Arc::new(on_the_disk), WITHIN)
    }
}

impl Stands {
    /// By what `look` says, for which a call waits as long as `within`.
    pub fn by(look: Look, within: Duration) -> Self {
        Self {
            look,
            within,
            running: Arc::default(),
        }
    }

    /// Whether `file` stands for a session that `runs` there. No answer is no.
    pub fn says(&self, file: &AllowedPath, runs: &Runs) -> bool {
        let Some(running) = Running::one_of(&self.running) else {
            return false;
        };
        let (says, said) = mpsc::channel();
        let (look, file, runs) = (Arc::clone(&self.look), file.clone(), runs.clone());
        let apart = thread::Builder::new().name("allowed-file".to_owned());
        let looks = move || {
            let _running = running;
            // Nobody listens any more where it took too long.
            let _ = says.send(look(&file, &runs));
        };
        apart.spawn(looks).is_ok() && said.recv_timeout(self.within).unwrap_or(false)
    }
}

/// Whether `file` stands on the disk for a session that `runs` there.
fn on_the_disk(file: &AllowedPath, runs: &Runs) -> bool {
    let file = Path::new(file.as_str());
    lies_in(file, runs) && is_itself(file).unwrap_or(false)
}

/// Where `folder` leads now, as the disk spells it: found as the folder of a session is when Hive records it.
fn led(folder: &Folder) -> Option<Folder> {
    let led = canonical(Path::new(folder.as_str()))?;
    Folder::new(led.to_str()?).ok()
}

/// Whether `file` is a plain file with one name, to which its path leads through no link.
pub fn is_itself(file: &Path) -> io::Result<bool> {
    // A path of another system is one of this one that begins in the folder of the daemon.
    if !file.is_absolute() {
        return Ok(false);
    }
    let found = fs::symlink_metadata(file)?;
    if !found.is_file() {
        return Ok(false);
    }
    let led = fs::canonicalize(file)?;
    Ok(is_the_same(&led, file) && names(file, &found)? == 1)
}

/// Whether `led`, as the system gives a path, is `file` letter for letter.
fn is_the_same(led: &Path, file: &Path) -> bool {
    let (Some(led), Some(file)) = (led.to_str(), file.to_str()) else {
        return false;
    };
    // Windows writes a path that it led through with this before its drive.
    let led = if cfg!(windows) {
        led.strip_prefix(r"\\?\").unwrap_or(led)
    } else {
        led
    };
    led == file
}

/// How many names the file at `file` has on its disk.
#[cfg(unix)]
fn names(_: &Path, found: &Metadata) -> io::Result<u64> {
    Ok(std::os::unix::fs::MetadataExt::nlink(found))
}

#[cfg(windows)]
fn names(file: &Path, _: &Metadata) -> io::Result<u64> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;

    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_READ_ATTRIBUTES, GetFileInformationByHandle,
    };

    let mut options = fs::OpenOptions::new();
    let file = options.access_mode(FILE_READ_ATTRIBUTES).open(file)?;
    let mut about = BY_HANDLE_FILE_INFORMATION::default();
    #[allow(
        unsafe_code,
        reason = "the standard library gives the number of the names of a file in no stable function"
    )]
    // SAFETY: the handle is open for as long as `file` lives, and `about` is a value of the type that the call fills.
    let told = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut about) };
    if told == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(about.nNumberOfLinks.into())
}

/// Whether `file` lies in the checkout in which the session `runs`, with the top of no other checkout and of no other
/// project between the two, nor between the folder of the session and the top of that checkout.
pub fn lies_in(file: &Path, runs: &Runs) -> bool {
    let (Some(folder), Some(top)) = (led(&runs.folder), led(&runs.top)) else {
        return false;
    };
    let key = |folder: &Folder| Spelling::of(System::here(), folder).key().to_owned();
    if key(&top) != key(&runs.top) {
        return false;
    }
    let folder = Path::new(folder.as_str());
    reaches(file.ancestors().skip(1), &top) && reaches(folder.ancestors(), &top)
}

/// Whether `way`, a folder and those above it, comes to `top` before it comes to the top of anything else. Both are spelled
/// as the disk spells them, so on Windows, where a folder can be one in which case counts, their letters are compared too.
fn reaches<'a>(way: impl Iterator<Item = &'a Path>, top: &Folder) -> bool {
    let system = System::here();
    let key = Spelling::of(system, top);
    for folder in way {
        let spelled = folder.to_str().and_then(|text| Folder::new(text).ok());
        let Some(spelled) = spelled else {
            return false;
        };
        if Spelling::of(system, &spelled).key() == key.key() {
            return !cfg!(windows) || spelled.as_str() == top.as_str();
        }
        if TOPS.iter().any(|name| can_be_there(&folder.join(name))) {
            return false;
        }
    }
    false
}

/// Whether something is at `path`, or nobody can say it.
fn can_be_there(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
pub(super) mod tests;
