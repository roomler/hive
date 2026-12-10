//! The home directory of Hive, and the file in it that says where the API is.
//!
//! The home is the folder that `HIVE_HOME` names, or `.hive` in the home folder of the user. A
//! path is a value: it is joined and never written as text with a separator of one system.
//!
//! # The home
//!
//! Where Hive makes its home, it makes it for its user alone: on the systems that have file modes
//! with the mode `0700`, and on Windows with a protected DACL that gives the user and SYSTEM every
//! right, hands both down to what is made in the home, and names no other principal. The owner of
//! the home is set to the user, since the token of an elevated process would make the
//! Administrators its owner. The folders above the home that are missing are made as the system
//! makes a folder, and a home that exists keeps the rights it has.
//!
//! # The file
//!
//! The daemon writes `api.json` once it listens, and removes it when it stops. The file is written
//! beside its place and moved onto it, so a reader sees no half of it, and no other user reads it,
//! wherever the home lies. The file beside is created anew at each start: one that an earlier start
//! left is removed first, since a file that is opened keeps the rights it has. On the systems that
//! have file modes it is created with the mode `0600`. On Windows it is created with a protected
//! DACL that names its owner, the user of the daemon, and SYSTEM alone, so that it takes none of
//! the rights that its folder hands down: a home outside the user's profile, in a folder that every
//! user of the computer reads, gives them no token. The move keeps the rights of the file.
//!
//! # The readers
//!
//! The proof of an answer shows that it comes from the program that `api.json` names, so whoever
//! may write the file decides where a hook goes. Another user who may write in a home, as in one
//! made in a folder that every user may change, could put an `api.json` of their own there while
//! the daemon is stopped, and be sent the input of every hook. So a reader takes the file only
//! where it is the user's own, as OpenSSH takes its own files. It opens the file without following
//! a link and without waiting on it (`O_NOFOLLOW` and `O_NONBLOCK` on the systems that have file
//! modes, `FILE_FLAG_OPEN_REPARSE_POINT` on Windows), and judges what it opened:
//!
//! - it is a plain file and no link, so no FIFO, folder or device;
//! - its owner is the user that reads it, or root on the systems that have file modes, or SYSTEM
//!   or the Administrators on Windows;
//! - no one else may change what it holds or who may: on the systems that have file modes no
//!   write bit is set for its group or for others, and on Windows no ACE of its DACL that applies
//!   to the file lets a SID other than those that may own it write its data, its DACL or its owner.
//!
//! It then reads at most [`API_FILE_MOST`] bytes. A client takes a file that fails as no daemon of
//! the user's own ([`NotOwn`]), as it takes a home without the file, or a file whose port no one
//! listens on. The daemon reads its own file so once it has written it, and does not serve behind a
//! file that its clients refuse (the module doc of `listen.rs`, The start).

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use hive_api::contract::door::{API_FILE, ApiFile};

/// The variable that names the home.
pub const HOME_VAR: &str = "HIVE_HOME";

/// The most bytes of `api.json` that a reader reads: far over what the daemon writes, which is
/// under 200 bytes, so that a later revision may add to it.
pub const API_FILE_MOST: usize = 64 * 1024;

/// Why an `api.json` is not the user's own, so that a client takes it as no daemon (the module doc,
/// The readers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotOwn {
    /// It is a link, which the reader does not follow.
    Link,
    /// It is no plain file: a FIFO, a folder or a device.
    NotAFile,
    /// Its owner is another user.
    Owner,
    /// Others may change what it holds, or who may.
    Writable,
    /// It holds more than [`API_FILE_MOST`] bytes.
    TooLarge,
}

impl fmt::Display for NotOwn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link => f.write_str("it is a link"),
            Self::NotAFile => f.write_str("it is no plain file"),
            Self::Owner => f.write_str("its owner is another user"),
            Self::Writable => f.write_str("others may change it"),
            Self::TooLarge => write!(f, "it holds more than {API_FILE_MOST} bytes"),
        }
    }
}

impl std::error::Error for NotOwn {}

impl From<NotOwn> for io::Error {
    fn from(why: NotOwn) -> Self {
        Self::new(io::ErrorKind::InvalidData, why)
    }
}

impl NotOwn {
    /// The one that `error` carries, where it is one.
    pub fn of(error: &io::Error) -> Option<Self> {
        error.get_ref()?.downcast_ref::<Self>().copied()
    }
}

/// The home: what the variable names, or `.hive` under the home folder of the user.
pub fn home(named: Option<OsString>, user_home: Option<PathBuf>) -> Option<PathBuf> {
    match named {
        Some(named) if !named.is_empty() => Some(PathBuf::from(named)),
        _ => user_home.map(|folder| folder.join(".hive")),
    }
}

/// The home of this process.
pub fn here() -> Option<PathBuf> {
    home(std::env::var_os(HOME_VAR), std::env::home_dir())
}

/// Writes `api.json` into the home, which it makes where it is missing (the module doc, The home).
pub fn write_api_file(home: &Path, file: &ApiFile) -> io::Result<()> {
    make_home(home)?;
    let beside = home.join(format!("{API_FILE}.new"));
    let text = serde_json::to_vec(file).map_err(io::Error::other)?;
    // A file that an earlier start left beside keeps the rights it has, so it goes first, and the
    // file is created where none is: a file that comes back in between fails the start.
    match fs::remove_file(&beside) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    io::Write::write_all(&mut created(&beside)?, &text)?;
    fs::rename(&beside, home.join(API_FILE))
}

/// Makes the home where it is missing, for its user alone, and the folders above it that are
/// missing as the system makes a folder (the module doc, The home). A home that exists keeps its
/// rights.
fn make_home(home: &Path) -> io::Result<()> {
    if let Some(above) = home.parent().filter(|above| !above.as_os_str().is_empty()) {
        fs::create_dir_all(above)?;
    }
    match made(home) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    }
}

