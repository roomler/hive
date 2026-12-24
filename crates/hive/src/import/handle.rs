//! The handles of the import: a folder or a file opened as itself, and judged, listed and read
//! through that one handle.
//!
//! The listed folder is opened by its path ([`Handle::listed`]): on the systems with file modes
//! through the links of its path, whose way the check of a listed folder judges entry by entry
//! ([`folders::own_listed`]), and on Windows as itself, as the rule of a listed folder there takes
//! no junction. Each entry under it is opened relative to the handle of its folder, by its name
//! alone and never by a path ([`Handle::open`]), and as itself: a link of the system, and on
//! Windows a junction or any other reparse point, is opened as itself or not at all and is passed
//! over ([`Opened::Link`]), and a FIFO, a socket or a device is closed at once
//! ([`Opened::Other`]). The open of a FIFO does not wait for a writer, so no other account holds
//! a walk at an entry that it made. On Windows an open that another program holds back by an
//! oplock is closed at once and is the error `WouldBlock`, so that an account that may read a file
//! holds no walk at it either.
//!
//! The names of a folder are read through its handle ([`Handle::names`]), each with what the
//! listing says it is ([`Hint`]), and a handle holds what it opened: a name that is put on another
//! file after the open, or another folder that is put in the place of a folder, changes nothing
//! that the handle lists or reads. A file is read through its handle from a place
//! ([`Handle::read_at`]), and one that is known by its path is opened again as itself, its folder
//! by its path and the file relative to it ([`Handle::at`]).
//!
//! The identity of what a handle holds ([`Handle::identity`]) is, on Windows, the serial number of
//! its volume and its file id of 128 bits (`FileIdInfo`), or the index of 64 bits that
//! `GetFileInformationByHandle` gives where the file system has no id of 128 bits, and elsewhere
//! its device and its inode. It is the same through a rename and for every hard link of a file,
//! and another for a copy. Linux gives the inode of a deleted file or folder to a new one, often at
//! once, so there the identity holds the time of its birth as well, which no user can set and which
//! nothing changes later, where the file system tells it: ext4, XFS, Btrfs and tmpfs do. The index of 64 bits is taken as it is: the file systems that give no
//! id of 128 bits and whose index does not last, FAT and exFAT, keep no rights, and what keeps no
//! rights any account may write, so the import reads nothing there.
//!
//! A folder or a file that does not open, for any cause but that it is not there, is looked at for
//! its identity, its kind and its owner alone ([`Handle::glimpse`], [`Handle::glimpse_listed`]): on
//! Linux by an open of it as a path alone (`O_PATH`), which asks no right of the entry itself, on
//! the other systems with file modes by the stat of its path, and on Windows by an open of it as
//! itself with the rights to read its attributes and its owner, or its attributes alone where that
//! fails, which the right to list the folder that holds it gives. No share mode of another open
//! stops such an open on Windows, and no oplock holds it back where it asks for the attributes
//! alone, so an account that may read a file or list a folder cannot keep it from a look.
//!
//! An open, a listing or a read can fail because the system has no more open files or memory for
//! this process ([`wanting`]). That says nothing of the folder or of the file, so no caller takes
//! it for a refusal of either.
//!
//! On Windows it can fail because another program holds the file or the folder ([`held`]): one that
//! opened it and shares it with nobody, or that locked its bytes. The rights of such a file still
//! read, through a handle that asks for them and not for its bytes, which no share mode stops
//! ([`Handle::beside`], [`Handle::listed_beside`]). An oplock holds such a handle back too, so there
//! they do not. What lies in a folder cannot be listed beside the program that holds it, so a folder
//! tells also whether an account other than the user's could be the one that holds it
//! ([`Handle::others_may_hold`]).
//!
//! A handle is held to the rule of its kind by what the handle itself reads ([`Handle::judge`],
//! [`Handle::judge_listed`]), as [`folders`] says of the rule by path: on the systems with file
//! modes its owner, its mode and on Linux its access ACL and its file system, and on Windows its
//! owner and its DACL.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read as _, Seek as _};
use std::path::Path;

use hive_core::time::Timestamp;

use super::folders::{self, Looks};

/// What a handle holds: a folder or a plain file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A folder, which the handle lists.
    Folder,
    /// A plain file, which the handle reads.
    File,
}

/// A folder or a plain file, held open as itself.
#[derive(Debug)]
pub struct Handle {
    /// The open folder or file.
    file: File,
    /// Which of the two it is, as the handle read it at its open.
    kind: Kind,
    /// Its place in the count of the open handles of a test.
    #[cfg(test)]
    _counted: open::Counted,
}

/// What the listing of a folder says that an entry is. The entry may change before its open, which
/// says what it is: a hint chooses what to open, and the open decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hint {
    /// A folder.
    Folder,
    /// Anything else: a plain file, a link, a junction or another reparse point, a FIFO, a socket
    /// or a device.
    Other,
    /// The listing does not say.
    Unknown,
}

/// What the open of an entry of a folder found.
#[derive(Debug)]
pub enum Opened {
    /// A folder, held open.
    Folder(Handle),
    /// A plain file, held open.
    File(Handle),
    /// A link of the system, and on Windows a junction or another reparse point: not followed, and
    /// not held.
    Link,
    /// A FIFO, a socket, a device or any other entry that is neither a folder nor a plain file:
    /// not held.
    Other,
}

/// What a look finds of a folder or a file that does not open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Glimpse {
    /// Its identity.
    pub identity: Identity,
    /// Whether it is a folder or a plain file.
    pub kind: Kind,
    /// Whether the user or the system owns it, where its owner reads.
    pub own: Option<bool>,
}

/// The identity of a folder or a file: the volume or the device that holds it, and its number
/// there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Identity {
    /// The serial number of the volume on Windows, the device elsewhere.
    pub volume: u64,
    /// The file id on Windows, the inode elsewhere.
    pub file: u128,
    /// On Linux the time of its birth, in nanoseconds since 1970, where the file system tells it,
    /// since a new file may get the inode of a deleted one. `None` elsewhere, and in an identity
    /// that a memory of the import kept before it held the time.
    pub born: Option<u128>,
}

impl Identity {
    /// The identity without the time of its birth.
    pub fn unborn(self) -> Self {
        Self { born: None, ..self }
    }

    /// Whether `identities` hold this identity, or hold it without the time of its birth, as a
    /// memory kept it before it held the time.
    pub fn among(self, identities: &BTreeSet<Self>) -> bool {
        identities.contains(&self) || identities.contains(&self.unborn())
    }
}

impl Handle {
    /// The handle that holds `file` open, a folder or a plain file as `kind` says.
    fn holding(file: File, kind: Kind) -> Self {
        Self {
            file,
            kind,
            #[cfg(test)]
            _counted: open::Counted::new(),
        }
    }

    /// Opens the listed folder `folder`: on the systems with file modes through the links of its
    /// path, and on Windows as itself, so that a junction or another reparse point at the path is
    /// refused with [`folders::REPARSE`]. What is not a folder is the error of the system.
    pub fn listed(folder: &Path) -> io::Result<Self> {
        #[cfg(test)]
        open::one_more()?;
        Ok(Self::holding(system::listed(folder)?, Kind::Folder))
    }

    /// Looks at the listed folder `folder`, which does not open, for its identity and its owner
    /// alone (the module doc), through the links of its path as [`Handle::listed`] opens it. What
    /// is not a folder, and on Windows a reparse point, is the error `NotADirectory`.
    pub fn glimpse_listed(folder: &Path) -> io::Result<Glimpse> {
        #[cfg(test)]
        open::one_more()?;
        system::glimpse_listed(folder)
    }

