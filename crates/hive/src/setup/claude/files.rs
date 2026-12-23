//! The files that setup reads and writes, behind one trait, so that a test sees each path that it
//! opens, and the one way setup writes a file whole.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The most links that setup follows from a settings file to the file that it names.
const LINKS_MOST: usize = 40;

/// The ending of the file that setup writes beside a file, before it renames it over the file.
pub const BESIDE: &str = ".hive-new";

/// The ending of the file beside a settings file that holds the lock on Windows ([`Files::hold`]).
#[cfg(windows)]
const LOCK: &str = ".hive-lock";

/// The lock over one settings file, which is let go when it is dropped.
pub trait Held {}

/// Why a lock over a settings file was not taken.
#[derive(Debug)]
pub enum NotHeld {
    /// Another process holds it.
    Other,
    /// The system takes no such lock here, as on some folders of a network.
    Refused(io::Error),
}

/// The files that setup reads and writes. Every path that setup opens goes through it.
pub trait Files {
    /// The bytes of a file, or `None` where there is no file.
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>>;
    /// Where the path is a symbolic link, the path that it names, as the link holds it; `None`
    /// where the path is no link or is not there.
    fn link(&self, path: &Path) -> io::Result<Option<PathBuf>>;
    /// Makes a new file with these bytes, and fails where one is there. The file gets the
    /// permissions of `like` where that file is there, and otherwise those of a file that its owner
    /// alone reads.
    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> io::Result<()>;
    /// Renames a file over another, which the system does in one step.
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Removes a file that is there.
    fn remove(&self, path: &Path) -> io::Result<()>;
    /// Makes a folder of Hive's home and those above it that are missing.
    fn folder(&self, path: &Path) -> io::Result<()>;
    /// Removes a folder of Hive's home that is empty.
    fn remove_folder(&self, path: &Path) -> io::Result<()>;
    /// The folder as the file system of the node resolves it, through every link, junction and
    /// short name, or `None` where it is no folder. It opens the folder itself, and lists nothing.
    fn resolve(&self, folder: &Path) -> Option<PathBuf>;
    /// Whether a file is there: setup asks it of the places where Git for Windows may lie, and of
    /// no path of a profile.
    fn is_file(&self, path: &Path) -> bool;
    /// The rights of a file ([`Rights`]), or `None` where there is no file. Setup asks it of the
    /// settings file in the form `http`, and undo puts them back ([`Files::put_rights`]).
    fn rights(&self, path: &Path) -> io::Result<Option<Rights>>;
    /// Makes a new file with these bytes that no account but its owner reads, and fails where one
    /// is there: on a system of modes with the mode `0600` whatever the mask of the process, and
    /// on Windows with the protected DACL that the home of Hive gives its secrets, which names the
    /// owner and SYSTEM alone and takes none of the rights that its folder hands down.
    fn create_own(&self, path: &Path, bytes: &[u8]) -> io::Result<()>;
    /// Gives a file that [`Files::create_own`] made the rights that [`Files::rights`] read of a
    /// file. Where the system refuses them, its error says what the file keeps.
    fn put_rights(&self, path: &Path, rights: &Rights) -> io::Result<()>;
    /// The names of the folders in a folder of Hive's home, and none where it is not there: setup
    /// lists the records of its home, and no folder of a profile.
    fn folders(&self, folder: &Path) -> io::Result<Vec<String>>;
    /// Takes the lock over a settings file, which is no link, for as long as what it gives stands.
    /// It never waits.
    ///
    /// The lock belongs to the file and to no home, so two homes meet at it, and it ends with the
    /// process that holds it, however that ends. On macOS and Linux it is the lock of the system
    /// (`flock`) on the folder of the file, which makes no file. A folder takes no such lock on
    /// Windows. There it is a file beside the settings, `settings.json.hive-lock`, opened so that
    /// no other process opens it, and which the system removes when it is closed. A loss of power
    /// may leave that file, and it then holds nobody up, since the lock is the open file.
    fn hold(&self, file: &Path) -> Result<Box<dyn Held + '_>, NotHeld>;
    /// Waits before the next look at a lock that is held.
    fn wait(&self, pause: Duration) {
        crate::daemon::sources::pause(pause);
    }
}

/// The open file is the lock on Windows, and its close lets go.
#[cfg(windows)]
impl Held for std::fs::File {}

/// The open folder whose lock [`OsFiles`] holds.
#[cfg(not(windows))]
struct Lock(std::fs::File);

#[cfg(not(windows))]
impl Held for Lock {}

#[cfg(not(windows))]
impl Drop for Lock {
    /// Unlocks, where the close alone would leave the lock to a copy of the open folder, which a
    /// process that is being started has.
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// The rights of a file, as setup keeps them to put them back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Rights {
    /// On a system of modes: the bits of its mode.
    Mode(u32),
    /// On Windows: its owner and its DACL, with whether the DACL is protected, as the text of a
    /// security descriptor in the language of Windows, such as `O:<sid>D:AI(A;ID;FA;;;SY)`.
    Descriptor(String),
}

