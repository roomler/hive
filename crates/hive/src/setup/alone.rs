//! One setup or undo at a time works on a home.
//!
//! Two of them at once would each stop and start the daemon of the other, and one would remove what
//! the other places. So both take one lock before they look at anything, and hold it to their end.
//! The second one ends with 1, says that another runs, and changes nothing. A dry run takes none.
//!
//! The lock is the one that `hive setup claude` takes over a profile (`super::claude`, `Files::hold`).
//! It belongs to the process that holds it: the system lets it go when that process ends, however it
//! ends, so a setup that was killed keeps no later one away, and a loss of power neither.
//!
//! - **On macOS and Linux** it is a lock of the system on the folder of the home, and makes no file. So
//!   homes that lie side by side do not meet. A first setup makes that folder for it, and takes it away
//!   again where it put nothing there. Setup and undo hold the folder of the program too, where it is
//!   there: undo removes the home first and the program last, and no other setup places one between.
//! - **On Windows**, where a folder takes no such lock, it is a file in the user's folder for local data,
//!   named after the home, which the system removes when it is closed. The system names that folder and
//!   not a variable, since two terminals may differ in those. Beside the home the file would keep undo
//!   from removing the folder of a prefix.
//!
//! A profile whose folder is that of the home or of the program takes the same lock on macOS and Linux,
//! and its step would wait for its own setup. Setup takes none then, and says so, as where the system
//! takes no such lock.

use std::path::{Path, PathBuf};

use super::claude::files::{Files as _, Held, NotHeld, OsFiles};
use super::layout::Layout;

/// What setup or undo has against another one.
pub enum Alone {
    /// The lock, for as long as this lives.
    Held(Locks),
    /// No lock, and why.
    Without(String),
}

/// The locks of a run, which are let go when this is dropped.
pub struct Locks {
    /// The folders of the home that were made for the lock, the outermost first.
    made: Vec<PathBuf>,
    /// After `made` and the drop below, so that the folders go while they are held.
    _held: Vec<Box<dyn Held>>,
}

impl Alone {
    /// The folders that were not there before the lock: the home and those above it.
    pub fn made(&self) -> &[PathBuf] {
        match self {
            Self::Held(locks) => &locks.made,
            Self::Without(_) => &[],
        }
    }
}

impl Drop for Locks {
    fn drop(&mut self) {
        for folder in self.made.iter().rev() {
            // One that holds something stays, and so does each above it.
            if std::fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
}

/// Another setup or undo holds the lock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Another;

/// Takes the lock over the home of `layout`, or says that another holds it. It never waits. `makes` is
/// whether this run may make the home, as setup does and undo does not. `settings` are the settings
/// files of the profiles that this run may change.
pub fn alone(layout: &Layout, makes: bool, settings: &[PathBuf]) -> Result<Alone, Another> {
    match taken(layout, makes, settings) {
        Ok(locks) => Ok(Alone::Held(locks)),
        Err(NotHeld::Other) => Err(Another),
        Err(NotHeld::Refused(why)) => Ok(Alone::Without(why.to_string())),
    }
}

#[cfg(windows)]
fn taken(layout: &Layout, _: bool, _: &[PathBuf]) -> Result<Locks, NotHeld> {
    let home = super::harness::resolved(&layout.home);
    Ok(Locks {
        made: Vec::new(),
        _held: vec![named(&home)?],
    })
}

/// The lock over `home`, a folder as the system resolves it.
#[cfg(windows)]
fn named(home: &Path) -> Result<Box<dyn Held>, NotHeld> {
    use sha2::{Digest as _, Sha256};

    let home = home.to_string_lossy().to_lowercase();
    let named: String = Sha256::digest(home.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    static FILES: OsFiles = OsFiles;
    let folder = calls::local_data().map_err(NotHeld::Refused)?;
    FILES.hold(&folder.join(format!("hive-setup-{named}")))
}

/// The calls of the system that name the folder.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that name the folder of the user of this process, which the standard library reads from a variable"
)]
mod calls {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::ffi::OsStringExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::PathBuf;
    use std::ptr;