/// Makes the folder at `path`, which is not there, for its user alone: with the mode `0700` on
/// the systems that have file modes (the module doc, The home).
#[cfg(not(windows))]
fn made(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path)
}

/// Creates the file at `path`, which is not there, for writing, readable by its owner alone (the
/// module doc).
#[cfg(not(windows))]
fn created(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(windows)]
use rights::{created, made};

/// Reads `api.json` of the home where it is the user's own (the module doc, The readers). A file
/// that is not is the error [`NotOwn`], and a home without the file the error `NotFound` of the
/// system.
pub fn read_api_file(home: &Path) -> io::Result<ApiFile> {
    let file = opened(&home.join(API_FILE))?;
    let metadata = file.metadata()?;
    if metadata.file_type().is_symlink() {
        return Err(NotOwn::Link.into());
    }
    if !metadata.is_file() {
        return Err(NotOwn::NotAFile.into());
    }
    judged(&file, &metadata)?;
    let mut text = Vec::new();
    file.take(API_FILE_MOST as u64 + 1).read_to_end(&mut text)?;
    if text.len() > API_FILE_MOST {
        return Err(NotOwn::TooLarge.into());
    }
    serde_json::from_slice(&text).map_err(io::Error::other)
}

/// Opens the file at `path` to read it, without following a link and without waiting on it (the
/// module doc, The readers). A link that the system refuses to open so is the error
/// [`NotOwn::Link`].
fn opened(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let opened = options.open(path);
    // Linux and macOS refuse to open a link under O_NOFOLLOW with ELOOP, the BSDs with EMLINK.
    #[cfg(unix)]
    if let Err(error) = &opened
        && matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK))
    {
        return Err(NotOwn::Link.into());
    }
    opened
}

/// Judges the owner of the open file, and whether others may change it (the module doc, The
/// readers).
#[cfg(unix)]
fn judged(_file: &File, metadata: &fs::Metadata) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    if !is_own(metadata.uid(), user::effective()) {
        return Err(NotOwn::Owner.into());
    }
    if metadata.mode() & 0o022 != 0 {
        return Err(NotOwn::Writable.into());
    }
    Ok(())
}

/// Judges the owner of the open file, and whether others may change it (the module doc, The
/// readers).
#[cfg(windows)]
fn judged(file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    rights::judged(file)
}

/// A system with neither file modes nor DACLs gives a reader no owner and no rights to judge.
#[cfg(not(any(unix, windows)))]
fn judged(_file: &File, _metadata: &fs::Metadata) -> io::Result<()> {
    Ok(())
}

/// Whether a file whose owner is `owner` is the own of the user `user`: one of the user's, or of
/// root's.
#[cfg(unix)]
fn is_own(owner: u32, user: u32) -> bool {
    owner == user || owner == 0
}

/// The user of this process on the systems that have file modes.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the call of the system that names the effective user of this process, which the standard library does not give"
)]
mod user {
    /// The effective user of this process, the owner of what it makes.
    pub(super) fn effective() -> u32 {
        // SAFETY: the call takes nothing, reads the user of the process and cannot fail.
        unsafe { libc::geteuid() }
    }
}