/// The mode of a file that its owner alone reads, on a system of modes.
#[cfg(unix)]
const OWN_MODE: u32 = 0o600;

/// The files of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct OsFiles;

impl Files for OsFiles {
    fn read(&self, path: &Path) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn link(&self, path: &Path) -> io::Result<Option<PathBuf>> {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => std::fs::read_link(path).map(Some),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn create(&self, path: &Path, bytes: &[u8], like: Option<&Path>) -> io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
            let mode = like
                .and_then(|like| std::fs::metadata(like).ok())
                .map_or(0o600, |metadata| metadata.permissions().mode() & 0o777);
            options.mode(mode);
        }
        #[cfg(not(unix))]
        let _ = like;
        let mut file = options.open(path)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    fn folder(&self, path: &Path) -> io::Result<()> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(path)
    }

    fn remove_folder(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_dir(path)
    }

    fn resolve(&self, folder: &Path) -> Option<PathBuf> {
        hive_store::ingest::places::disk::canonical(folder)
    }

    fn rights(&self, path: &Path) -> io::Result<Option<Rights>> {
        #[cfg(windows)]
        return descriptor::read(path).map(|read| read.map(Rights::Descriptor));
        #[cfg(not(windows))]
        match std::fs::metadata(path) {
            #[cfg(unix)]
            Ok(metadata) => {
                use std::os::unix::fs::PermissionsExt as _;
                Ok(Some(Rights::Mode(metadata.permissions().mode() & 0o7777)))
            }
            #[cfg(not(unix))]
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn create_own(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(OWN_MODE)
                .open(path)?;
            // The mask of the process takes bits from the mode of a new file: the mode is set
            // whole once the file is there.
            file.set_permissions(std::fs::Permissions::from_mode(OWN_MODE))?;
            file
        };
        #[cfg(windows)]
        let mut file = crate::daemon::home::create_own(path)?;
        #[cfg(not(any(unix, windows)))]
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        io::Write::write_all(&mut file, bytes)?;
        file.sync_all()
    }

    fn put_rights(&self, path: &Path, rights: &Rights) -> io::Result<()> {
        match rights {
            #[cfg(unix)]
            Rights::Mode(mode) => {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(*mode)).map_err(
                    |why| {
                        io::Error::new(
                            why.kind(),
                            format!("the file keeps the mode {OWN_MODE:04o}: {why}"),
                        )
                    },
                )
            }
            #[cfg(windows)]
            Rights::Descriptor(text) => descriptor::put(path, text),
            other => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("this system keeps no rights of the kind {other:?}"),
            )),
        }
    }

    fn folders(&self, folder: &Path) -> io::Result<Vec<String>> {
        let entries = match std::fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && let Some(name) = entry.file_name().to_str()
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    #[cfg(not(windows))]
    fn hold(&self, file: &Path) -> Result<Box<dyn Held + '_>, NotHeld> {
        let folder =
            std::fs::File::open(file.parent().unwrap_or(file)).map_err(NotHeld::Refused)?;
        match folder.try_lock() {
            Ok(()) => Ok(Box::new(Lock(folder))),
            Err(std::fs::TryLockError::WouldBlock) => Err(NotHeld::Other),
            Err(std::fs::TryLockError::Error(why)) => Err(NotHeld::Refused(why)),
        }
    }

    #[cfg(windows)]
    fn hold(&self, file: &Path) -> Result<Box<dyn Held + '_>, NotHeld> {
        use std::os::windows::fs::OpenOptionsExt as _;

        use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

        let held = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(named(file, LOCK));
        match held {
            Ok(held) => Ok(Box::new(held)),
            Err(why) if why.raw_os_error() == Some(ERROR_SHARING_VIOLATION.cast_signed()) => {
                Err(NotHeld::Other)
            }
            Err(why) => Err(NotHeld::Refused(why)),
        }
    }
}

/// Why a file was not written.
#[derive(Debug)]
pub enum NotWritten {
    /// The system refused.
    Io(io::Error),
    /// The file changed between the reading of setup and its writing: someone else wrote it.
    Changed,
    /// The links from the file lead round, or further than setup follows.
    Links,
}

impl std::fmt::Display for NotWritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Changed => f.write_str(
                "the file changed while setup ran, and is left as it is now: run the command again",
            ),
            Self::Links => write!(f, "the links from the file lead further than {LINKS_MOST}"),
        }
    }
}