    /// Opens what lies at `path` as itself: the folder that holds it by its path, as
    /// [`Handle::listed`] opens a listed folder, and the entry relative to the handle of that
    /// folder, as [`Handle::open`] opens it. A path with no folder or no name of its own is the
    /// error `InvalidInput`.
    pub fn at(path: &Path) -> io::Result<Opened> {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an entry is opened by its folder and its name",
            ));
        };
        Self::listed(folder)?.open(name)
    }

    /// Opens the entry `name` of this folder relative to its handle and as itself (the module
    /// doc). A name that is not the name of one entry, as one that holds a separator or is `.`
    /// or `..`, is the error `InvalidInput`, and a handle of a file has no entries.
    pub fn open(&self, name: &OsStr) -> io::Result<Opened> {
        if self.kind != Kind::Folder {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "the handle holds a file, which has no entries",
            ));
        }
        if !is_one_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an entry is opened by its own name alone",
            ));
        }
        #[cfg(test)]
        {
            open::asked_for(name);
            open::one_more()?;
        }
        system::open(&self.file, name)
    }

    /// Looks at the entry `name` of this folder, at `path`, which does not open, for its identity,
    /// its kind and its owner alone (the module doc), as itself. What is neither a folder nor a
    /// plain file, a link and on Windows a reparse point among them, is the error `InvalidData`.
    pub fn glimpse(&self, name: &OsStr, path: &Path) -> io::Result<Glimpse> {
        if self.kind != Kind::Folder {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "the handle holds a file, which has no entries",
            ));
        }
        if !is_one_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an entry is looked at by its own name alone",
            ));
        }
        #[cfg(test)]
        {
            open::asked_for(name);
            open::one_more()?;
        }
        system::glimpse(&self.file, name, path)
    }

    /// The entry `name` of this folder, which another program holds so that it does not open to be
    /// read or listed ([`held`]), opened as itself beside that program to judge it and to read its
    /// owner, its identity and its length alone. What is not of the kind `kind` is the error
    /// `InvalidData`, and the systems with file modes, on which no program holds a file so, give
    /// `Unsupported`.
    pub(super) fn beside(&self, name: &OsStr, kind: Kind) -> io::Result<Self> {
        if self.kind != Kind::Folder || !is_one_name(name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an entry is looked at in its folder, by its own name alone",
            ));
        }
        #[cfg(windows)]
        {
            #[cfg(test)]
            open::one_more()?;
            Ok(Self::holding(system::beside(&self.file, name, kind)?, kind))
        }
        #[cfg(not(windows))]
        {
            let _ = kind;
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// The listed folder `folder`, which another program holds so that it does not open to be
    /// listed, opened beside that program as [`Handle::beside`] opens an entry.
    pub(super) fn listed_beside(folder: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        {
            #[cfg(test)]
            open::one_more()?;
            Ok(Self::holding(system::listed_beside(folder)?, Kind::Folder))
        }
        #[cfg(not(windows))]
        {
            let _ = folder;
            Err(io::ErrorKind::Unsupported.into())
        }
    }

    /// Whether an account other than the user's own and the system's could hold the folder that the
    /// handle holds, which lies in the folder `above` where one is given
    /// ([`folders::others_may_hold`]).
    pub(super) fn others_may_hold(&self, above: Option<&Self>) -> io::Result<bool> {
        folders::others_may_hold(&self.file, above.map(|above| &above.file))
    }

    /// The names of the entries of this folder, each with what the listing says it is, read
    /// through its handle from the first, without `.` and `..`, in the order in which the system
    /// gives them.
    pub fn names(&self) -> io::Result<Vec<(OsString, Hint)>> {
        if self.kind != Kind::Folder {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "the handle holds a file, which has no entries",
            ));
        }
        #[cfg(test)]
        open::one_more()?;
        system::names(&self.file)
    }

    /// The identity of what the handle holds (the module doc).
    pub fn identity(&self) -> io::Result<Identity> {
        system::identity(&self.file)
    }

    /// Holds a folder under a listed folder, or a file, to the rule of its kind, by what the
    /// handle reads ([`folders::own_open`]).
    pub fn judge(&self, looks: &Looks) -> io::Result<()> {
        folders::own_open(&self.file, self.kind == Kind::Folder, looks)
    }

    /// Holds the listed folder that the handle holds to the rule of a listed folder, by what the
    /// handle reads ([`folders::own_open_listed`]).
    pub fn judge_listed(&self, looks: &Looks) -> io::Result<()> {
        folders::own_open_listed(&self.file, looks)
    }

    /// Whether the user or the system owns what the handle holds ([`folders::owned_open`]).
    pub fn owned(&self) -> io::Result<bool> {
        folders::owned_open(&self.file)
    }

    /// The length of the file that the handle holds.
    pub fn length(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    /// When the file that the handle holds was last changed in any way, what it holds, its rights
    /// or its names, in nanoseconds since 1970: the change time of its inode, which no user can
    /// set. `None` on Windows, and for a time before 1970.
    pub(super) fn changed(&self) -> io::Result<Option<u128>> {
        #[cfg(unix)]
        {
            Ok(changed(&self.file.metadata()?))
        }
        #[cfg(not(unix))]
        Ok(None)
    }

    /// Whether the mode of the file that the handle holds lets its group write it. Whether that
    /// group is the user alone is then a question to the accounts, whose answer changes with no
    /// change of the file. `false` on Windows, whose rights name each account in the file itself.
    pub(super) fn group_writes(&self) -> io::Result<bool> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            Ok(self.file.metadata()?.mode() & 0o020 != 0)
        }
        #[cfg(not(unix))]
        Ok(false)
    }

    /// At most `most` bytes of the file that the handle holds, from `from`: fewer where the file
    /// ends before. A handle of a folder reads no bytes.
    pub fn read_at(&self, from: u64, most: usize) -> io::Result<Vec<u8>> {
        if self.kind != Kind::File {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "the handle holds a folder, which has no bytes",
            ));
        }
        let mut file = &self.file;
        file.seek(io::SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        file.take(u64::try_from(most).unwrap_or(u64::MAX))
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Whether the handle holds a folder or a plain file.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The open folder or file, from which every byte of it is read.
    #[must_use]
    pub fn file(&self) -> &File {
        &self.file
    }
}

/// Whether `error` says that the system has no more open files or memory for this process. It says
/// nothing of the folder or the file that was to be opened, listed, judged or read.
#[must_use]
pub fn wanting(error: &io::Error) -> bool {
    #[cfg(unix)]
    let wants = [libc::EMFILE, libc::ENFILE, libc::ENOMEM];
    #[cfg(windows)]
    let wants = {
        use windows_sys::Win32::Foundation as codes;
        [
            codes::ERROR_TOO_MANY_OPEN_FILES,
            codes::ERROR_NOT_ENOUGH_MEMORY,
            codes::ERROR_OUTOFMEMORY,
            codes::ERROR_NO_SYSTEM_RESOURCES,
            codes::ERROR_COMMITMENT_LIMIT,
            codes::ERROR_NOT_ENOUGH_QUOTA,
        ]
        .map(u32::cast_signed)
    };
    #[cfg(not(any(unix, windows)))]
    let wants: [i32; 0] = [];
    error
        .raw_os_error()
        .is_some_and(|code| wants.contains(&code))
}

/// Whether `error` says that another program holds the file or the folder now, so that it does not
/// open or its bytes do not read: on Windows an open that shares it with nobody, a lock on its bytes
/// or an oplock, and elsewhere what would have to wait. It says nothing of who may write it.
pub(super) fn held(error: &io::Error) -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
        if error.raw_os_error().is_some_and(|code| {
            [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION].contains(&code.cast_unsigned())
        }) {
            return true;
        }
    }
    error.kind() == io::ErrorKind::WouldBlock
}

/// Another error that says what `error` says, with its code of the system where it has one.
pub(super) fn copied(error: &io::Error) -> io::Error {
    match error.raw_os_error() {
        Some(code) => io::Error::from_raw_os_error(code),
        None => io::Error::new(error.kind(), error.to_string()),
    }
}

/// When what `metadata` is of was last changed in any way, in nanoseconds since 1970: the change
/// time of its inode, which no user can set. `None` for a time before 1970.
#[cfg(unix)]
pub(super) fn changed(metadata: &std::fs::Metadata) -> Option<u128> {
    use std::os::unix::fs::MetadataExt as _;
    let seconds = u128::try_from(metadata.ctime()).ok()?;
    let nanos = u128::try_from(metadata.ctime_nsec()).ok()?;
    Some(seconds * 1_000_000_000 + nanos)
}

/// The volume that holds the folder at `folder`, as [`Identity::volume`] names it. `None` where it
/// does not read, and on Windows, where no change time is read that it could stand beside.
pub(super) fn volume(folder: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Some(std::fs::metadata(folder).ok()?.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        None
    }
}

