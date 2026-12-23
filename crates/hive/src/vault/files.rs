//! The files of the vault, as the home writes the files that hold a secret (`daemon/home.rs`):
//! each folder made for its user alone, and each file written whole beside its place, readable by
//! its owner alone, synced, and moved onto its place.
//!
//! - **Folders.** Made as the home is made: mode `0700`, and on Windows a protected DACL that
//!   gives the user and SYSTEM every right and names no other principal.
//! - **Writes.** A file is created beside its place under a name that no other write takes,
//!   `<name>.<process>-<count>.new`, as the home creates the file beside `api.json`: mode `0600`,
//!   and on Windows a protected DACL that names the owner and SYSTEM alone, so that it takes none
//!   of the rights that a folder hands down. It is synced and moved onto its place, and on the
//!   systems that have file modes its folder is synced after the move. A file that is created and
//!   never replaces one is linked onto its place, which fails where a file is there.
//! - **Reads.** A file is opened without following a link and without waiting on it, and read
//!   only where it is a plain file that the user owns and that no other user may change or read,
//!   as the vault asks ([`hive_vault::folder::Files::read`]): `key.txt` holds the key of every
//!   value of the encrypted file, and a file under `files` a value under that key (decision
//!   T179). On the systems that have file modes no bit of its group or of others may be set, and
//!   on macOS, where an access list beside the mode may let others into a file of mode `0600`, no
//!   entry of that list may allow a read of its data, a write to it, or a change of its rights or
//!   its owner. On Windows no ACE of its DACL that applies
//!   to the file may let a SID other than its owner, the user of this process and SYSTEM read its
//!   data, which is judged before it is opened to read; the read then takes the judgement of the
//!   home's readers (`daemon/home.rs`, The readers), which refuses a file whose rights let another
//!   user change it. Every file that the vault writes names its owner and SYSTEM alone. A file
//!   refused so is `PermissionDenied`, with words that name the file and how to make it its
//!   owner's alone, which keep the user's own access, and nothing of what it holds. The command
//!   in them holds the path so that the shell runs nothing in it (`setup/shell.rs`), and where no
//!   line can hold it the words name no command.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use hive_vault::folder::Files;

use crate::cli::out::text::printable;
use crate::daemon::home::{create_own, make_own_folder};
use crate::setup::shell::quoted;

/// The most bytes of one file of the vault that a read takes: far over the book and the prints of
/// thousands of handles.
pub const FILE_MOST: usize = 16 * 1024 * 1024;

/// The files of the vault in the home.
#[derive(Clone, Copy, Debug, Default)]
pub struct HomeFiles;

impl Files for HomeFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        make_own_folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = beside(path);
        written(&beside, bytes)?;
        if let Err(error) = fs::rename(&beside, path) {
            let _ = fs::remove_file(&beside);
            return Err(error);
        }
        synced(path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = beside(path);
        written(&beside, bytes)?;
        // A link is made only where no file is, so a file that another writer put there first is
        // kept.
        let linked = fs::hard_link(&beside, path);
        let removed = fs::remove_file(&beside);
        linked?;
        removed?;
        synced(path)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        read_private(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.push(entry.path());
            }
        }
        Ok(files)
    }
}