impl From<io::Error> for NotWritten {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The file that a path names through its links: the path itself where it is no link.
pub fn through_links(files: &dyn Files, path: &Path) -> Result<PathBuf, NotWritten> {
    let mut at = path.to_path_buf();
    for _ in 0..LINKS_MOST {
        match files.link(&at)? {
            None => return Ok(at),
            Some(named) => {
                at = if named.is_absolute() {
                    named
                } else {
                    at.parent()
                        .map_or(named.clone(), |folder| folder.join(&named))
                };
            }
        }
    }
    Err(NotWritten::Links)
}

/// What the lock over a settings file is of, as [`Files::hold`] takes it: the folder of the file, and on
/// Windows the file as well. Two spellings of one give one. `None` where the folder is not there.
pub fn lock_of(files: &dyn Files, file: &Path) -> Option<PathBuf> {
    let folder = files.resolve(file.parent()?)?;
    Some(match file.file_name() {
        Some(name) if cfg!(windows) => folder.join(name),
        _ => folder,
    })
}

/// The file beside a file, that setup writes before it renames it over the file.
pub fn beside(path: &Path) -> PathBuf {
    named(path, BESIDE)
}

/// The file beside a file, of its name and this ending.
fn named(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    path.with_file_name(name)
}

/// Writes a file whole: a file beside it first, which takes the permissions of the file, then
/// renamed over it, so that the harness never reads half a file. Where the path is a link, the file
/// that it names is written and the link stays. With `expect`, the file is read again before the
/// rename, and left where it is no longer what setup read: `None` where there was no file.
pub fn write_whole(
    files: &dyn Files,
    path: &Path,
    bytes: &[u8],
    expect: Option<Option<&[u8]>>,
) -> Result<(), NotWritten> {
    write_whole_as(files, path, bytes, expect, As::Like).map(|_| ())
}

/// The rights that [`write_whole_as`] gives the file it writes.
#[derive(Clone, Copy, Debug)]
pub enum As<'a> {
    /// The permissions of the file, as [`Files::create`] gives them.
    Like,
    /// Its owner's alone, as [`Files::create_own`] gives them: the settings file that holds the
    /// key of the hooks.
    Own,
    /// The rights that the file had before setup, which undo puts back: the file is made as with
    /// [`As::Own`], and then given them, so that it is at no moment wider than either.
    Back(&'a Rights),
}

/// [`write_whole`], the file with the rights `rights`. It gives the error of putting the rights
/// of [`As::Back`] where the system refused them, which says what the file keeps: the file is
/// written all the same, and the caller says so.
pub fn write_whole_as(
    files: &dyn Files,
    path: &Path,
    bytes: &[u8],
    expect: Option<Option<&[u8]>>,
    rights: As<'_>,
) -> Result<Option<io::Error>, NotWritten> {
    let target = through_links(files, path)?;
    let new = beside(&target);
    let create = || match rights {
        As::Own | As::Back(_) => files.create_own(&new, bytes),
        As::Like => files.create(&new, bytes, Some(&target)),
    };
    match create() {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            // A file that an earlier run left beside, which is setup's own.
            files.remove(&new)?;
            create()?;
        }
        made => made?,
    }
    // The rights go onto the file beside, before the rename, which keeps them.
    let refused = match rights {
        As::Back(rights) => files.put_rights(&new, rights).err(),
        As::Like | As::Own => None,
    };
    if let Some(expected) = expect {
        let now = match files.read(&target) {
            Ok(now) => now,
            Err(error) => {
                let _ = files.remove(&new);
                return Err(error.into());
            }
        };
        if now.as_deref() != expected {
            let _ = files.remove(&new);
            return Err(NotWritten::Changed);
        }
    }
    files.rename(&new, &target).map_err(|error| {
        let _ = files.remove(&new);
        NotWritten::Io(error)
    })?;
    Ok(refused)
}