/// When the first folder of the home of the daemon at `home` was listed, in nanoseconds since 1970,
/// where the system tells it: the birth of the folder that holds the file `list`, which is made just
/// before the first list is written. No importer looked at anything in this home before it, as an
/// importer looks at what is listed alone. `None` where the ids of the home, which it draws once at
/// its first start, were drawn at `drawn`, before the home was born, or were not drawn yet, or where
/// the list is older than its folder: that home was put here by a copy or from a backup, and the
/// births of its folders say nothing of its importer. The time is inside the ids and no copy
/// changes it. A folder of the list that alone was made anew by a copy is not told apart.
pub(super) fn first_listed(home: &Path, drawn: Option<Timestamp>, list: &Path) -> Option<u128> {
    let since = |time: io::Result<std::time::SystemTime>| {
        time.ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|since| since.as_nanos())
    };
    let born = |folder: &Path| since(std::fs::metadata(folder).ok()?.created());
    // The ids hold the millisecond in which they were drawn, and the home was born no later than at
    // its end.
    let drawn = drawn.and_then(|drawn| u128::try_from(drawn.unix_millis()).ok());
    trusted(
        born(list.parent()?),
        born(home),
        drawn.map(|millis| millis * 1_000_000 + 999_999),
        since(std::fs::metadata(list).ok()?.modified()),
    )
}

/// The time `first` of the birth of the folder of the list, where the home of the birth `home` tells
/// it: its ids were drawn at `drawn`, no earlier than the home was born, and its list was written at
/// `list`, no earlier than its folder was born. `None` where one of the four times does not read.
pub(super) fn trusted(
    first: Option<u128>,
    home: Option<u128>,
    drawn: Option<u128>,
    list: Option<u128>,
) -> Option<u128> {
    let first = first?;
    (drawn? >= home? && list? >= first).then_some(first)
}

/// Denies the user the listing of the folder at `folder`, or allows it again: on the systems with
/// file modes by its mode, and on Windows by an entry of its DACL that denies the user the right to
/// list it, before the entries that give the user and the system every right.
#[cfg(test)]
pub(super) fn deny_listing(folder: &Path, deny: bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = if deny { 0o300 } else { 0o700 };
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    #[cfg(windows)]
    {
        use crate::daemon::home::testing::acl;
        let user = acl::user_text();
        let denied = if deny {
            format!("(D;;0x1;;;{user})")
        } else {
            String::new()
        };
        acl::set_dacl(
            folder,
            &format!("D:P{denied}(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)"),
        );
    }
}

/// The count of the handles that a test holds open, and the limit that it sets on them: the seam at
/// which a test meets the limit of open files without lowering that of its process. Both are of the
/// thread, which is the one of the test and of the importer that it ticks.
#[cfg(test)]
pub(super) mod open {
    use std::cell::{Cell, RefCell};
    use std::ffi::{OsStr, OsString};
    use std::io;

    /// The error of the system where the process may open no further file.
    #[cfg(unix)]
    const NO_MORE: i32 = libc::EMFILE;
    #[cfg(windows)]
    const NO_MORE: i32 = windows_sys::Win32::Foundation::ERROR_TOO_MANY_OPEN_FILES.cast_signed();

    thread_local! {
        /// The handles that are open.
        static OPEN: Cell<usize> = const { Cell::new(0) };
        /// The most that were open at once since the last [`within`] began.
        static MOST: Cell<usize> = const { Cell::new(0) };
        /// The most that may be open.
        static LIMIT: Cell<usize> = const { Cell::new(usize::MAX) };
        /// The opens that the system still gives before it refuses one.
        static LEFT: Cell<u64> = const { Cell::new(u64::MAX) };
        /// The opens that it gives after that one, before it refuses the next.
        static THEN: Cell<u64> = const { Cell::new(0) };
        /// The names of the entries that were opened or looked at since the last [`asked`] began.
        static ASKED: RefCell<Vec<OsString>> = const { RefCell::new(Vec::new()) };
    }

    /// One open handle, counted for as long as it lives.
    #[derive(Debug)]
    pub(super) struct Counted;

    impl Counted {
        pub(super) fn new() -> Self {
            OPEN.set(OPEN.get() + 1);
            MOST.set(MOST.get().max(OPEN.get()));
            Self
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            OPEN.set(OPEN.get() - 1);
        }
    }

    /// The error of the system where the process may open no further file.
    pub(in crate::import) fn no_more() -> io::Error {
        io::Error::from_raw_os_error(NO_MORE)
    }

    /// Fails as the system does where one more open file would pass the limit, and where the opens
    /// that [`after`] or [`but_one`] lets it give are made.
    pub(in crate::import) fn one_more() -> io::Result<()> {
        if OPEN.get() >= LIMIT.get() {
            return Err(no_more());
        }
        if LEFT.get() == 0 {
            LEFT.set(THEN.get());
            return Err(no_more());
        }
        LEFT.set(LEFT.get() - 1);
        Ok(())
    }

    /// Notes that the entry `name` of a folder is opened or looked at.
    pub(super) fn asked_for(name: &OsStr) {
        ASKED.with_borrow_mut(|asked| asked.push(name.to_owned()));
    }

    /// Runs `run`: what it gave, and the name of each entry that it opened or looked at, whether it
    /// opened or not.
    pub(in crate::import) fn asked<T>(run: impl FnOnce() -> T) -> (T, Vec<OsString>) {
        ASKED.take();
        let ran = run();
        (ran, ASKED.take())
    }

    /// The handles that are open now.
    pub(in crate::import) fn held() -> usize {
        OPEN.get()
    }

    /// Runs `run` with at most `limit` handles open at once: what it gave, and the most that were
    /// open.
    pub(in crate::import) fn within<T>(limit: usize, run: impl FnOnce() -> T) -> (T, usize) {
        MOST.set(OPEN.get());
        let before = LIMIT.replace(limit);
        let ran = run();
        LIMIT.set(before);
        (ran, MOST.get())
    }

    /// Runs `run` where the system gives `opens` opens and none after them.
    pub(in crate::import) fn after<T>(opens: u64, run: impl FnOnce() -> T) -> T {
        let before = LEFT.replace(opens);
        let ran = run();
        LEFT.set(before);
        ran
    }

    /// Runs `run` where the system gives `opens` opens, refuses the one after them, and gives every
    /// later one, as where another part of the process gave its files back meanwhile.
    pub(in crate::import) fn but_one<T>(opens: u64, run: impl FnOnce() -> T) -> T {
        THEN.set(u64::MAX);
        let ran = after(opens, run);
        THEN.set(0);
        ran
    }
}

/// Whether `name` is the name of one entry: not empty, neither `.` nor `..`, and with no
/// separator of a path and no zero in it, nor on Windows a colon, which names a stream of a file.
fn is_one_name(name: &OsStr) -> bool {
    let Some(text) = name.to_str() else {
        // A name that is not UTF-8 is held by its bytes on the systems with file modes, and
        // Windows gives none.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt as _;
            let bytes = name.as_bytes();
            return !bytes.is_empty()
                && bytes != b"."
                && bytes != b".."
                && !bytes.iter().any(|byte| matches!(byte, b'/' | 0));
        }
        #[cfg(not(unix))]
        return false;
    };
    !text.is_empty()
        && text != "."
        && text != ".."
        && !text.contains(['/', '\0'])
        && !(cfg!(windows) && text.contains(['\\', ':']))
}

/// The handles on the systems with file modes.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the calls of the system that open an entry relative to the handle of its folder, list a folder through its handle and read a folder's entries, which the standard library does not give"
)]
mod system {
    use std::ffi::{CStr, CString, OsStr, OsString};
    use std::fs::{self, File};
    use std::io;
    use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
    use std::path::Path;

    use super::super::folders;
    use super::{Glimpse, Handle, Hint, Identity, Kind, Opened};

    /// How an entry is opened: to read, as itself, closed in a child process, and without a wait
    /// for the writer of a FIFO or making a terminal the process's own.
    const FLAGS: libc::c_int =
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK | libc::O_NOCTTY;