/// The path beside `path` that one write takes, which no other write of this process or of
/// another takes while it lasts. No name of a file of the vault holds a dot and a dash before
/// `.new`, so it is the name of no other file.
fn beside(path: &Path) -> PathBuf {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let mut beside = path.as_os_str().to_owned();
    beside.push(format!(
        ".{}-{}.new",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    PathBuf::from(beside)
}

/// Writes `bytes` to a new file at `path`, readable by its owner alone, and syncs it. A file that
/// does not write whole is removed.
fn written(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = create_own(path)?;
    let done = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if done.is_err() {
        let _ = fs::remove_file(path);
    }
    done
}

/// Syncs the folder of `path`, so that a file moved into it stays there after a crash. Windows,
/// whose file system writes the move in its journal, has no such call for a folder.
fn synced(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        fs::File::open(folder)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// The path in the words of a refusal, with no sign that moves the text of a terminal.
fn shown(path: &Path) -> String {
    printable(&path.display().to_string()).into_owned()
}

/// What the words of a refusal say to do about the file at `path`: the command that `command` gives
/// for the path as one word of a line, or that it is done by hand where no line can hold the path.
fn make_its_owners_alone(path: &Path, command: impl FnOnce(&str) -> String) -> String {
    quoted(path).map_or_else(
        || {
            "make it its owner's alone by hand, as its path holds a sign that no command holds \
             safely"
                .to_owned()
        },
        |path| {
            format!(
                "make it its owner's alone, as{} with {}",
                path.shell_named(),
                command(&path.word)
            )
        },
    )
}

/// Reads a file of the vault where it is the user's own and private (the module doc, Reads).
#[cfg(unix)]
fn read_private(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read as _;
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};

    let opened = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path);
    // Linux and macOS refuse to open a link under O_NOFOLLOW with ELOOP, the BSDs with EMLINK.
    let file = match opened {
        Err(error) if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::EMLINK)) => {
            return Err(refused(format!(
                "{}, a file of the vault, is a link",
                path.display()
            )));
        }
        opened => opened?,
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(refused(format!(
            "{}, a file of the vault, is no plain file",
            shown(path)
        )));
    }
    if metadata.uid() != user::effective() {
        return Err(refused(format!(
            "another user owns {}, a file of the vault: the vault reads only its user's own files",
            shown(path)
        )));
    }
    if metadata.mode() & 0o077 != 0 {
        return Err(refused(format!(
            "another user may read or change {}, a file of the vault, as its mode is {:o}: {}",
            shown(path),
            metadata.mode() & 0o777,
            make_its_owners_alone(path, |path| format!("chmod 600 {path}"))
        )));
    }
    #[cfg(target_os = "macos")]
    if access_list::lets_in(&file)? {
        return Err(refused(format!(
            "another user may read or change {}, a file of the vault, as an entry of its access \
             list allows it: {}",
            shown(path),
            make_its_owners_alone(path, |path| format!("chmod -N {path}"))
        )));
    }
    let mut bytes = Vec::new();
    file.take(FILE_MOST as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > FILE_MOST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a file of the vault is larger than any it writes",
        ));
    }
    Ok(bytes)
}

/// Reads a file of the vault where it is the user's own and private (the module doc, Reads). A
/// file that others may read, or that the home's readers refuse, is `PermissionDenied`, as the
/// vault asks.
#[cfg(not(unix))]
fn read_private(path: &Path) -> io::Result<Vec<u8>> {
    use crate::daemon::home::NotOwn;
    #[cfg(windows)]
    if let Some(readers) = rights::readers(path)? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            readers.refusal(path),
        ));
    }
    crate::daemon::home::read_own(path, FILE_MOST).map_err(|error| match NotOwn::of(&error) {
        Some(why) => io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}, a file of the vault, is refused: {why}", shown(path)),
        ),
        None => error,
    })
}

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

/// The access list of a file on macOS, which may let others read or change a file whatever its
/// mode.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "the calls of macOS that read the access list of an open file, which neither the standard library nor libc gives"
)]
mod access_list {
    use std::ffi::{c_int, c_void};
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd as _;

    /// `ACL_TYPE_EXTENDED` of `<sys/acl.h>`, the access list of macOS.
    const EXTENDED: c_int = 0x100;
    /// `ACL_FIRST_ENTRY`, which asks for the first entry of a list.
    const FIRST: c_int = 0;
    /// `ACL_NEXT_ENTRY`, which asks for the entry after the one asked for last.
    const NEXT: c_int = -1;
    /// `ACL_EXTENDED_ALLOW`, the tag of an entry that allows.
    const ALLOW: c_int = 1;
    /// The rights that let another into a file of the vault: to read what it holds
    /// (`ACL_READ_DATA`), to change it (`ACL_WRITE_DATA`, `ACL_APPEND_DATA`), to take it away
    /// (`ACL_DELETE`), and to give itself those rights (`ACL_WRITE_SECURITY`,
    /// `ACL_CHANGE_OWNER`).
    const LETS_IN: [c_int; 6] = [1 << 1, 1 << 2, 1 << 5, 1 << 4, 1 << 12, 1 << 13];