/// The rights of a file on Windows as the text of a security descriptor ([`Rights::Descriptor`]):
/// its owner and its DACL, read and given back. The standard library reads no rights, so this is
/// done through the calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read the owner and the DACL of a file as text, and give a file the owner and the DACL of a text, which the standard library does not give"
)]
mod descriptor {
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl, GetSecurityDescriptorDacl,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        SE_DACL_PROTECTED, SECURITY_DESCRIPTOR_CONTROL, SetFileSecurityW,
        UNPROTECTED_DACL_SECURITY_INFORMATION,
    };

    /// A text as Windows takes it, ending with a zero.
    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// A descriptor that a call of Windows allocated, freed when it is dropped.
    struct Local(PSECURITY_DESCRIPTOR);

    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the pointer is one that a call of Windows allocated with `LocalAlloc`,
                // and nothing else frees it.
                unsafe { LocalFree(self.0) };
            }
        }
    }

    /// The owner and the DACL of the file at `path` as text, or `None` where there is no file.
    pub(super) fn read(path: &Path) -> io::Result<Option<String>> {
        let name = wide(path.as_os_str());
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the name ends with a zero, and the call allocates the descriptor, which `Local`
        // frees.
        let read = unsafe {
            GetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        let descriptor = Local(descriptor);
        match read {
            ERROR_SUCCESS => {}
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(None),
            code => return Err(io::Error::from_raw_os_error(code.cast_signed())),
        }
        let mut text: *mut u16 = ptr::null_mut();
        // SAFETY: the descriptor is whole, and the call allocates the text, which is freed below
        // once it is copied.
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.0,
                SDDL_REVISION_1,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &raw mut text,
                ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(io::Error::last_os_error());
        }
        let text = Local(text.cast());
        // SAFETY: the call wrote a text that ends with a zero, which lives until `text` drops.
        let words = unsafe {
            let start = text.0.cast::<u16>();
            let mut length = 0;
            while *start.add(length) != 0 {
                length += 1;
            }
            std::slice::from_raw_parts(start, length).to_vec()
        };
        String::from_utf16(&words)
            .map(Some)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the rights read as no text"))
    }

    /// Gives the file at `path`, which [`super::Files::create_own`] made, the owner and the DACL of
    /// the text `text`: the owner as it is, and the entries of the DACL that were not inherited,
    /// protected or not as the text says. A DACL that is not protected takes the entries that its
    /// folder hands down now, which the system works out again, and not those of the text, which
    /// its folder handed down when it was read. The DACL is given where the owner is refused, and
    /// the error says which is not put back and what the file keeps.
    pub(super) fn put(path: &Path, text: &str) -> io::Result<()> {
        let name = wide(path.as_os_str());
        let words = wide(std::ffi::OsStr::new(text));
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the text ends with a zero, and the call allocates the descriptor, which `Local`
        // frees.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                words.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                ptr::null_mut(),
            )
        };
        if made == 0 {
            return Err(kept_own(&io::Error::last_os_error(), None));
        }
        let descriptor = Local(descriptor);
        // The owner first, while the DACL that the file has lets its maker change the owner.
        // SAFETY: the name ends with a zero, and the descriptor is whole and lives.
        let owned = unsafe {
            SetFileSecurityW(name.as_ptr(), OWNER_SECURITY_INFORMATION, descriptor.0) != 0
        };
        let owner_refused = (!owned).then(io::Error::last_os_error);
        let mut control: SECURITY_DESCRIPTOR_CONTROL = 0;
        let mut revision = 0u32;
        let mut present = 0;
        let mut defaulted = 0;
        let mut dacl: *mut ACL = ptr::null_mut();
        // SAFETY: the descriptor is whole and lives, and each pointer is to a local of the type the
        // call writes; the DACL that it names lies inside the descriptor.
        let read = unsafe {
            GetSecurityDescriptorControl(descriptor.0, &raw mut control, &raw mut revision) != 0
                && GetSecurityDescriptorDacl(
                    descriptor.0,
                    &raw mut present,
                    &raw mut dacl,
                    &raw mut defaulted,
                ) != 0
        };
        if !read {
            return Err(kept_own(
                &io::Error::last_os_error(),
                owner_refused.as_ref(),
            ));
        }
        if present == 0 {
            return Err(kept_own(
                &io::Error::new(io::ErrorKind::InvalidData, "the record holds no DACL"),
                owner_refused.as_ref(),
            ));
        }
        let protection = if control & SE_DACL_PROTECTED == 0 {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        } else {
            PROTECTED_DACL_SECURITY_INFORMATION
        };
        // SAFETY: the name ends with a zero, and the DACL lies in the descriptor, which lives; the
        // owner, the group and the SACL are not given.
        let set = unsafe {
            SetNamedSecurityInfoW(
                name.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | protection,
                ptr::null_mut(),
                ptr::null_mut(),
                dacl,
                ptr::null(),
            )
        };
        if set != ERROR_SUCCESS {
            return Err(kept_own(
                &io::Error::from_raw_os_error(set.cast_signed()),
                owner_refused.as_ref(),
            ));
        }
        match owner_refused {
            Some(why) => Err(io::Error::new(
                why.kind(),
                format!("the DACL is put back, and the owner is not: {why}"),
            )),
            None => Ok(()),
        }
    }

    /// The error of a DACL that is not put back: the file keeps the protected DACL that
    /// [`super::Files::create_own`] gave it.
    fn kept_own(why: &io::Error, owner_refused: Option<&io::Error>) -> io::Error {
        let owner = match owner_refused {
            Some(owner) => format!(", nor the owner ({owner})"),
            None => String::new(),
        };
        io::Error::new(
            why.kind(),
            format!(
                "the DACL is not put back ({why}){owner}, and the file keeps the DACL of the account that ran undo and SYSTEM alone"
            ),
        )
    }
}