    /// Opens the listed folder `folder` through the links of its path, as a folder alone.
    pub(super) fn listed(folder: &Path) -> io::Result<File> {
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NONBLOCK | libc::O_NOCTTY)
            .open(folder)
    }

    /// Opens the entry `name` of the folder that `folder` holds, as itself. Linux and macOS refuse
    /// to open a link under `O_NOFOLLOW` with `ELOOP`, the BSDs with `EMLINK`; a socket does not
    /// open, with `ENXIO`.
    pub(super) fn open(folder: &File, name: &OsStr) -> io::Result<Opened> {
        let name = CString::new(name.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a name holds a zero"))?;
        // SAFETY: the descriptor is that of an open folder, and the name is a text ended by a
        // zero that outlives the call.
        let descriptor = unsafe { libc::openat(folder.as_raw_fd(), name.as_ptr(), FLAGS) };
        if descriptor < 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::ELOOP | libc::EMLINK) => Ok(Opened::Link),
                Some(libc::ENXIO) => Ok(Opened::Other),
                _ => Err(error),
            };
        }
        // SAFETY: the call opened the descriptor, and nothing else owns it.
        let file = File::from(unsafe { OwnedFd::from_raw_fd(descriptor) });
        let kind = file.metadata()?.file_type();
        Ok(if kind.is_dir() {
            Opened::Folder(Handle::holding(file, Kind::Folder))
        } else if kind.is_file() {
            Opened::File(Handle::holding(file, Kind::File))
        } else {
            Opened::Other
        })
    }

    /// The names of the entries of the folder that `folder` holds, each with the kind that its
    /// entry gives, read from the first through a copy of its descriptor, which shares its place in
    /// the listing and is rewound.
    pub(super) fn names(folder: &File) -> io::Result<Vec<(OsString, Hint)>> {
        // SAFETY: the descriptor is open, and the call makes a copy of it that closes in a child
        // process.
        let copy = unsafe { libc::fcntl(folder.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if copy < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the copy is a descriptor of a folder that nothing else owns; the stream that the
        // call makes owns it from here, and `closedir` below closes both.
        let stream = unsafe { libc::fdopendir(copy) };
        if stream.is_null() {
            let error = io::Error::last_os_error();
            // SAFETY: the copy was not taken by a stream, and nothing else owns it.
            drop(unsafe { OwnedFd::from_raw_fd(copy) });
            return Err(error);
        }
        // SAFETY: the stream is open, and the call sets its place to the first entry.
        unsafe { libc::rewinddir(stream) };
        let mut names = Vec::new();
        let ended = loop {
            clear_error();
            // SAFETY: the stream is open; the entry that the call gives lives until the next call
            // on the stream, and its name is read before that.
            let entry = unsafe { libc::readdir(stream) };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                break match error.raw_os_error() {
                    Some(0) | None => Ok(()),
                    Some(_) => Err(error),
                };
            }
            // SAFETY: the name of an entry is a text ended by a zero, within the entry, and its
            // kind is a byte of the entry.
            let (name, kind) = unsafe {
                (
                    CStr::from_ptr((*entry).d_name.as_ptr()).to_bytes(),
                    (*entry).d_type,
                )
            };
            if name != b"." && name != b".." {
                let hint = match kind {
                    libc::DT_DIR => Hint::Folder,
                    libc::DT_UNKNOWN => Hint::Unknown,
                    _ => Hint::Other,
                };
                names.push((OsString::from_vec(name.to_vec()), hint));
            }
        };
        // SAFETY: the stream is open, and nothing reads it after the call closes it with the copy
        // of the descriptor.
        unsafe { libc::closedir(stream) };
        ended.map(|()| names)
    }

    /// Sets the error of the system of this thread to none, so that the end of a listing and a
    /// failure of it are told apart.
    fn clear_error() {
        // SAFETY: the call gives the place of the error of this thread, which lives as long as the
        // thread.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        unsafe {
            *libc::__errno_location() = 0;
        }
        // SAFETY: as above.
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
        unsafe {
            *libc::__error() = 0;
        }
    }

    /// The device and the inode of what `file` holds, and on Linux the time of its birth.
    pub(super) fn identity(file: &File) -> io::Result<Identity> {
        Ok(identified(&file.metadata()?))
    }

    /// The identity that `metadata` gives.
    fn identified(metadata: &fs::Metadata) -> Identity {
        Identity {
            volume: metadata.dev(),
            file: u128::from(metadata.ino()),
            born: born(metadata),
        }
    }

    /// The time of birth that `metadata` gives, `None` where the file system does not tell it.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn born(metadata: &fs::Metadata) -> Option<u128> {
        let created = metadata.created().ok()?;
        let since = created.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(since.as_nanos())
    }

    /// No time of birth: APFS gives no inode again, and the time of birth of a file there is the
    /// user's to set.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn born(_: &fs::Metadata) -> Option<u128> {
        None
    }

    /// Looks at the entry `name` of the folder that `folder` holds, as itself, by an open of it
    /// as a path alone, which asks no right of the entry.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(super) fn glimpse(folder: &File, name: &OsStr, _: &Path) -> io::Result<Glimpse> {
        let name = CString::new(name.as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a name holds a zero"))?;
        // SAFETY: the descriptor is that of an open folder, and the name is a text ended by a
        // zero that outlives the call.
        let descriptor = unsafe {
            libc::openat(
                folder.as_raw_fd(),
                name.as_ptr(),
                libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if descriptor < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call opened the descriptor, and nothing else owns it.
        let file = File::from(unsafe { OwnedFd::from_raw_fd(descriptor) });
        glimpsed(&file.metadata()?, false)
    }

    /// Looks at the entry at `path` by the stat of its path, as itself.
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pub(super) fn glimpse(_: &File, _: &OsStr, path: &Path) -> io::Result<Glimpse> {
        glimpsed(&fs::symlink_metadata(path)?, false)
    }

    /// Looks at the listed folder `folder` through the links of its path: on Linux by an open of
    /// it as a path alone, elsewhere by the stat of its path.
    pub(super) fn glimpse_listed(folder: &Path) -> io::Result<Glimpse> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_PATH)
                .open(folder)?;
            glimpsed(&file.metadata()?, true)
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            glimpsed(&fs::metadata(folder)?, true)
        }
    }

    /// The identity, the kind and the owner that `metadata` gives, where it is that of a folder,
    /// or of a plain file where `folder` does not ask for a folder.
    fn glimpsed(metadata: &fs::Metadata, folder: bool) -> io::Result<Glimpse> {
        let kind = if metadata.is_dir() {
            Kind::Folder
        } else if metadata.is_file() && !folder {
            Kind::File
        } else if folder {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "what is looked at is not a folder",
            ));
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "what is looked at is neither a folder nor a plain file",
            ));
        };
        Ok(Glimpse {
            identity: identified(metadata),
            kind,
            own: Some(folders::owned_by(metadata.uid())),
        })
    }
}