/// Removes `api.json` of the home. A file that is gone already is no error.
pub fn remove_api_file(home: &Path) -> io::Result<()> {
    match fs::remove_file(home.join(API_FILE)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The rights of the home and of `api.json` on Windows (the module doc): a protected DACL that
/// names their owner and SYSTEM alone, and the judgement of a reader of the owner and the DACL of
/// `api.json`. The standard library makes a file or a folder with the rights that its folder hands
/// down and reads no rights, so this is done through the calls of Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that make the home and api.json with a DACL of their own and read the owner and the DACL of api.json, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_SUCCESS, GENERIC_ALL, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_REVISION, ACL_SIZE_INFORMATION,
        AclSizeInformation, AddAccessAllowedAceEx, CONTAINER_INHERIT_ACE, CreateWellKnownSid,
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation, GetLengthSid,
        GetTokenInformation, INHERIT_ONLY_ACE, InitializeAcl, InitializeSecurityDescriptor,
        OBJECT_INHERIT_ACE, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SECURITY_MAX_SID_SIZE,
        SetSecurityDescriptorControl, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner,
        TOKEN_QUERY, TOKEN_USER, TokenUser, WELL_KNOWN_SID_TYPE, WinBuiltinAdministratorsSid,
        WinLocalSystemSid,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ALL_ACCESS, FILE_APPEND_DATA,
        FILE_ATTRIBUTE_NORMAL, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
    };
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE, ACCESS_DENIED_ACE_TYPE,
        ACCESS_DENIED_CALLBACK_ACE_TYPE, ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE,
        ACCESS_DENIED_OBJECT_ACE_TYPE, SECURITY_DESCRIPTOR_REVISION,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::NotOwn;

    /// A SID in a buffer of its own, aligned as the calls that read it need.
    pub(super) struct Sid(Vec<u32>);

    impl Sid {
        /// The SID as the calls of Windows take it.
        pub(super) fn as_psid(&self) -> PSID {
            self.0.as_ptr().cast_mut().cast()
        }

        /// Its length in bytes.
        fn length(&self) -> usize {
            // SAFETY: the buffer holds a whole SID, which `user` and `well_known` wrote.
            unsafe { GetLengthSid(self.as_psid()) as usize }
        }
    }

    /// The SID of the user of this process.
    pub(super) fn user() -> io::Result<Sid> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the handle of the current process needs no closing, and the call writes the
        // handle of its token into `token`, which the `OwnedHandle` below closes.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `token` is a handle that the call above opened and that nothing else owns.
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut length = 0_u32;
        // SAFETY: a call with no buffer writes only the length that the information needs.
        unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &raw mut length,
            )
        };
        // Words of eight bytes, so that the pointer in `TOKEN_USER` is aligned.
        let mut buffer = vec![0_u64; (length as usize).div_ceil(8)];
        // SAFETY: the buffer holds `length` bytes or more.
        let read = unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                length,
                &raw mut length,
            )
        };
        if read == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call wrote a `TOKEN_USER` at the start of the buffer, whose SID lies in the
        // buffer, and the copy is made before the buffer is dropped.
        unsafe {
            let sid = (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let size = GetLengthSid(sid) as usize;
            let mut copy = vec![0_u32; size.div_ceil(4)];
            ptr::copy_nonoverlapping(sid.cast::<u8>(), copy.as_mut_ptr().cast::<u8>(), size);
            Ok(Sid(copy))
        }
    }

    /// The SID of SYSTEM, the account of the system's own services.
    pub(super) fn system() -> io::Result<Sid> {
        well_known(WinLocalSystemSid)
    }

    /// The SID of the Administrators of the computer, `BUILTIN\Administrators`.
    pub(super) fn administrators() -> io::Result<Sid> {
        well_known(WinBuiltinAdministratorsSid)
    }

    /// The SID of a principal that every computer knows.
    fn well_known(kind: WELL_KNOWN_SID_TYPE) -> io::Result<Sid> {
        let mut size = SECURITY_MAX_SID_SIZE;
        let mut sid = vec![0_u32; (size as usize).div_ceil(4)];
        // SAFETY: the buffer holds `size` bytes, the most that any SID takes.
        let made = unsafe {
            CreateWellKnownSid(
                kind,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &raw mut size,
            )
        };
        if made == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Sid(sid))
    }

    /// The principals that may own `api.json` and change it: the user of this process, SYSTEM and
    /// the Administrators (the module doc, The readers).
    pub(super) fn own() -> io::Result<[Sid; 3]> {
        Ok([user()?, system()?, administrators()?])
    }

    /// Gives `make` the attributes of a file or a folder made for the user of this process alone
    /// (the module doc): its owner is that user, set as such since the token of an elevated process
    /// would make the Administrators the owner, and its protected DACL gives that user and SYSTEM
    /// every right, each ACE with the inheritance `flags`, and names no other principal.
    fn private<T>(flags: u32, make: impl FnOnce(&SECURITY_ATTRIBUTES) -> T) -> io::Result<T> {
        let user = user()?;
        let system = system()?;
        // An ACE is its header and its mask, and then its SID in the place of its last field.
        let ace = |sid: &Sid| size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid.length();
        let mut words = vec![0_u32; (size_of::<ACL>() + ace(&user) + ace(&system)).div_ceil(4)];
        let size = u32::try_from(words.len() * 4).map_err(io::Error::other)?;
        let acl = words.as_mut_ptr().cast::<ACL>();
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let described: PSECURITY_DESCRIPTOR = (&raw mut descriptor).cast();
        // SAFETY: the ACL is the buffer `words` of `size` bytes, aligned to four, enough for its
        // two ACEs; the SIDs are whole; and the descriptor, which points to the ACL and to the SID
        // of the user, is used while all three live, in this function.
        let made = unsafe {
            InitializeAcl(acl, size, ACL_REVISION) != 0
                && AddAccessAllowedAceEx(acl, ACL_REVISION, flags, FILE_ALL_ACCESS, user.as_psid())
                    != 0
                && AddAccessAllowedAceEx(
                    acl,
                    ACL_REVISION,
                    flags,
                    FILE_ALL_ACCESS,
                    system.as_psid(),
                ) != 0
                && InitializeSecurityDescriptor(described, SECURITY_DESCRIPTOR_REVISION) != 0
                && SetSecurityDescriptorOwner(described, user.as_psid(), 0) != 0
                && SetSecurityDescriptorDacl(described, 1, acl, 0) != 0
                && SetSecurityDescriptorControl(described, SE_DACL_PROTECTED, SE_DACL_PROTECTED)
                    != 0
        };
        if !made {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(io::Error::other)?,
            lpSecurityDescriptor: described,
            bInheritHandle: 0,
        };
        Ok(make(&attributes))
    }

    /// A path as Windows takes it, ending with a zero.
    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain([0]).collect()
    }

    /// Creates the file at `path`, which is not there, for writing, with a protected DACL that
    /// gives its owner, the user of this process, and SYSTEM every right and names no other
    /// principal.
    pub(super) fn created(path: &Path) -> io::Result<File> {
        let wide = wide(path);
        private(0, |attributes| {
            // SAFETY: the name ends with a zero, and the attributes and what they point to live
            // through the call.
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    attributes,
                    CREATE_NEW,
                    FILE_ATTRIBUTE_NORMAL,
                    ptr::null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the handle is a file that the call above opened and that nothing else owns.
            Ok(File::from(unsafe { OwnedHandle::from_raw_handle(handle) }))
        })?
    }

    /// Makes the folder at `path`, which is not there, with a protected DACL that gives its owner,
    /// the user of this process, and SYSTEM every right, hands both down to what is made in it, and
    /// names no other principal.
    pub(super) fn made(path: &Path) -> io::Result<()> {
        let wide = wide(path);
        private(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE, |attributes| {
            // SAFETY: the name ends with a zero, and the attributes and what they point to live
            // through the call.
            if unsafe { CreateDirectoryW(wide.as_ptr(), attributes) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })?
    }

    /// The rights that change what a file holds or who may: a write of its data, of its DACL and
    /// of its owner, and the generic rights that hold a write.
    const WRITES: u32 =
        FILE_WRITE_DATA | FILE_APPEND_DATA | WRITE_DAC | WRITE_OWNER | GENERIC_WRITE | GENERIC_ALL;

    /// Memory that a call of Windows allocated for its caller, freed when it drops.
    struct Local(*mut c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the call that allocated the memory hands it to its caller to free with
            // `LocalFree`, and nothing reads it after the drop.
            unsafe { LocalFree(self.0) };
        }
    }

    /// Judges the owner and the DACL of the open file `file` (the module doc, The readers).
    pub(super) fn judged(file: &File) -> io::Result<()> {
        let own = own()?;
        let mut owner: PSID = ptr::null_mut();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the handle is open, with the right to read its rights that a read brings; the
        // owner and the DACL point into the descriptor that the call allocates, which `Local`
        // frees once they are judged.
        let read = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &raw mut owner,
                ptr::null_mut(),
                &raw mut dacl,
                ptr::null_mut(),
                &raw mut descriptor,
            )
        };
        if read != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(read.cast_signed()));
        }
        let _descriptor = Local(descriptor);
        if owner.is_null() || !is_own(owner, &own) {
            return Err(NotOwn::Owner.into());
        }
        // A DACL that is null lets everyone do all.
        if dacl.is_null() || written(dacl, &own)? {
            return Err(NotOwn::Writable.into());
        }
        Ok(())
    }

    /// Whether `sid`, a whole SID, is one of `own`.
    pub(super) fn is_own(sid: PSID, own: &[Sid]) -> bool {
        // SAFETY: both SIDs are whole.
        own.iter()
            .any(|one| unsafe { EqualSid(sid, one.as_psid()) } != 0)
    }

    /// Whether an ACE of `dacl` that applies to its file lets a SID other than those of `own`
    /// change what the file holds or who may ([`WRITES`]). An ACE that denies is passed over, and
    /// an ACE of a type that the judge does not read, which the DACL of a file does not hold,
    /// counts as one that lets another write.
    fn written(dacl: *const ACL, own: &[Sid]) -> io::Result<bool> {
        let mut size = ACL_SIZE_INFORMATION::default();
        let length = u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?;
        // SAFETY: the DACL is whole, and the call writes its sizes into `size`, of `length` bytes.
        if unsafe { GetAclInformation(dacl, (&raw mut size).cast(), length, AclSizeInformation) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        for index in 0..size.AceCount {
            let mut ace: *mut c_void = ptr::null_mut();
            // SAFETY: the index is that of an ACE of the DACL, and the call points `ace` at it.
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: every ACE begins with its header.
            let header = unsafe { *ace.cast::<ACE_HEADER>() };
            if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                // It applies to what is made in a folder, and not to the file.
                continue;
            }
            match u32::from(header.AceType) {
                ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => {
                    let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                    // SAFETY: an ACE of these types is its header, its mask and its SID, whole.
                    let (mask, sid) = unsafe {
                        (
                            (*allowed).Mask,
                            (&raw mut (*allowed).SidStart).cast::<c_void>(),
                        )
                    };
                    if mask & WRITES != 0 && !is_own(sid, own) {
                        return Ok(true);
                    }
                }
                ACCESS_DENIED_ACE_TYPE
                | ACCESS_DENIED_OBJECT_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => {}
                _ => return Ok(true),
            }
        }
        Ok(false)
    }
}