    unsafe extern "C" {
        fn acl_get_fd_np(fd: c_int, kind: c_int) -> *mut c_void;
        fn acl_get_entry(acl: *mut c_void, entry_id: c_int, entry: *mut *mut c_void) -> c_int;
        fn acl_get_tag_type(entry: *mut c_void, tag: *mut c_int) -> c_int;
        fn acl_get_permset(entry: *mut c_void, permset: *mut *mut c_void) -> c_int;
        fn acl_get_perm_np(permset: *mut c_void, perm: c_int) -> c_int;
        fn acl_free(object: *mut c_void) -> c_int;
    }

    /// An access list that the system allocated, freed at its drop.
    struct Acl(*mut c_void);

    impl Drop for Acl {
        fn drop(&mut self) {
            // SAFETY: the list was allocated by `acl_get_fd_np`, which hands it to its caller to
            // free with `acl_free`.
            unsafe { acl_free(self.0) };
        }
    }

    /// Whether an entry of the access list of `file` allows a right of [`LETS_IN`], to anyone. An
    /// entry that denies is passed over. An entry for the owner alone counts as well, since the
    /// list names its principal by an id that is not the owner's number, and the mode already
    /// gives the owner the read and the write.
    pub(super) fn lets_in(file: &File) -> io::Result<bool> {
        // SAFETY: the descriptor is open while `file` lives.
        let acl = unsafe { acl_get_fd_np(file.as_raw_fd(), EXTENDED) };
        if acl.is_null() {
            let error = io::Error::last_os_error();
            // A file without an access list, or on a file system that keeps none.
            return match error.raw_os_error() {
                Some(libc::ENOENT | libc::ENOTSUP | libc::EOPNOTSUPP) => Ok(false),
                _ => Err(error),
            };
        }
        let acl = Acl(acl);
        let mut which = FIRST;
        loop {
            let mut entry: *mut c_void = std::ptr::null_mut();
            // SAFETY: the list is whole, and the call points `entry` at one of its entries, which
            // lives as long as the list.
            if unsafe { acl_get_entry(acl.0, which, &raw mut entry) } != 0 {
                let error = io::Error::last_os_error();
                // Past the last entry the call answers EINVAL. Any other error leaves entries
                // unread, so the file is not judged.
                return match error.raw_os_error() {
                    Some(libc::EINVAL) => Ok(false),
                    _ => Err(error),
                };
            }
            which = NEXT;
            let mut tag: c_int = 0;
            // SAFETY: the entry is one of the list, and the call writes its tag into `tag`.
            if unsafe { acl_get_tag_type(entry, &raw mut tag) } != 0 {
                return Err(io::Error::last_os_error());
            }
            if tag != ALLOW {
                continue;
            }
            let mut permset: *mut c_void = std::ptr::null_mut();
            // SAFETY: the entry is one of the list, and the call points `permset` at its rights,
            // which live as long as the list.
            if unsafe { acl_get_permset(entry, &raw mut permset) } != 0 {
                return Err(io::Error::last_os_error());
            }
            for right in LETS_IN {
                // SAFETY: the rights are those of an entry of the list.
                match unsafe { acl_get_perm_np(permset, right) } {
                    0 => {}
                    1 => return Ok(true),
                    _ => return Err(io::Error::last_os_error()),
                }
            }
        }
    }
}

/// The refusal of a file of the vault that is not the user's own and private.
#[cfg(unix)]
fn refused(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, why)
}