/// The handles on Windows.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that open an entry relative to the handle of its folder and as itself without a wait on an oplock, list a folder through its handle and read the kind and the identity of an open file, which the standard library does not give"
)]
mod system {
    use std::ffi::{OsStr, OsString};
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
    use windows_sys::Wdk::Storage::FileSystem::{
        FILE_COMPLETE_IF_OPLOCKED, FILE_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
        FILE_SYNCHRONOUS_IO_NONALERT, NtCreateFile,
    };
    use windows_sys::Win32::Foundation::{
        ERROR_NO_MORE_FILES, HANDLE, OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError,
        STATUS_OPLOCK_BREAK_IN_PROGRESS, UNICODE_STRING,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO, FILE_FULL_DIR_INFO, FILE_ID_INFO,
        FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FileAttributeTagInfo, FileFullDirectoryInfo, FileFullDirectoryRestartInfo, FileIdInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx, READ_CONTROL, SYNCHRONIZE,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

    use super::super::folders;
    use super::{Glimpse, Handle, Hint, Identity, Kind, Opened};

    /// The rights of an open to read and list: its data or its entries, its attributes and its
    /// rights.
    const READ: u32 = FILE_READ_DATA | FILE_READ_ATTRIBUTES | READ_CONTROL | SYNCHRONIZE;

    /// The bytes of the buffer of one read of a listing.
    const LISTING: usize = 64 * 1024;

    /// Opens the listed folder `folder` as itself, by its name in the space of names of the
    /// system: a reparse point there is refused with [`folders::REPARSE`].
    pub(super) fn listed(folder: &Path) -> io::Result<File> {
        let name = nt_name(folder)?;
        let file = opened(None, &name, FILE_DIRECTORY_FILE, READ)?;
        match kind(&file)? {
            Some(Kind::Folder) => Ok(file),
            Some(Kind::File) => Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "a folder to import is a folder",
            )),
            None => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                folders::REPARSE,
            )),
        }
    }

    /// Opens the entry `name` of the folder that `folder` holds, relative to its handle and as
    /// itself.
    pub(super) fn open(folder: &File, name: &OsStr) -> io::Result<Opened> {
        let name: Vec<u16> = name.encode_wide().collect();
        let file = opened(Some(folder), &name, 0, READ)?;
        Ok(match kind(&file)? {
            Some(Kind::Folder) => Opened::Folder(Handle::holding(file, Kind::Folder)),
            Some(Kind::File) => Opened::File(Handle::holding(file, Kind::File)),
            None => Opened::Link,
        })
    }

    /// Looks at the entry `name` of the folder that `folder` holds, relative to its handle and as
    /// itself.
    pub(super) fn glimpse(folder: &File, name: &OsStr, _: &Path) -> io::Result<Glimpse> {
        let name: Vec<u16> = name.encode_wide().collect();
        glimpsed(Some(folder), &name, 0)
    }

    /// Opens the entry `name` of the folder that `folder` holds, relative to its handle and as
    /// itself, a folder or a plain file as `wanted` says, with the rights to read its attributes
    /// and its rights and none to read its bytes or to list it, which no share mode of another open
    /// stops.
    pub(super) fn beside(folder: &File, name: &OsStr, wanted: Kind) -> io::Result<File> {
        let name: Vec<u16> = name.encode_wide().collect();
        looked_at(Some(folder), &name, wanted)
    }

    /// Opens the listed folder `folder` as itself, by its name in the space of names of the system,
    /// as [`beside`] opens an entry.
    pub(super) fn listed_beside(folder: &Path) -> io::Result<File> {
        looked_at(None, &nt_name(folder)?, Kind::Folder)
    }

    /// Opens `name`, relative to `root` where one is given, as [`beside`] says.
    fn looked_at(root: Option<&File>, name: &[u16], wanted: Kind) -> io::Result<File> {
        let rights = FILE_READ_ATTRIBUTES | SYNCHRONIZE | READ_CONTROL;
        let file = opened(root, name, 0, rights)?;
        if kind(&file)? == Some(wanted) {
            return Ok(file);
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "what is looked at is of another kind",
        ))
    }

    /// Looks at the listed folder `folder` as itself, by its name in the space of names of the
    /// system.
    pub(super) fn glimpse_listed(folder: &Path) -> io::Result<Glimpse> {
        glimpsed(None, &nt_name(folder)?, FILE_DIRECTORY_FILE)
    }

    /// Opens `name`, relative to `root` where one is given, as itself with the rights to read its
    /// attributes and its owner, or its attributes alone where the first fails for any cause but
    /// that it is not there, and reads its identity, its kind, and its owner where the open may.
    /// `options` asks for a folder, where it holds `FILE_DIRECTORY_FILE`; otherwise a plain file
    /// is looked at too.
    fn glimpsed(root: Option<&File>, name: &[u16], options: u32) -> io::Result<Glimpse> {
        let attributes = FILE_READ_ATTRIBUTES | SYNCHRONIZE;
        let (file, owner) = match opened(root, name, options, attributes | READ_CONTROL) {
            Ok(file) => (file, true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(error),
            Err(_) => (opened(root, name, options, attributes)?, false),
        };
        let kind = match kind(&file)? {
            Some(Kind::Folder) => Kind::Folder,
            Some(Kind::File) if options & FILE_DIRECTORY_FILE == 0 => Kind::File,
            _ if options & FILE_DIRECTORY_FILE != 0 => {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    "what is looked at is not a folder",
                ));
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "what is looked at is neither a folder nor a plain file",
                ));
            }
        };
        Ok(Glimpse {
            identity: identity(&file)?,
            kind,
            own: if owner {
                folders::owned_open(&file).ok()
            } else {
                None
            },
        })
    }

    /// Opens `name`, relative to the folder `root` where one is given and a name in the space of
    /// names of the system otherwise: as itself, with the rights `rights`, by a synchronous handle
    /// that lets others read, write and delete it, and without a wait on an oplock: an open that
    /// would wait is closed and is the error `WouldBlock`. `options` adds what it is to be, as a
    /// folder.
    fn opened(root: Option<&File>, name: &[u16], options: u32, rights: u32) -> io::Result<File> {
        let length = u16::try_from(name.len() * 2).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the name is longer than the system takes",
            )
        })?;
        let unicode = UNICODE_STRING {
            Length: length,
            MaximumLength: length,
            Buffer: name.as_ptr().cast_mut(),
        };
        let attributes = OBJECT_ATTRIBUTES {
            Length: u32::try_from(size_of::<OBJECT_ATTRIBUTES>()).map_err(io::Error::other)?,
            RootDirectory: root.map_or(ptr::null_mut(), |root| root.as_raw_handle()),
            ObjectName: &raw const unicode,
            Attributes: OBJ_CASE_INSENSITIVE,
            SecurityDescriptor: ptr::null(),
            SecurityQualityOfService: ptr::null(),
        };
        let mut handle: HANDLE = ptr::null_mut();
        let mut status_block = IO_STATUS_BLOCK::default();
        // SAFETY: the name, the attributes and the handle of the root live through the call, which
        // writes the handle that it opened into `handle` and its status into `status_block`. The
        // handle is synchronous, as `File` takes one.
        let status = unsafe {
            NtCreateFile(
                &raw mut handle,
                rights,
                &raw const attributes,
                &raw mut status_block,
                ptr::null(),
                FILE_ATTRIBUTE_NORMAL,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                FILE_OPEN,
                options
                    | FILE_OPEN_REPARSE_POINT
                    | FILE_SYNCHRONOUS_IO_NONALERT
                    | FILE_COMPLETE_IF_OPLOCKED,
                ptr::null(),
                0,
            )
        };
        if status < 0 {
            // SAFETY: the call maps a status to the error of the Win32 calls and reads nothing
            // else.
            let error = unsafe { RtlNtStatusToDosError(status) };
            return Err(io::Error::from_raw_os_error(error.cast_signed()));
        }
        // SAFETY: the status is a success, so the handle is one that the call opened and that
        // nothing else owns.
        let file = File::from(unsafe { OwnedHandle::from_raw_handle(handle) });
        if status == STATUS_OPLOCK_BREAK_IN_PROGRESS {
            drop(file);
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "another program holds the entry under an oplock",
            ));
        }
        Ok(file)
    }

    /// Whether `file` holds a folder or a plain file, or `None` where it is a reparse point of any
    /// kind, read from its own handle.
    fn kind(file: &File) -> io::Result<Option<Kind>> {
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        let size = u32::try_from(size_of::<FILE_ATTRIBUTE_TAG_INFO>()).map_err(io::Error::other)?;
        // SAFETY: the handle is open with the right to read its attributes, and the call writes
        // one `FILE_ATTRIBUTE_TAG_INFO` into `tag`, of `size` bytes.
        let given = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileAttributeTagInfo,
                (&raw mut tag).cast(),
                size,
            )
        };
        if given == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(if tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            None
        } else if tag.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            Some(Kind::Folder)
        } else {
            Some(Kind::File)
        })
    }

    /// The names of the entries of the folder that `folder` holds, each with the kind that its
    /// attributes give, read through its handle from the first. The class of the listing gives no
    /// short names, whose reading made a listing of a hundred names some fifty times slower.
    pub(super) fn names(folder: &File) -> io::Result<Vec<(OsString, Hint)>> {
        // Words of eight bytes, as the entries are aligned.
        let mut buffer = vec![0_u64; LISTING / 8];
        let size = u32::try_from(LISTING).map_err(io::Error::other)?;
        let header = std::mem::offset_of!(FILE_FULL_DIR_INFO, FileName);
        let mut names = Vec::new();
        let mut class = FileFullDirectoryRestartInfo;
        loop {
            // SAFETY: the handle is a folder open to list it, and the call writes at most `size`
            // bytes of entries into the buffer, which holds that many.
            let given = unsafe {
                GetFileInformationByHandleEx(
                    folder.as_raw_handle(),
                    class,
                    buffer.as_mut_ptr().cast(),
                    size,
                )
            };
            if given == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_NO_MORE_FILES.cast_signed()) {
                    return Ok(names);
                }
                return Err(error);
            }
            class = FileFullDirectoryInfo;
            let bytes = buffer.as_ptr().cast::<u8>();
            let mut offset = 0_usize;
            loop {
                if offset + header > LISTING {
                    return Err(io::Error::other(
                        "an entry of a listing ends past its buffer",
                    ));
                }
                // SAFETY: the entry begins at `offset`, aligned to eight bytes as the system
                // writes it, and its fixed part lies within the buffer.
                let entry = unsafe { &*bytes.add(offset).cast::<FILE_FULL_DIR_INFO>() };
                let length = entry.FileNameLength as usize;
                if offset + header + length > LISTING {
                    return Err(io::Error::other("a name of a listing ends past its buffer"));
                }
                // SAFETY: the name lies within the buffer, after the fixed part of its entry, as
                // `length` bytes of UTF-16.
                let name = unsafe {
                    std::slice::from_raw_parts(bytes.add(offset + header).cast::<u16>(), length / 2)
                };
                if name != [u16::from(b'.')] && name != [u16::from(b'.'); 2] {
                    let hint = if entry.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                        Hint::Other
                    } else if entry.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                        Hint::Folder
                    } else {
                        Hint::Other
                    };
                    names.push((OsString::from_wide(name), hint));
                }
                if entry.NextEntryOffset == 0 {
                    break;
                }
                offset += entry.NextEntryOffset as usize;
            }
        }
    }

    /// The serial number of the volume and the file id of 128 bits of what `file` holds, or the
    /// index of 64 bits where the file system gives no id of 128 bits.
    pub(super) fn identity(file: &File) -> io::Result<Identity> {
        let mut info = FILE_ID_INFO::default();
        let size = u32::try_from(size_of::<FILE_ID_INFO>()).map_err(io::Error::other)?;
        // SAFETY: the handle is open with the right to read its attributes, and the call writes
        // one `FILE_ID_INFO` into `info`, of `size` bytes.
        let given = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&raw mut info).cast(),
                size,
            )
        };
        if given != 0 {
            return Ok(Identity {
                volume: info.VolumeSerialNumber,
                file: u128::from_le_bytes(info.FileId.Identifier),
                born: None,
            });
        }
        let mut index = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle is open with the right to read its attributes, and the call writes
        // one `BY_HANDLE_FILE_INFORMATION` into `index`.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut index) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Identity {
            volume: u64::from(index.dwVolumeSerialNumber),
            file: u128::from(index.nFileIndexHigh) << 32 | u128::from(index.nFileIndexLow),
            born: None,
        })
    }

    /// The name of `path` in the space of names of the system, which `NtCreateFile` takes:
    /// `\??\C:\...` for a path of a drive, `\??\UNC\server\share\...` for a share, and a path that
    /// names the space of the system or of devices, `\\?\` or `\\.\`, under `\??\` as it is.
    fn nt_name(path: &Path) -> io::Result<Vec<u16>> {
        let absolute: Vec<u16> = std::path::absolute(path)?
            .as_os_str()
            .encode_wide()
            .collect();
        let text = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        let (prefix, rest) =
            if absolute.starts_with(&text(r"\\?\")) || absolute.starts_with(&text(r"\\.\")) {
                (text(r"\??\"), &absolute[4..])
            } else if absolute.starts_with(&text(r"\\")) {
                (text(r"\??\UNC\"), &absolute[2..])
            } else {
                (text(r"\??\"), &absolute[..])
            };
        Ok(prefix.into_iter().chain(rest.iter().copied()).collect())
    }
}

/// Deletes the file at `path` and writes a new file with `bytes` at `to`, on the same file system,
/// that got its inode and was born at another time. Whether one did: another test may take the
/// inode first, and not every file system gives one again.
#[cfg(all(test, target_os = "linux"))]
pub(super) fn given_again(path: &Path, to: &Path, bytes: &[u8]) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    /// The files with another inode that are made at most, each kept so that the next gets another.
    const OTHERS: usize = 64;
    let deleted = std::fs::metadata(path).unwrap();
    let mut kept = Vec::new();
    std::fs::remove_file(path).unwrap();
    // In the folder of the deleted file, near which ext4 looks for a free inode.
    let new = path.with_extension("new");
    let got = loop {
        std::fs::write(&new, bytes).unwrap();
        let written = std::fs::metadata(&new).unwrap();
        if written.ino() != deleted.ino() {
            if kept.len() == OTHERS {
                std::fs::remove_file(&new).unwrap();
                break false;
            }
            let other = path.with_extension(format!("other-{}", kept.len()));
            std::fs::rename(&new, &other).unwrap();
            kept.push(other);
        } else if written.created().unwrap() == deleted.created().unwrap() {
            // Within one tick of the clock of the file system: made again until it moved on.
            std::fs::remove_file(&new).unwrap();
        } else {
            std::fs::rename(&new, to).unwrap();
            break true;
        }
    };
    for other in kept {
        std::fs::remove_file(other).unwrap();
    }
    got
}

/// Plays `round` in a home of its own until one says that a new file got the inode of a deleted one
/// ([`given_again`]). On ext4, which gives an inode again at once, one of the rounds must; another
/// file system may never do so, and there is then nothing to test.
#[cfg(all(test, target_os = "linux"))]
pub(super) fn in_rounds(name: &str, round: impl Fn(&hive_testkit::runner::home::Home) -> bool) {
    const ROUNDS: usize = 50;
    let mut ext4 = false;
    for _ in 0..ROUNDS {
        let home = hive_testkit::runner::home::Home::new(name).unwrap();
        if round(&home) {
            return;
        }
        ext4 = file_system(home.folder()) == libc::EXT4_SUPER_MAGIC;
    }
    assert!(!ext4, "no new file got the inode of a deleted one");
}

/// The magic number of the file system that holds `path`.
#[cfg(all(test, target_os = "linux"))]
#[allow(
    unsafe_code,
    reason = "the standard library does not name a file system"
)]
fn file_system(path: &Path) -> libc::__fsword_t {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    let mut read = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: the path is a text ended by a zero that outlives the call, which writes one `statfs`
    // into `read`; every bit pattern of zeros is a `statfs`.
    unsafe {
        assert_eq!(libc::statfs(path.as_ptr(), read.as_mut_ptr()), 0);
        read.assume_init().f_type
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_testkit::runner::home::Home;

    use super::*;

    /// The entry `name` of the folder that `folder` holds, held open: a folder or a plain file.
    fn held(folder: &Handle, name: &str) -> Handle {
        match folder.open(OsStr::new(name)).unwrap() {
            Opened::Folder(handle) | Opened::File(handle) => handle,
            other => panic!("{name} is a folder or a file: {other:?}"),
        }
    }

    /// What the file that `handle` holds says, read from its start through the handle.
    fn text(handle: &Handle) -> String {
        let mut text = String::new();
        let mut file = handle.file();
        std::io::Seek::rewind(&mut file).unwrap();
        file.read_to_string(&mut text).unwrap();
        text
    }

    /// The names that the handle of `folder` lists, in the order of their names.
    fn sorted(folder: &Handle) -> Vec<String> {
        let mut names: Vec<String> = folder
            .names()
            .unwrap()
            .into_iter()
            .map(|(name, _)| name.into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which
    /// every node makes without a right of its own.
    fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            use std::path::PathBuf;

            // `mklink` reads a `/` as the start of a switch, so each path is written again from
            // its parts, with the separator of the system alone.
            let plain = |path: &Path| -> PathBuf {
                let text = path.to_string_lossy().into_owned();
                PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
                    .components()
                    .collect()
            };
            let made = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(plain(link))
                .arg(plain(target))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
    }

    /// A folder is listed through its handle, every name once and again from the first at each
    /// listing, past what one read of the system gives; each entry opens relative to it as a
    /// folder or a file, and a file reads through its handle. A name of no entry is not found, a
    /// name that is not the name of one entry is refused, a file lists nothing and opens nothing,
    /// and a file is not opened as a listed folder.
    #[test]
    fn a_folder_is_listed_and_its_entries_opened_through_its_handle() {
        let home = Home::new("import-handle-list").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(folder.join("p-one")).unwrap();
        fs::write(folder.join("a.jsonl"), b"{}\n").unwrap();
        let listed = Handle::listed(&folder).unwrap();
        assert_eq!(listed.kind(), Kind::Folder);
        assert_eq!(sorted(&listed), ["a.jsonl", "p-one"]);
        assert_eq!(sorted(&listed), ["a.jsonl", "p-one"]);
        assert!(matches!(
            listed.open(OsStr::new("p-one")).unwrap(),
            Opened::Folder(_)
        ));
        let file = held(&listed, "a.jsonl");
        assert_eq!(file.kind(), Kind::File);
        assert_eq!(text(&file), "{}\n");
        assert_eq!(
            listed.open(OsStr::new("none")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        for name in ["", ".", "..", "p-one/a.jsonl", "p-one\\a.jsonl", "a\0"] {
            if cfg!(unix) && name.contains('\\') {
                continue;
            }
            assert_eq!(
                listed.open(OsStr::new(name)).unwrap_err().kind(),
                io::ErrorKind::InvalidInput,
                "{name:?}"
            );
        }
        assert_eq!(
            file.names().unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
        assert_eq!(
            file.open(OsStr::new("a.jsonl")).unwrap_err().kind(),
            io::ErrorKind::NotADirectory
        );
        Handle::listed(&folder.join("a.jsonl")).unwrap_err();
        Handle::listed(&folder.join("none")).unwrap_err();

        let many = folder.join("p-many");
        fs::create_dir(&many).unwrap();
        let written: Vec<String> = (0..1500)
            .map(|index| format!("10000000-0000-4000-8000-{index:012}.jsonl"))
            .collect();
        for name in &written {
            fs::write(many.join(name), b"").unwrap();
        }
        let many = held(&listed, "p-many");
        assert_eq!(sorted(&many), written);
        assert_eq!(sorted(&many), written);
    }

    /// A link of the system to a folder and to a file, and on Windows a junction, is opened as
    /// itself as an entry and passed over, and what it leads to is not opened. A listed folder is
    /// reached through a link of its path on the systems with file modes, whose way the check of
    /// a listed folder judges, and on Windows a junction at the listed path is refused.
    #[test]
    fn a_link_or_a_junction_is_passed_over_as_itself() {
        let home = Home::new("import-handle-link").unwrap();
        let folder = home.folder().join("projects");
        let outside = home.folder().join("outside");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("a.jsonl"), b"{}\n").unwrap();
        link_folder(&outside, &folder.join("p-link"));
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("a.jsonl"), folder.join("b.jsonl")).unwrap();
        let listed = Handle::listed(&folder).unwrap();
        assert!(matches!(
            listed.open(OsStr::new("p-link")).unwrap(),
            Opened::Link
        ));
        #[cfg(unix)]
        assert!(matches!(
            listed.open(OsStr::new("b.jsonl")).unwrap(),
            Opened::Link
        ));
        let through = Handle::listed(&folder.join("p-link"));
        #[cfg(unix)]
        assert_eq!(
            through.unwrap().identity().unwrap(),
            Handle::listed(&outside).unwrap().identity().unwrap()
        );
        #[cfg(windows)]
        {
            let refused = through.unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, folders::REPARSE.to_owned())
            );
        }
    }

    /// A FIFO with the name of a transcript does not hold its open, which waits for no writer:
    /// it is closed and passed over at once.
    #[cfg(unix)]
    #[test]
    fn a_fifo_does_not_hold_its_open() {
        use std::sync::mpsc;
        use std::time::Duration;

        use crate::daemon::home::testing::fifo;

        let home = Home::new("import-handle-fifo").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fifo::make(&folder.join("a.jsonl"));
        let (opened, open) = mpsc::channel();
        std::thread::spawn(move || {
            let listed = Handle::listed(&folder).unwrap();
            let _ = opened.send(matches!(
                listed.open(OsStr::new("a.jsonl")),
                Ok(Opened::Other)
            ));
        });
        // A channel timeout, far past what an open takes: only an open that waits for a writer
        // reaches it.
        assert_eq!(open.recv_timeout(Duration::from_secs(30)), Ok(true));
    }

    /// On Windows an entry that another program holds under an oplock is not waited for: the open
    /// is closed at once and is the error `WouldBlock`, and the entry opens once the oplock goes.
    #[cfg(windows)]
    #[test]
    fn an_entry_under_an_oplock_is_not_waited_for() {
        use std::sync::mpsc;
        use std::time::Duration;

        use crate::daemon::home::testing::oplock;

        let home = Home::new("import-handle-oplock").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.jsonl"), b"{}\n").unwrap();
        let held_back = oplock::hold(&folder.join("a.jsonl"));
        let (opened, open) = mpsc::channel();
        let reading = folder.clone();
        std::thread::spawn(move || {
            let listed = Handle::listed(&reading).unwrap();
            let _ = opened.send(
                listed
                    .open(OsStr::new("a.jsonl"))
                    .map(|_| ())
                    .map_err(|error| error.kind()),
            );
        });
        // A channel timeout, far past what an open takes: only an open that waits on the oplock
        // reaches it.
        let read = open.recv_timeout(Duration::from_secs(30));
        drop(held_back);
        assert_eq!(read, Ok(Err(io::ErrorKind::WouldBlock)));
        let listed = Handle::listed(&folder).unwrap();
        assert_eq!(text(&held(&listed, "a.jsonl")), "{}\n");
    }

    /// A folder that the system does not let the user open to list it, by a mode on the systems
    /// with file modes and by a deny entry on Windows, is looked at for its identity and its owner
    /// alone, as an entry of its folder and as a listed folder: the identity that its handle gives,
    /// and the user's. A file is looked at as an entry, and not as a listed folder. Where the
    /// system lets the user list past the denial, as the process of a runner may, the test says so
    /// and holds the look alone.
    #[test]
    fn a_folder_that_may_not_be_listed_is_looked_at_for_its_identity_and_its_owner() {
        let home = Home::new("import-handle-glimpse").unwrap();
        let folder = home.folder().join("projects");
        let denied = folder.join("p-one");
        fs::create_dir_all(&denied).unwrap();
        fs::write(folder.join("a.jsonl"), b"{}\n").unwrap();
        let listed = Handle::listed(&folder).unwrap();
        let identity = held(&listed, "p-one").identity().unwrap();
        let file = held(&listed, "a.jsonl").identity().unwrap();
        deny_listing(&denied, true);
        let opened = listed
            .open(OsStr::new("p-one"))
            .err()
            .map(|error| error.kind());
        let looked = [
            listed.glimpse(OsStr::new("p-one"), &denied),
            Handle::glimpse_listed(&denied),
        ];
        deny_listing(&denied, false);
        match opened {
            Some(kind) => assert_eq!(kind, io::ErrorKind::PermissionDenied),
            None => eprintln!("the system lets this process list past the denial"),
        }
        for glimpse in looked {
            assert_eq!(
                glimpse.unwrap(),
                Glimpse {
                    identity,
                    kind: Kind::Folder,
                    own: Some(true)
                }
            );
        }
        assert_eq!(
            listed
                .glimpse(OsStr::new("a.jsonl"), &folder.join("a.jsonl"))
                .unwrap(),
            Glimpse {
                identity: file,
                kind: Kind::File,
                own: Some(true)
            }
        );
        let listed_file = Handle::glimpse_listed(&folder.join("a.jsonl")).unwrap_err();
        assert_eq!(listed_file.kind(), io::ErrorKind::NotADirectory);
    }

    /// Half A L8 of the review of #415. On Windows a name with a colon, which names a stream of a
    /// file, is no name of one entry: its open and its look are refused before any call.
    #[cfg(windows)]
    #[test]
    fn a_name_of_a_stream_is_no_name_of_an_entry() {
        let home = Home::new("import-handle-stream").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.jsonl"), b"{}\n").unwrap();
        let listed = Handle::listed(&folder).unwrap();
        for name in ["a.jsonl:x", "a.jsonl::$DATA"] {
            let opened = listed
                .open(OsStr::new(name))
                .map(|_| ())
                .map_err(|error| error.kind());
            assert_eq!(opened, Err(io::ErrorKind::InvalidInput), "{name}");
            let looked = listed
                .glimpse(OsStr::new(name), &folder.join(name))
                .map(|_| ())
                .map_err(|error| error.kind());
            assert_eq!(looked, Err(io::ErrorKind::InvalidInput), "{name}");
        }
    }

    /// The identity of a file is the same after a rename and for a hard link of it, and another
    /// for a copy; the identity of a folder is the same after a rename; a listed folder has the
    /// identity of the folder that it is.
    #[test]
    fn the_identity_lasts_through_a_rename_and_is_one_for_a_hard_link_and_another_for_a_copy() {
        let home = Home::new("import-handle-identity").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(folder.join("p-one")).unwrap();
        fs::write(folder.join("a.jsonl"), b"{}\n").unwrap();
        let listed = Handle::listed(&folder).unwrap();
        let file = held(&listed, "a.jsonl").identity().unwrap();
        let one = held(&listed, "p-one").identity().unwrap();
        assert_ne!(file, one);
        assert_eq!(held(&listed, "a.jsonl").identity().unwrap(), file);
        fs::rename(folder.join("a.jsonl"), folder.join("b.jsonl")).unwrap();
        assert_eq!(held(&listed, "b.jsonl").identity().unwrap(), file);
        fs::hard_link(folder.join("b.jsonl"), folder.join("c.jsonl")).unwrap();
        assert_eq!(held(&listed, "c.jsonl").identity().unwrap(), file);
        fs::copy(folder.join("b.jsonl"), folder.join("d.jsonl")).unwrap();
        assert_ne!(held(&listed, "d.jsonl").identity().unwrap(), file);
        fs::rename(folder.join("p-one"), folder.join("p-two")).unwrap();
        assert_eq!(held(&listed, "p-two").identity().unwrap(), one);
        assert_eq!(
            Handle::listed(&folder.join("p-two"))
                .unwrap()
                .identity()
                .unwrap(),
            one
        );
        assert_eq!(
            Handle::listed(&folder).unwrap().identity().unwrap(),
            listed.identity().unwrap()
        );
    }

    /// A new file that gets the inode of a deleted one has another identity, and it is found among
    /// identities only by its own, or by one kept without the time of birth.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_new_file_with_the_inode_of_a_deleted_one_has_another_identity() {
        in_rounds("import-handle-given-again", |home| {
            let folder = home.folder().join("projects");
            fs::create_dir_all(&folder).unwrap();
            let path = folder.join("a.jsonl");
            fs::write(&path, b"{}\n").unwrap();
            let listed = Handle::listed(&folder).unwrap();
            let deleted = held(&listed, "a.jsonl").identity().unwrap();
            if !given_again(&path, &path, b"{}\n") {
                return false;
            }
            let new = held(&listed, "a.jsonl").identity().unwrap();
            assert_eq!(new.unborn(), deleted.unborn(), "the inode is given again");
            assert_ne!(new, deleted);
            assert!(!new.among(&BTreeSet::from([deleted])));
            assert!(new.among(&BTreeSet::from([deleted.unborn()])));
            true
        });
    }

    /// A handle reads what it opened: a name that is put on another file after the open, and
    /// another folder that is put in the place of a folder after its open, change nothing that the
    /// handle reads or lists.
    #[test]
    fn a_name_put_on_another_file_after_the_open_changes_nothing_that_the_handle_reads() {
        let home = Home::new("import-handle-swap").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(folder.join("p-one")).unwrap();
        fs::write(folder.join("a.jsonl"), b"first\n").unwrap();
        fs::write(folder.join("p-one").join("x.jsonl"), b"{}\n").unwrap();
        let listed = Handle::listed(&folder).unwrap();
        let file = held(&listed, "a.jsonl");
        let one = held(&listed, "p-one");
        fs::rename(folder.join("a.jsonl"), home.folder().join("aside.jsonl")).unwrap();
        fs::write(folder.join("a.jsonl"), b"second\n").unwrap();
        assert_eq!(text(&file), "first\n");
        assert_eq!(text(&held(&listed, "a.jsonl")), "second\n");
        assert_ne!(
            held(&listed, "a.jsonl").identity().unwrap(),
            file.identity().unwrap()
        );
        drop(file);
        fs::rename(folder.join("p-one"), home.folder().join("p-aside")).unwrap();
        fs::create_dir(folder.join("p-one")).unwrap();
        fs::write(folder.join("p-one").join("y.jsonl"), b"{}\n").unwrap();
        assert_eq!(sorted(&one), ["x.jsonl"]);
        assert_eq!(sorted(&held(&listed, "p-one")), ["y.jsonl"]);
    }

    /// A listing hints at the kind of each entry: a folder as a folder, a plain file as another;
    /// a link of the system or a junction never as a folder. A path is opened as itself, its folder
    /// by its path and the entry relative to that folder, and a file reads its length and its bytes
    /// from where it is asked, at most as many as asked, and none past its end. A folder reads no
    /// bytes, and a path of nothing is not found.
    #[test]
    fn a_listing_hints_at_kinds_and_a_path_opens_and_reads_as_itself() {
        let home = Home::new("import-handle-at").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(folder.join("p-one")).unwrap();
        fs::write(folder.join("a.jsonl"), b"0123456789\n").unwrap();
        link_folder(&folder.join("p-one"), &folder.join("p-link"));
        let listed = Handle::listed(&folder).unwrap();
        let mut hints = listed.names().unwrap();
        hints.sort_by(|left, right| left.0.cmp(&right.0));
        let hint = |name: &str| {
            hints
                .iter()
                .find(|(listed, _)| listed == name)
                .map(|(_, hint)| *hint)
                .unwrap()
        };
        assert!(matches!(hint("p-one"), Hint::Folder | Hint::Unknown));
        assert!(matches!(hint("a.jsonl"), Hint::Other | Hint::Unknown));
        assert!(matches!(hint("p-link"), Hint::Other | Hint::Unknown));

        let Opened::File(file) = Handle::at(&folder.join("a.jsonl")).unwrap() else {
            panic!("a file opens as a file");
        };
        assert_eq!(file.length().unwrap(), 11);
        assert_eq!(file.read_at(0, 4).unwrap(), b"0123");
        assert_eq!(file.read_at(8, 64).unwrap(), b"89\n");
        assert_eq!(file.read_at(11, 64).unwrap(), b"");
        assert_eq!(file.read_at(64, 64).unwrap(), b"");
        assert_eq!(
            file.identity().unwrap(),
            held(&listed, "a.jsonl").identity().unwrap()
        );
        assert!(matches!(
            Handle::at(&folder.join("p-link")).unwrap(),
            Opened::Link
        ));
        let Opened::Folder(one) = Handle::at(&folder.join("p-one")).unwrap() else {
            panic!("a folder opens as a folder");
        };
        one.read_at(0, 4).unwrap_err();
        assert_eq!(
            Handle::at(&folder.join("none")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    /// The judgement of a handle agrees with the judgement by path, for a folder that the walk
    /// enters, for a file and for the listed folder: on the systems with file modes over the modes
    /// that let its owner, its group and others write, and the sticky bit; on Windows over the
    /// rights that a DACL gives the users of the computer, each alone. Where the judgement by path
    /// takes the folder, the handle of it is taken as well, and where it refuses, the handle is
    /// refused with the same words.
    #[test]
    fn the_judgement_of_a_handle_agrees_with_the_judgement_by_path() {
        let home = Home::new("import-handle-judge").unwrap();
        let folder = home.folder().join("projects");
        let one = folder.join("p-one");
        let file = folder.join("a.jsonl");
        fs::create_dir_all(&one).unwrap();
        fs::write(&file, b"{}\n").unwrap();
        let looks = Looks::default();
        let same = |by_path: io::Result<()>, by_handle: io::Result<()>, what: &str| {
            let said = |judged: io::Result<()>| judged.map_err(|why| (why.kind(), why.to_string()));
            assert_eq!(said(by_path), said(by_handle), "{what}");
        };
        let mut refused = 0;
        let mut judge = |what: &str| {
            let listed = Handle::listed(&folder).unwrap();
            let entered = folders::own_entered(&one, &looks);
            refused += usize::from(entered.is_err());
            same(entered, held(&listed, "p-one").judge(&looks), what);
            same(
                folders::own_with(&file, &looks),
                held(&listed, "a.jsonl").judge(&looks),
                what,
            );
            same(
                folders::Rule::listed(&looks, &one),
                Handle::listed(&one).unwrap().judge_listed(&looks),
                what,
            );
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            for mode in [
                0o700, 0o750, 0o755, 0o770, 0o775, 0o720, 0o702, 0o722, 0o777, 0o1777, 0o600,
                0o644, 0o664, 0o666,
            ] {
                fs::set_permissions(&one, fs::Permissions::from_mode(mode)).unwrap();
                // A file takes no sticky bit of a user on every system.
                fs::set_permissions(&file, fs::Permissions::from_mode(mode & 0o777)).unwrap();
                judge(&format!("{mode:o}"));
            }
            fs::set_permissions(&one, fs::Permissions::from_mode(0o700)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
            for right in [
                None,
                Some("FR"),
                Some("FW"),
                Some("FA"),
                Some("GR"),
                Some("GW"),
                Some("GA"),
                Some("0x1"),
                Some("0x2"),
                Some("0x4"),
                Some("0x8"),
                Some("0x10"),
                Some("0x20"),
                Some("0x40"),
                Some("0x80"),
                Some("0x100"),
                Some("0x10000"),
                Some("0x20000"),
                Some("0x40000"),
                Some("0x80000"),
                Some("0x100000"),
            ] {
                let dacl =
                    right.map_or_else(|| mine.clone(), |right| format!("{mine}(A;;{right};;;BU)"));
                acl::set_dacl(&one, &dacl);
                acl::set_dacl(&file, &dacl);
                judge(&format!("{right:?}"));
            }
            acl::set_dacl(&one, &mine);
        }
        assert!(refused > 0, "some of the rights refuse");
    }
}