/// What the tests of the crate need of the rights of a file: a file that others may change, a FIFO
/// on the systems that have file modes, and on Windows the DACL of a file or a folder.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;

    /// Lets others change the file at `path`, as an `api.json` that another user put into a home
    /// that they may write: on the systems that have file modes its group and others may write it,
    /// and on Windows the users of the computer, `BUILTIN\Users`.
    pub(crate) fn let_others_write(path: &Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666))
                .unwrap_or_else(|why| panic!("others may not write {}: {why}", path.display()));
        }
        #[cfg(windows)]
        acl::set_dacl(
            path,
            &format!("D:P(A;;FA;;;{})(A;;FA;;;SY)(A;;FW;;;BU)", acl::user_text()),
        );
    }

    /// The FIFOs of the tests.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "the call of the system that makes a FIFO, which the standard library does not give"
    )]
    pub(crate) mod fifo {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;
        use std::path::Path;

        /// Makes a FIFO at `path`, which its owner alone reads and writes.
        pub(crate) fn make(path: &Path) {
            let name = CString::new(path.as_os_str().as_bytes())
                .unwrap_or_else(|_| panic!("{} holds no zero byte", path.display()));
            // SAFETY: the name ends with a zero, and the call reads it alone.
            let made = unsafe { libc::mkfifo(name.as_ptr(), 0o600) };
            assert_eq!(
                made,
                0,
                "the FIFO {} is made: {}",
                path.display(),
                std::io::Error::last_os_error()
            );
        }
    }

    /// The rights of a file and of a folder on Windows, for the tests: the DACL that a file has, a
    /// DACL given to a file, and a folder whose rights let every user of the computer read.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the calls of Windows that read the DACL of a file, give a file a DACL, read a SID from its text and make a folder with rights of its own"
    )]
    pub(crate) mod acl {
        use std::os::windows::ffi::OsStrExt as _;
        use std::path::Path;
        use std::ptr;

        use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
        use windows_sys::Win32::Security::Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            ConvertStringSidToSidW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
        };
        use windows_sys::Win32::Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
            DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation,
            GetSecurityDescriptorControl, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
            SE_DACL_PROTECTED, SECURITY_ATTRIBUTES, SetFileSecurityW,
        };
        use windows_sys::Win32::Storage::FileSystem::CreateDirectoryW;
        use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;

        use super::super::rights;

        /// A path as Windows takes it, ending with a zero.
        fn wide(path: &Path) -> Vec<u16> {
            path.as_os_str().encode_wide().chain([0]).collect()
        }

        /// A text as Windows takes it, ending with a zero.
        fn wide_text(text: &str) -> Vec<u16> {
            text.encode_utf16().chain([0]).collect()
        }

        /// A SID as text, such as `S-1-5-32-545`.
        fn text(sid: PSID) -> String {
            let mut written = ptr::null_mut();
            // SAFETY: the SID is whole, and the call writes a text that it allocated, which is
            // read up to its zero and freed here.
            unsafe {
                if ConvertSidToStringSidW(sid, &raw mut written) == 0 {
                    return "a SID that does not read".to_owned();
                }
                let length = (0..).take_while(|at| *written.add(*at) != 0).count();
                let text = String::from_utf16_lossy(std::slice::from_raw_parts(written, length));
                LocalFree(written.cast());
                text
            }
        }

        /// The SID of the user of the test, as text.
        pub(crate) fn user_text() -> String {
            text(
                rights::user()
                    .expect("the SID of the user of the test")
                    .as_psid(),
            )
        }

        /// A SID read from its text, freed when it drops.
        pub(crate) struct TextSid(PSID);

        impl TextSid {
            /// The SID that `text` writes, such as `S-1-5-32-545`.
            pub(crate) fn new(text: &str) -> Self {
                let mut sid: PSID = ptr::null_mut();
                // SAFETY: the text ends with a zero, and the call writes a SID that it allocated,
                // which the drop frees.
                let read =
                    unsafe { ConvertStringSidToSidW(wide_text(text).as_ptr(), &raw mut sid) };
                assert!(
                    read != 0,
                    "the SID {text} reads: {}",
                    std::io::Error::last_os_error()
                );
                Self(sid)
            }

            /// The SID as the calls of Windows take it.
            pub(crate) fn as_psid(&self) -> PSID {
                self.0
            }
        }

        impl Drop for TextSid {
            fn drop(&mut self) {
                // SAFETY: the SID was allocated by `ConvertStringSidToSidW`, which hands it to its
                // caller to free with `LocalFree`.
                unsafe { LocalFree(self.0) };
            }
        }

        /// Makes `folder`, whose rights let the users of the computer, `BUILTIN\Users`, read it and
        /// what is made in it, as a home under `C:\` does, and let the user of the test do all.
        pub(crate) fn read_by_every_user(folder: &Path) {
            let rights = wide_text(&format!(
                "D:(A;OICI;FA;;;{})(A;OICI;GRGX;;;BU)",
                user_text()
            ));
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the text ends with a zero; the descriptor that the call allocates is freed
            // after the folder is made.
            let made = unsafe {
                if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    rights.as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                ) == 0
                {
                    false
                } else {
                    let attributes = SECURITY_ATTRIBUTES {
                        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>())
                            .expect("the size of the attributes is a number of 32 bits"),
                        lpSecurityDescriptor: descriptor,
                        bInheritHandle: 0,
                    };
                    let made = CreateDirectoryW(wide(folder).as_ptr(), &raw const attributes) != 0;
                    LocalFree(descriptor);
                    made
                }
            };
            assert!(
                made,
                "the folder that every user reads is not made: {}",
                std::io::Error::last_os_error()
            );
        }

        /// Gives the file at `path` the DACL that `sddl` writes, a security descriptor in the
        /// language of Windows that holds a DACL alone, such as `D:P(A;;FA;;;SY)`.
        pub(crate) fn set_dacl(path: &Path, sddl: &str) {
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the texts end with a zero; the descriptor that the call allocates is freed
            // after it is set.
            unsafe {
                let read = ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    wide_text(sddl).as_ptr(),
                    SDDL_REVISION_1,
                    &raw mut descriptor,
                    ptr::null_mut(),
                );
                assert!(
                    read != 0,
                    "the DACL {sddl} reads: {}",
                    std::io::Error::last_os_error()
                );
                let set =
                    SetFileSecurityW(wide(path).as_ptr(), DACL_SECURITY_INFORMATION, descriptor)
                        != 0;
                let why = std::io::Error::last_os_error();
                LocalFree(descriptor);
                assert!(set, "{} takes the DACL {sddl}: {why}", path.display());
            }
        }

        /// What the DACL of a file says.
        #[derive(Debug)]
        pub(crate) struct Dacl {
            /// Whether it is protected, so that it takes none of the rights that its folder hands
            /// down.
            pub(crate) protected: bool,
            /// Whether the owner of the file is the user of this process.
            pub(crate) owned_by_the_user: bool,
            /// Whether it grants the owner of the file a right.
            pub(crate) names_the_owner: bool,
            /// Whether it grants SYSTEM a right.
            pub(crate) names_system: bool,
            /// Every other principal that it names, as a SID in text, and every ACE of a type
            /// other than one that grants, by its type.
            pub(crate) others: Vec<String>,
            /// Every ACE that grants, in its order: its flags, its mask and its SID in text.
            pub(crate) aces: Vec<(u8, u32, String)>,
        }

        /// What the DACL of the file at `path` says.
        pub(crate) fn dacl_of(path: &Path) -> Dacl {
            let user = rights::user().expect("the SID of the user of the test");
            let system = rights::system().expect("the SID of SYSTEM");
            let mut owner: PSID = ptr::null_mut();
            let mut dacl: *mut ACL = ptr::null_mut();
            let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
            // SAFETY: the name ends with a zero; the owner and the DACL point into the descriptor,
            // which the call allocates and which is freed after they are read.
            unsafe {
                let read = GetNamedSecurityInfoW(
                    wide(path).as_ptr(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                    &raw mut owner,
                    ptr::null_mut(),
                    &raw mut dacl,
                    ptr::null_mut(),
                    &raw mut descriptor,
                );
                assert_eq!(read, ERROR_SUCCESS, "the rights of {} read", path.display());
                assert!(
                    !dacl.is_null(),
                    "the file has a DACL: one that is null lets everyone in"
                );
                let (mut control, mut revision) = (0_u16, 0_u32);
                let protected =
                    GetSecurityDescriptorControl(descriptor, &raw mut control, &raw mut revision)
                        != 0
                        && control & SE_DACL_PROTECTED != 0;
                let owned_by_the_user = EqualSid(owner, user.as_psid()) != 0;
                let mut size = ACL_SIZE_INFORMATION::default();
                let sized = GetAclInformation(
                    dacl,
                    (&raw mut size).cast(),
                    u32::try_from(size_of::<ACL_SIZE_INFORMATION>())
                        .expect("the size of the information is a number of 32 bits"),
                    AclSizeInformation,
                );
                assert!(sized != 0, "the size of the DACL reads");
                let (mut names_the_owner, mut names_system) = (false, false);
                let mut others = Vec::new();
                let mut aces = Vec::new();
                for index in 0..size.AceCount {
                    let mut ace = ptr::null_mut();
                    assert!(
                        GetAce(dacl, index, &raw mut ace) != 0,
                        "the ACE {index} reads"
                    );
                    let header = *ace.cast::<ACE_HEADER>();
                    if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE {
                        others.push(format!("an ACE of the type {}", header.AceType));
                        continue;
                    }
                    let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                    let sid: PSID = (&raw mut (*allowed).SidStart).cast();
                    let is_owner = EqualSid(sid, owner) != 0;
                    let is_system = EqualSid(sid, system.as_psid()) != 0;
                    names_the_owner |= is_owner;
                    names_system |= is_system;
                    if !is_owner && !is_system {
                        others.push(text(sid));
                    }
                    aces.push((header.AceFlags, (*allowed).Mask, text(sid)));
                }
                LocalFree(descriptor);
                Dacl {
                    protected,
                    owned_by_the_user,
                    names_the_owner,
                    names_system,
                    others,
                    aces,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::sync::mpsc;
    #[cfg(unix)]
    use std::time::Duration;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::Token;
    use hive_api::contract::proof::ProofKey;
    use hive_testkit::runner::home::Home;

    #[cfg(windows)]
    use super::testing::acl;
    use super::*;

    /// The file of a test.
    fn api_file() -> ApiFile {
        ApiFile {
            api: MAJOR,
            port: 47_123,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([8; 32]),
        }
    }

    /// What a reader makes of `api.json` of `home`: the file, or why it is not the user's own. Any
    /// other error fails the test.
    fn taken(home: &Path) -> Result<ApiFile, NotOwn> {
        read_api_file(home).map_err(|error| {
            NotOwn::of(&error).unwrap_or_else(|| {
                panic!(
                    "api.json of {} does not read, for no want of its owner or its rights: {error}",
                    home.display()
                )
            })
        })
    }

    /// The wait of a test for a reader, a channel timeout: far past what a read takes.
    #[cfg(unix)]
    const WAIT: Duration = Duration::from_secs(30);

    /// The SID of SYSTEM, of the users of the computer, `BUILTIN\Users`, and of its Administrators,
    /// as text.
    #[cfg(windows)]
    const SYSTEM: &str = "S-1-5-18";
    #[cfg(windows)]
    const USERS: &str = "S-1-5-32-545";
    #[cfg(windows)]
    const ADMINISTRATORS: &str = "S-1-5-32-544";

    #[test]
    fn the_home_is_the_variable_or_dot_hive() {
        let user = Path::new("users").join("someone");
        let named = Path::new("elsewhere").join("hive");
        assert_eq!(
            home(Some(named.clone().into_os_string()), Some(user.clone())),
            Some(named),
            "the variable names the home"
        );
        assert_eq!(
            home(None, Some(user.clone())),
            Some(user.join(".hive")),
            "without the variable, the home is .hive in the home folder of the user"
        );
        assert_eq!(
            home(Some(OsString::new()), Some(user.clone())),
            Some(user.join(".hive")),
            "an empty variable names no home"
        );
        assert_eq!(home(None, None), None, "with neither there is no home");
    }

    #[test]
    fn api_json_is_moved_into_place_whole_and_removed_once() {
        let test = Home::new("home").expect("a folder of the test");
        let home = test.folder().join("hive");
        let file = api_file();
        write_api_file(&home, &file).expect("api.json is written, and its home made");
        assert_eq!(read_api_file(&home).expect("api.json reads"), file);
        assert!(
            !home.join(format!("{API_FILE}.new")).exists(),
            "the file written beside its place is moved onto it"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(home.join(API_FILE))
                .expect("api.json is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "only its owner reads api.json");
        }
        remove_api_file(&home).expect("api.json is removed");
        assert!(!home.join(API_FILE).exists());
        remove_api_file(&home).expect("a file that is gone already is no error");
    }

    #[test]
    fn a_file_left_beside_api_json_is_made_anew() {
        let test = Home::new("left").expect("a folder of the test");
        let home = test.folder().join("hive");
        fs::create_dir_all(&home).expect("the home is made");
        let beside = home.join(format!("{API_FILE}.new"));
        fs::write(&beside, "left by an earlier start").expect("a file is left beside");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&beside, fs::Permissions::from_mode(0o644))
                .expect("the file left beside lets every user read");
        }
        write_api_file(&home, &api_file())
            .expect("api.json is written over a file left beside it, which goes first");
        assert_eq!(
            read_api_file(&home).expect("api.json reads"),
            api_file(),
            "api.json holds what was written, and nothing that was left"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(home.join(API_FILE))
                .expect("api.json is there")
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o600,
                "api.json takes no rights of a file left beside it: that file is removed, and the file beside is created anew"
            );
        }
        #[cfg(windows)]
        {
            let dacl = acl::dacl_of(&home.join(API_FILE));
            assert!(
                dacl.protected && dacl.others.is_empty(),
                "api.json takes no rights of a file left beside it, whose DACL its folder handed down: that file is removed, and the file beside is created anew with a protected DACL: {dacl:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_api_json_names_its_owner_and_system_alone_wherever_the_home_lies() {
        let test = Home::new("rights").expect("a folder of the test");
        // The home of the review: a folder that every user of the computer reads, as a home under
        // C:\ does.
        let home = test.folder().join("shared");
        acl::read_by_every_user(&home);
        write_api_file(&home, &api_file()).expect("api.json is written");
        let dacl = acl::dacl_of(&home.join(API_FILE));
        assert!(
            dacl.others.is_empty(),
            "the DACL of api.json names principals beside its owner and SYSTEM, who read the token and pass the door as the person: {:?}. The file beside it is created with a protected DACL of its own (rights::created in daemon/home.rs)",
            dacl.others
        );
        assert!(
            dacl.protected,
            "the DACL of api.json is not protected, so it takes the rights that its folder hands down: {dacl:?}"
        );
        assert!(
            dacl.owned_by_the_user && dacl.names_the_owner && dacl.names_system,
            "api.json is owned by the user of the daemon, and its DACL names that owner and SYSTEM: {dacl:?}"
        );
        assert_eq!(
            read_api_file(&home).expect("its owner reads api.json"),
            api_file(),
            "api.json holds what was written"
        );
    }

    #[test]
    fn the_home_that_hive_makes_is_for_its_user_alone() {
        let test = Home::new("private").expect("a folder of the test");
        // The folder above the home is missing too, and is made as the system makes a folder.
        let home = test.folder().join("above").join("hive");
        write_api_file(&home, &api_file()).expect("api.json is written, and its home made");
        assert_eq!(
            taken(&home),
            Ok(api_file()),
            "the api.json that the daemon writes is the user's own"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&home)
                .expect("the home is there")
                .permissions()
                .mode();
            assert_eq!(
                mode & 0o777,
                0o700,
                "the home that Hive makes is for its user alone (make_home in daemon/home.rs)"
            );
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::Security::{CONTAINER_INHERIT_ACE, OBJECT_INHERIT_ACE};
            use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
            let user = acl::user_text();
            let dacl = acl::dacl_of(&home);
            assert!(
                dacl.protected && dacl.owned_by_the_user,
                "the home that Hive makes is owned by its user, and takes none of the rights that its folder hands down (make_home in daemon/home.rs): {dacl:?}"
            );
            let handed_down = u8::try_from(OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)
                .expect("the flags of an ACE are a byte");
            assert_eq!(
                dacl.aces,
                [
                    (handed_down, FILE_ALL_ACCESS, user.clone()),
                    (handed_down, FILE_ALL_ACCESS, SYSTEM.to_owned()),
                ],
                "the DACL of the home gives its user and SYSTEM every right, hands both down to what is made in it, and names no other principal: {dacl:?}"
            );
            let made = home.join("made");
            fs::write(&made, "made in the home").expect("a file is made in the home");
            let made = acl::dacl_of(&made);
            let sids: Vec<&str> = made.aces.iter().map(|(_, _, sid)| sid.as_str()).collect();
            assert_eq!(
                sids,
                [user.as_str(), SYSTEM],
                "a file made in the home takes the rights of the home alone: {made:?}"
            );
        }
    }

    #[test]
    fn a_home_that_exists_keeps_its_rights() {
        let test = Home::new("kept").expect("a folder of the test");
        let home = test.folder().join("hive");
        #[cfg(windows)]
        acl::read_by_every_user(&home);
        #[cfg(not(windows))]
        fs::create_dir(&home).expect("the home is made");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&home, fs::Permissions::from_mode(0o755))
                .expect("every user reads the home");
        }
        write_api_file(&home, &api_file()).expect("api.json is written into a home that exists");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&home)
                .expect("the home is there")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755, "a home that exists keeps its rights");
        }
        #[cfg(windows)]
        {
            let dacl = acl::dacl_of(&home);
            assert!(
                dacl.aces.iter().any(|(_, _, sid)| sid == USERS),
                "a home that exists keeps its rights, which let every user read it: {dacl:?}"
            );
        }
        assert_eq!(
            taken(&home),
            Ok(api_file()),
            "the api.json that the daemon writes into a home that every user reads is the user's own"
        );
    }

    #[test]
    fn an_api_json_over_the_bound_is_refused() {
        let test = Home::new("large").expect("a folder of the test");
        for (over, judged) in [(0, Ok(api_file())), (1, Err(NotOwn::TooLarge))] {
            let home = test.folder().join(format!("over-{over}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            let path = home.join(API_FILE);
            let length = usize::try_from(fs::metadata(&path).expect("api.json is there").len())
                .expect("api.json is small");
            // Spaces after the JSON, which it reads the same.
            let padding = vec![b' '; API_FILE_MOST + over - length];
            fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .and_then(|mut file| io::Write::write_all(&mut file, &padding))
                .expect("its owner adds to api.json");
            assert_eq!(
                taken(&home),
                judged,
                "an api.json of {} bytes, the bound of a reader being API_FILE_MOST, {API_FILE_MOST}",
                API_FILE_MOST + over
            );
        }
    }

    #[test]
    fn the_judge_of_an_owner_refuses_another_user() {
        #[cfg(unix)]
        {
            let user = 1000;
            assert!(is_own(user, user), "a file of the user is the user's own");
            assert!(is_own(0, user), "a file of root is the user's own");
            assert!(
                !is_own(user + 1, user),
                "a file of another user is not the user's own"
            );
            assert!(
                !is_own(user, 0),
                "a file of another user is not root's own either"
            );
        }
        #[cfg(windows)]
        {
            let own = rights::own().expect("the principals that may own api.json");
            for (case, sid) in [
                (
                    "the user",
                    rights::user().expect("the SID of the user of the test"),
                ),
                ("SYSTEM", rights::system().expect("the SID of SYSTEM")),
                (
                    "the Administrators",
                    rights::administrators().expect("the SID of the Administrators"),
                ),
            ] {
                assert!(
                    rights::is_own(sid.as_psid(), &own),
                    "a file whose owner is {case} is the user's own"
                );
            }
            for (case, sid) in [
                (
                    "another user",
                    "S-1-5-21-1111111111-2222222222-3333333333-1001",
                ),
                ("the users of the computer", USERS),
            ] {
                let sid = acl::TextSid::new(sid);
                assert!(
                    !rights::is_own(sid.as_psid(), &own),
                    "a file whose owner is {case} is not the user's own"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_an_api_json_that_its_group_or_others_may_write_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let test = Home::new("modes").expect("a folder of the test");
        for (mode, judged) in [
            (0o620, Err(NotOwn::Writable)),
            (0o602, Err(NotOwn::Writable)),
            (0o666, Err(NotOwn::Writable)),
            (0o644, Ok(api_file())),
            (0o600, Ok(api_file())),
            (0o400, Ok(api_file())),
        ] {
            let home = test.folder().join(format!("{mode:o}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            fs::set_permissions(home.join(API_FILE), fs::Permissions::from_mode(mode))
                .expect("api.json takes the mode of the case");
            assert_eq!(
                taken(&home),
                judged,
                "an api.json of the mode {mode:o}: one that its group or others may write is not the user's own (the module doc, The readers)"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_a_link_or_a_fifo_named_api_json_is_refused_without_a_wait() {
        use std::os::unix::fs::OpenOptionsExt as _;
        let test = Home::new("special").expect("a folder of the test");
        let real = test.folder().join("real");
        write_api_file(&real, &api_file()).expect("api.json is written");
        let linked = test.folder().join("linked");
        fs::create_dir(&linked).expect("a home is made");
        std::os::unix::fs::symlink(real.join(API_FILE), linked.join(API_FILE))
            .expect("a link to the daemon's own api.json is made");
        assert_eq!(
            taken(&linked),
            Err(NotOwn::Link),
            "a link named api.json is not followed, even to the daemon's own file (the module doc, The readers)"
        );
        let piped = test.folder().join("piped");
        fs::create_dir(&piped).expect("a home is made");
        let fifo = piped.join(API_FILE);
        super::testing::fifo::make(&fifo);
        let (judged, came) = mpsc::channel();
        std::thread::spawn(move || {
            let read = read_api_file(&piped);
            let _ = judged.send(read.map_err(|error| (NotOwn::of(&error), error.to_string())));
        });
        let judged = match came.recv_timeout(WAIT) {
            Ok(judged) => judged,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // A writer lets the reader that waits go.
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&fifo);
                panic!(
                    "the reader still waits {WAIT:?} on a FIFO named api.json: it opens the file without waiting on it, and refuses what is no plain file (the module doc, The readers)"
                )
            }
            Err(why) => panic!("the reader of a FIFO named api.json ended without a word: {why}"),
        };
        assert!(
            matches!(judged, Err((Some(NotOwn::NotAFile), _))),
            "a FIFO named api.json is no plain file: {judged:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_an_api_json_whose_dacl_lets_others_change_it_is_refused() {
        let test = Home::new("dacls").expect("a folder of the test");
        let own = format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text());
        for (at, (case, dacl, judged)) in [
            (
                "the users of the computer may write it",
                format!("{own}(A;;FW;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may add to it",
                format!("{own}(A;;0x4;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may change its DACL",
                format!("{own}(A;;WD;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may change its owner",
                format!("{own}(A;;WO;;;BU)"),
                Err(NotOwn::Writable),
            ),
            (
                "everyone may do all",
                format!("{own}(A;;GA;;;WD)"),
                Err(NotOwn::Writable),
            ),
            (
                "its DACL is null, which lets everyone do all",
                "D:NO_ACCESS_CONTROL".to_owned(),
                Err(NotOwn::Writable),
            ),
            (
                "the users of the computer may read it",
                format!("{own}(A;;FR;;;BU)"),
                Ok(api_file()),
            ),
            (
                "the Administrators may do all",
                format!("{own}(A;;FA;;;{ADMINISTRATORS})"),
                Ok(api_file()),
            ),
            (
                "the users of the computer are denied a write",
                format!("{own}(D;;FW;;;BU)"),
                Ok(api_file()),
            ),
            (
                "a write of the users of the computer applies to what a folder makes alone",
                format!("{own}(A;OIIO;FW;;;BU)"),
                Ok(api_file()),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let home = test.folder().join(format!("case-{at}"));
            write_api_file(&home, &api_file()).expect("api.json is written");
            acl::set_dacl(&home.join(API_FILE), &dacl);
            assert_eq!(
                taken(&home),
                judged,
                "{case} ({dacl}): an api.json whose DACL lets a principal other than its user, SYSTEM and the Administrators change it is not the user's own (the module doc, The readers)"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_link_named_api_json_is_refused_where_the_test_may_make_one() {
        let test = Home::new("linked").expect("a folder of the test");
        let real = test.folder().join("real");
        write_api_file(&real, &api_file()).expect("api.json is written");
        let linked = test.folder().join("linked");
        fs::create_dir(&linked).expect("a home is made");
        // Windows makes a link for a user who holds the right to, or in its mode for developers.
        if std::os::windows::fs::symlink_file(real.join(API_FILE), linked.join(API_FILE)).is_ok() {
            assert_eq!(
                taken(&linked),
                Err(NotOwn::Link),
                "a link named api.json is not followed, even to the daemon's own file (the module doc, The readers)"
            );
        }
    }
}