    use windows_sys::Win32::Security::TOKEN_QUERY;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows_sys::Win32::UI::Shell::GetUserProfileDirectoryW;

    /// The most UTF-16 units of the path of a folder.
    const PATH_MOST: usize = 32 * 1024;

    /// The user's folder for local data below the folder that the system keeps for the user of this
    /// process, or that folder where it holds none. `SHGetKnownFolderPath` follows the variable
    /// `USERPROFILE`, also where it is given the token of the process, and this call follows none.
    pub(super) fn local_data() -> io::Result<PathBuf> {
        let mut token = ptr::null_mut();
        // SAFETY: the handle of the current process needs no closing, and the call writes the handle of
        // its token into `token`, which the `OwnedHandle` below closes.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut path = vec![0_u16; PATH_MOST];
        let mut size = u32::try_from(path.len()).unwrap_or(u32::MAX);
        // SAFETY: the token is open with the right to query it, and the call writes at most `size`
        // units into `path`, the last one a zero.
        let named = unsafe {
            GetUserProfileDirectoryW(token.as_raw_handle(), path.as_mut_ptr(), &raw mut size)
        };
        if named == 0 {
            return Err(io::Error::last_os_error());
        }
        path.truncate(path.iter().position(|unit| *unit == 0).unwrap_or(0));
        let user = PathBuf::from(OsString::from_wide(&path));
        let local = user.join("AppData").join("Local");
        Ok(if local.is_dir() { local } else { user })
    }
}

/// How often a folder is looked for again that went as the lock on it was taken.
#[cfg(not(windows))]
const LOOKS: usize = 8;

#[cfg(not(windows))]
fn taken(layout: &Layout, makes: bool, settings: &[PathBuf]) -> Result<Locks, NotHeld> {
    use super::claude::files::{lock_of, through_links};

    static FILES: OsFiles = OsFiles;
    let resolved = |folder: &Path| std::fs::canonicalize(folder).ok();
    let of_a_profile = settings.iter().any(|file| {
        through_links(&FILES, file)
            .ok()
            .and_then(|file| lock_of(&FILES, &file))
            .is_some_and(|locked| {
                [&layout.home, &layout.bin]
                    .into_iter()
                    .any(|folder| resolved(folder).as_ref() == Some(&locked))
            })
    });
    if of_a_profile {
        return Err(NotHeld::Refused(std::io::Error::other(
            "the setup of a profile in the same folder takes that one",
        )));
    }
    let mut made = Vec::new();
    let mut held = Vec::new();
    for look in 1..=LOOKS {
        if makes {
            make(&layout.home, &mut made).map_err(NotHeld::Refused)?;
        }
        match hold(&layout.home)? {
            Some(home) => {
                held.push(home);
                break;
            }
            // Undo of a home that is not there makes none.
            None if !makes => break,
            None if look == LOOKS => {
                return Err(NotHeld::Refused(std::io::Error::other(
                    "the folder is not there once it is made",
                )));
            }
            None => made.clear(),
        }
    }
    let mut locks = Locks { made, _held: held };
    locks._held.extend(hold(&layout.bin)?);
    Ok(locks)
}

/// The lock on `folder`: `None` where it is not there, or went as the lock on it was taken.
#[cfg(not(windows))]
fn hold(folder: &Path) -> Result<Option<Box<dyn Held>>, NotHeld> {
    use std::os::unix::fs::MetadataExt as _;

    static FILES: OsFiles = OsFiles;
    let same = || {
        std::fs::metadata(folder)
            .ok()
            .filter(std::fs::Metadata::is_dir)
            .map(|folder| (folder.dev(), folder.ino()))
    };
    let Some(before) = same() else {
        return Ok(None);
    };
    match FILES.hold(&folder.join("lock")) {
        Ok(held) => Ok((same() == Some(before)).then_some(held)),
        Err(NotHeld::Refused(why)) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// Makes the folder of the home and each above it that is not there, and names in `made` those that
/// this call made. The home is its owner's alone, as the daemon makes it.
#[cfg(not(windows))]
fn make(home: &Path, made: &mut Vec<PathBuf>) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;

    let mut missing: Vec<&Path> = home
        .ancestors()
        .take_while(|above| !above.as_os_str().is_empty() && !above.exists())
        .collect();
    missing.reverse();
    for folder in missing {
        let mut builder = std::fs::DirBuilder::new();
        if folder == home {
            builder.mode(0o700);
        }
        match builder.create(folder) {
            Ok(()) => made.push(folder.to_path_buf()),
            Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(why) => return Err(why),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_core::place::System;
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The layout under a prefix of the test, whose folders are not there.
    fn layout(folder: &Path, prefix: &str) -> Layout {
        Layout::under(System::here(), &folder.join(prefix), None).expect("a full path")
    }

    fn is_held(layout: &Layout) -> bool {
        [true, false]
            .into_iter()
            .all(|makes| matches!(alone(layout, makes, &[]), Err(Another)))
    }

    #[test]
    fn one_at_a_time_holds_a_home_that_is_there_or_not_and_nothing_is_left() {
        let test = Home::new("setup-alone").expect("a folder of the test");
        let folder = test.folder();
        let ours = layout(folder, "prefix");
        let first = alone(&ours, true, &[]).expect("nobody holds it");
        assert!(matches!(first, Alone::Held(_)));
        assert!(is_held(&ours), "a first setup");
        let same = layout(folder, "prefix/../prefix");
        fs::create_dir_all(&ours.home).expect("the home is there");
        assert!(is_held(&same), "by another spelling");
        drop(first);
        if cfg!(unix) {
            assert!(!folder.join("prefix").exists(), "it put nothing there");
        }

        fs::create_dir_all(&ours.home).expect("the home is there");
        fs::write(ours.home.join("a file"), "kept").expect("a file of the home");
        let beside = Layout {
            home: ours.home.with_file_name("another"),
            bin: folder.join("another-bin"),
            ..ours.clone()
        };
        let next = alone(&ours, false, &[]).expect("it was let go");
        assert!(is_held(&ours));
        assert!(!is_held(&beside), "a home beside it is another one");
        drop(next);
        assert!(!is_held(&ours));
        let left = fs::read_dir(&ours.home).expect("it reads");
        assert_eq!(left.count(), 1, "no file of the lock");
        let left = fs::read_dir(folder.join("prefix")).expect("it reads");
        assert_eq!(left.count(), 1, "the home alone");
    }

    /// Undo removes the home before the program, and holds the program's folder until it is done.
    #[test]
    fn an_undo_that_removed_the_home_is_still_alone() {
        let test = Home::new("setup-alone-undo").expect("a folder of the test");
        let ours = layout(test.folder(), "prefix");
        for folder in [&ours.home, &ours.bin] {
            fs::create_dir_all(folder).expect("a folder of setup");
        }
        let undo = alone(&ours, false, &[]).expect("nobody holds it");
        fs::remove_dir(&ours.home).expect("undo removes the home");
        assert!(is_held(&ours));
        drop(undo);
        assert!(!is_held(&ours));
    }

    /// The step of the profile takes the lock of its folder, and would wait for its own setup.
    #[cfg(unix)]
    #[test]
    fn a_home_that_is_the_folder_of_a_profile_takes_no_lock_of_that_profile() {
        let test = Home::new("setup-alone-profile").expect("a folder of the test");
        let ours = layout(test.folder(), "prefix");
        fs::create_dir_all(&ours.home).expect("the home is there");
        let settings = super::super::claude::settings(&ours.home);
        let taken = alone(&ours, true, std::slice::from_ref(&settings));
        assert!(matches!(taken, Ok(Alone::Without(_))));
        assert!(
            OsFiles.hold(&settings).is_ok(),
            "the step of the profile takes it"
        );
    }
}