/// Who may read a file of the vault on Windows, by its DACL (the module doc, Reads).
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read the owner and the DACL of a file, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use super::{make_its_owners_alone, shown};
    use windows_sys::Win32::Foundation::{
        ERROR_SUCCESS, GENERIC_ALL, GENERIC_READ, HANDLE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
        DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetTokenInformation,
        INHERIT_ONLY_ACE, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_READ_DATA;
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE, ACCESS_DENIED_ACE_TYPE,
        ACCESS_DENIED_CALLBACK_ACE_TYPE, ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE,
        ACCESS_DENIED_OBJECT_ACE_TYPE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// The rights that read what a file holds.
    const READS: u32 = FILE_READ_DATA | GENERIC_READ | GENERIC_ALL;

    /// The SID of SYSTEM, the account of the system's own services, as text.
    const SYSTEM: &str = "S-1-5-18";

    /// Those besides the owner of a file, the user of this process and SYSTEM whose ACEs let them
    /// read it.
    pub(super) struct Readers {
        /// The SID of the owner, as text.
        pub(super) owner: String,
        /// The SID of the user of this process, as text, who is the owner of every file that the
        /// vault writes. A file put into the vault by hand from an elevated process has the
        /// Administrators for its owner, and the user's own ACE then makes the user no other
        /// reader.
        pub(super) user: String,
        /// The SIDs of the others, as text, or `None` where the file has no DACL, which lets
        /// everyone read it.
        pub(super) others: Option<Vec<String>>,
    }

    impl Readers {
        /// The words of the refusal of the file at `path`: who may read it, and the command
        /// that makes it its owner's alone. The command grants the owner, the user of this
        /// process and SYSTEM, so that it never takes the user's own access away, also where it
        /// takes away the ACEs that the folder hands down. They hold nothing of what the file
        /// holds.
        pub(super) fn refusal(&self, path: &Path) -> String {
            let (who, removed) = match &self.others {
                None => (
                    "everyone, as it has no access list".to_owned(),
                    String::new(),
                ),
                Some(others) => {
                    let removed: Vec<String> = others
                        .iter()
                        .filter(|sid| sid.starts_with("S-"))
                        .map(|sid| format!("*{sid}"))
                        .collect();
                    (
                        others.join(", "),
                        format!(" /remove:g {}", removed.join(" ")),
                    )
                }
            };
            let user = if self.user == self.owner {
                String::new()
            } else {
                format!(" *{}:F", self.user)
            };
            format!(
                "{} may be read by {who} besides its owner and SYSTEM, and the vault reads no \
                 file that another may read: {}",
                shown(path),
                make_its_owners_alone(path, |path| format!(
                    "icacls {path} /inheritance:r /grant:r *{}:F{user} *{SYSTEM}:F{removed}",
                    self.owner
                ))
            )
        }
    }

    /// Whether `reader`, a SID as text that an ACE lets read, is another than the owner `owner`,
    /// the user of this process `user` and SYSTEM.
    pub(super) fn is_another(reader: &str, owner: &str, user: &str) -> bool {
        reader != owner && reader != user && reader != SYSTEM
    }

    /// The SID of the user of this process, as text.
    fn user() -> io::Result<String> {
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
        // buffer while it lives.
        text(unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid })
    }

    /// A descriptor that the system allocated, freed at its drop.
    struct Local(PSECURITY_DESCRIPTOR);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the descriptor was allocated by `GetNamedSecurityInfoW`, which hands it to
            // its caller to free with `LocalFree`.
            unsafe { LocalFree(self.0) };
        }
    }

    /// The SID `sid` as text, such as `S-1-1-0`.
    fn text(sid: PSID) -> io::Result<String> {
        let mut written = ptr::null_mut();
        // SAFETY: the SID is whole, and the call writes a text that it allocated, which is read
        // up to its zero and freed here.
        unsafe {
            if ConvertSidToStringSidW(sid, &raw mut written) == 0 {
                return Err(io::Error::last_os_error());
            }
            let length = (0..).take_while(|at| *written.add(*at) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(written, length));
            LocalFree(written.cast());
            Ok(text)
        }
    }

    /// Those besides its owner and SYSTEM who may read the file at `path`, or `None` where no
    /// one may. An ACE that denies is passed over, an ACE that applies only to what is made in a
    /// folder as well, and an ACE of a type that this judge does not read, which the DACL of a
    /// file does not hold, counts as one that lets read. A file that is missing is `NotFound`.
    pub(super) fn readers(path: &Path) -> io::Result<Option<Readers>> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut owner: PSID = ptr::null_mut();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the path ends with a zero; the owner and the DACL point into the descriptor
        // that the call allocates, which `Local` frees once they are judged.
        let read = unsafe {
            GetNamedSecurityInfoW(
                wide.as_ptr(),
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
        if owner.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{}, a file of the vault, names no owner", shown(path)),
            ));
        }
        let owner = text(owner)?;
        let user = user()?;
        if dacl.is_null() {
            return Ok(Some(Readers {
                owner,
                user,
                others: None,
            }));
        }
        let mut size = ACL_SIZE_INFORMATION::default();
        let length = u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?;
        // SAFETY: the DACL is whole, and the call writes its sizes into `size`, of `length` bytes.
        if unsafe { GetAclInformation(dacl, (&raw mut size).cast(), length, AclSizeInformation) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut others = Vec::new();
        for index in 0..size.AceCount {
            let mut ace: *mut c_void = ptr::null_mut();
            // SAFETY: the index is that of an ACE of the DACL, and the call points `ace` at it.
            if unsafe { GetAce(dacl, index, &raw mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: every ACE begins with its header.
            let header = unsafe { *ace.cast::<ACE_HEADER>() };
            if u32::from(header.AceFlags) & INHERIT_ONLY_ACE != 0 {
                continue;
            }
            let reader = match u32::from(header.AceType) {
                ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => {
                    let allowed = ace.cast::<ACCESS_ALLOWED_ACE>();
                    // SAFETY: an ACE of these types is its header, its mask and its SID, whole.
                    let (mask, sid) = unsafe {
                        (
                            (*allowed).Mask,
                            (&raw mut (*allowed).SidStart).cast::<c_void>(),
                        )
                    };
                    if mask & READS == 0 {
                        continue;
                    }
                    text(sid)?
                }
                ACCESS_DENIED_ACE_TYPE
                | ACCESS_DENIED_OBJECT_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => continue,
                kind => format!("an ACE of the type {kind}, which the vault does not read"),
            };
            if is_another(&reader, &owner, &user) && !others.contains(&reader) {
                others.push(reader);
            }
        }
        Ok((!others.is_empty()).then_some(Readers {
            owner,
            user,
            others: Some(others),
        }))
    }

    /// A file whose owner is the Administrators, as one put into the vault by hand from an
    /// elevated process: the ACE of the user of this process makes the user no other reader, and
    /// the words of a refusal grant the owner, the user and SYSTEM and take away the others alone.
    #[cfg(test)]
    #[test]
    fn the_user_is_no_other_reader_and_the_words_keep_the_users_access() {
        // An invented SID of a user, and the SIDs of the Administrators and of the Users.
        let user = "S-1-5-21-1000000001-1000000002-1000000003-1001";
        let administrators = "S-1-5-32-544";
        let users = "S-1-5-32-545";
        assert!(!is_another(user, administrators, user));
        assert!(!is_another(administrators, administrators, user));
        assert!(!is_another(SYSTEM, administrators, user));
        assert!(is_another(users, administrators, user));
        let readers = Readers {
            owner: administrators.to_owned(),
            user: user.to_owned(),
            others: Some(vec![users.to_owned()]),
        };
        let words = readers.refusal(Path::new("key.txt"));
        assert!(words.contains(&format!(
            "/inheritance:r /grant:r *{administrators}:F *{user}:F *{SYSTEM}:F /remove:g *{users}"
        )));
        let removed = words
            .split("/remove:g")
            .nth(1)
            .expect("the words remove the others");
        assert!(
            !removed.contains(user),
            "the words take away the access of the user"
        );
        let own = Readers {
            owner: user.to_owned(),
            user: user.to_owned(),
            others: Some(vec!["S-1-1-0".to_owned()]),
        };
        assert!(own.refusal(Path::new("key.txt")).contains(&format!(
            "/inheritance:r /grant:r *{user}:F *{SYSTEM}:F /remove:g *S-1-1-0"
        )));
    }
}
