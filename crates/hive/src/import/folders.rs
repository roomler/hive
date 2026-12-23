//! The list of the folders whose transcripts the daemon follows: `<home>/import/<harness>`, one
//! folder on each line, as the system spells it.
//!
//! Setup adds the folder of the projects of each profile that it sets up, and
//! `hive import transcripts <dir>` adds the folder that it names. A folder is on the list once,
//! however often it is added, so a second import of one folder adds nothing and goes on from where
//! the first one got to. The daemon reads the list at each look, and takes it only where it is the
//! user's own file, as it takes `api.json`. The list stays in the home: the log names no folder of
//! a transcript.
//!
//! A folder is written as the absolute path that it has when it is added, in UTF-8, so a folder
//! whose path is not UTF-8 or holds the end of a line is refused. Two spellings of one folder, as
//! in another case of its letters on Windows, are two lines: the importer reads each transcript
//! once by its key whatever folder of the list it was found under.
//!
//! The list is read and written as the daemon reads and writes its own files (`daemon/home.rs`):
//! read only where it is the user's own, a plain file and no link that no one else may change, and
//! written whole beside its place and moved onto it, readable by its owner alone, in a folder made
//! for the user alone. Who changes it holds the lock of the list from the read to the write
//! (`<home>/import/<harness>.lock`), so of two that change it at one moment none loses the line of
//! the other; who reads it takes no lock, since it is always whole. A list that is not the user's
//! own is an error of the look, which the importer says, and of the command, which ends with it:
//! whoever may change the list decides what the daemon reads.
//!
//! A folder on the list is held to the same: it is read only where it is the user's own and no
//! other user may write into it ([`own`]), by the check that the daemon makes of its home
//! (`daemon::home::others_may_write`): its owner is the user, or the system, and its mode, or on
//! Windows its DACL, lets no one else write. On Linux a folder that its group may write is the
//! user's own still where that group is the user's private group, the folder lies on a local file
//! system that keeps its ACLs and shows them, and it has no access ACL (`own_among`). The private
//! group is the user's primary group, of the user's name, which lists no member beside the user
//! and is the primary group of no other account that the user database lists, as a system that
//! makes a group for each user makes it, under which a mask of `002` is usual. An ACL that names a
//! user or a group puts its mask in the bits of the folder's group, and such an entry may write by
//! them whatever the group is, so a group write is taken only where the system says that the
//! folder has no access ACL, and only on a file system whose word on that holds: ext2, ext3 and
//! ext4, xfs, btrfs, tmpfs, f2fs and zfs, by the kind that `statfs` gives ([`keeping_acls`]). On
//! any other file system, NFS, FUSE and sshfs, CIFS, 9p, overlay and the rest, rights that the
//! attribute of the ACL does not show may let another user write (an NFSv4 client says that a
//! folder has no ACL whatever the server holds), so a group write is refused there, and a folder
//! to import on such a file system, as on a home on a network, shows no group write. Where a read
//! fails, or the system gives none, the group write is refused.
//!
//! Two limits stay. On a file system of a network or of FUSE the check reads the mode and the
//! owner that the client shows, and the server may let another account write by rights that they
//! do not show, so a folder there that shows no write but its owner's may still be written through
//! the server. ZFS keeps POSIX ACLs only where its `acltype` is `posixacl`: a system whose ZFS
//! enforces NFSv4 ACLs (`acltype=nfsv4`, as some storage systems patch their kernel to do) says
//! that a folder has no POSIX ACL while an NFSv4 ACL may let another account write, whatever the
//! mode shows.
//!
//! A folder on the list is taken only where no other account can put another folder in its place
//! ([`own_listed`]): at each check of it, every folder above it, up to the root, on its path as
//! listed and on its canonical path, is the user's own or the system's (root on the systems with
//! file modes; SYSTEM, TrustedInstaller or the Administrators on Windows), and no other account may
//! write into it unless it carries the sticky bit: under that bit another account may add entries
//! of its own, and removes or renames none that the user owns. Windows has no sticky bit: there a
//! right of another account to delete a folder above, to delete a child of it, or to change its
//! rights or its owner refuses, and a right to add to it alone, which removes and renames nothing
//! that it holds, is taken as the sticky bit is, as the root of a drive gives it to every user. On
//! the listed folder itself a right of another account to delete it, or to delete a child of it,
//! counts as a write on Windows beside what the judge of the daemon's home reads, which counts
//! neither. A folder above that fails refuses the listed folder, and the refusal names it.
//!
//! A link on the path, or on Windows a junction, is judged as itself as well as through it, since
//! whoever may remove or retarget it puts another folder in the place of all that lies under it:
//! the check walks the way to the listed folder entry by entry, as the system resolves the path,
//! and judges each entry, the listed folder among them, without following it ([`Rule::entry`]). On
//! the systems with file modes each entry is the user's own or root's, which a link that another
//! account owns in a folder with the sticky bit is not. On Windows each entry, opened as itself, is
//! held to the rule of a folder above, and a reparse point is refused as well where another account
//! holds a right that changes where it leads. Those rights were measured one by one on NTFS, each
//! on a handle that held it and no other right but the two that every open adds, a read of the
//! attributes and the right to wait on the handle, which do nothing alone: a write of the data (on
//! a folder, an add of a file), an append of the data (on a folder, an add of a folder) and a write
//! of the attributes each make an empty folder a junction, retarget a junction and remove one, and
//! a delete renames the entry and deletes it. No other right of a file does any of these; a write
//! of the DACL or of the owner gives any of them in two steps, which the rule of a folder above
//! refuses on every entry, and the generic write and every right count with the rights that they
//! hold. A folder that holds an entry cannot be made a junction, so a folder of the way that holds
//! the next entry is taken where another account may add to it, write its data or write its
//! attributes. A link that passes is followed, from the folder that holds it where its target is
//! relative, and each folder that holds an entry of the way is held to the rule of a folder above:
//! the folders of the links that the way passes through, which may lie on neither the path as
//! listed nor the canonical path, as well as the folders above the listed one. A way through more
//! than [`LINKS_MOST`] links is refused, and so is a reparse point that names another entry and is
//! neither a link of the system nor a junction, which the check does not follow.
//!
//! On Windows the listed folder, and each folder under it that the walk enters ([`own_entered`]),
//! is judged as itself as well, opened without following it, beside what the judge of the daemon's
//! home reads: a reparse point is refused ([`REPARSE`]), as a junction that is listed or that took
//! the place of a folder after the walk listed it, and so is a folder on which another account
//! holds a right of those ([`RETARGETED`]), since another account could make an empty one a
//! junction to a folder of its own between its check and its read. A folder to import is so listed
//! by its own path, and not by the path of a junction to it, while the way to it may pass
//! junctions.
//!
//! Each transcript is held to the rule of a folder before its bytes are read: a file that another
//! account may write, by its mode, an access ACL or its DACL, as one that takes a default ACL or an
//! inheritable ACE of its folder, is passed over and said once, as a folder is. The importer holds
//! it to the rule before the first of its bytes that a tick reads ([`super::importer`]), so that a
//! tick checks the transcripts that changed, and a twelfth of all the others, on the tick that
//! reads their head, and a write that changes a transcript is checked before what it wrote is read;
//! `hive import transcripts` holds each transcript that its walk finds to the rule
//! ([`super::walk`]).
//!
//! The other accounts are known by a look over the accounts of the user database, which Linux with
//! the GNU C library gives. The look sees the accounts that the database lists, and no other: a
//! source of accounts that does not list them, as SSSD by default or LDAP, is not seen, and the C
//! library reads a source that does not answer as one with no account, so the look does not find
//! an account of such a source whose primary group is the user's group. Where the look fails, or
//! the system gives none, as on macOS, whose users share the primary group `staff`, a folder that
//! its group may write is refused. The answer of a look is kept for its group and its user
//! ([`Looks`]): by the importer for a minute, by `hive import transcripts` for one of its looks, so
//! that the checks of many folders make one look and not one each.
//!
//! On macOS the check reads the mode and no ACL. An extended ACL, which `chmod +a` adds, may let
//! another account write into a folder whose mode shows no write but its owner's, and such a folder
//! is taken: the check does not read that ACL yet.
//!
//! Whoever may write into a folder decides what its transcripts say, the requests, the decisions
//! and the person who prompted, so the importer refuses a folder that others may write and says so
//! once, and `hive import transcripts` lists no such folder. Each folder under a listed folder is
//! held to the same as the walk enters it ([`super::walk`]), as an ACL that a folder above hands
//! down, a folder that another user may write and a mount may lie under it: a folder under it that
//! fails is passed over with everything under it, and the importer says so once, and
//! `hive import transcripts` says so in its summary.

#[cfg(unix)]
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

#[cfg(not(unix))]
use crate::daemon::home::others_may_write;
use crate::daemon::home::{make_own_folder, read_own, write_own};

use super::handle::wanting;

/// The folder of the lists in the home.
pub const FOLDER: &str = "import";

/// The most bytes of a list that the daemon reads.
pub const LIST_MOST: usize = 1024 * 1024;

/// Why a folder to import is refused.
pub const NOT_OWN: &str = "the folder is not the user's own, or others may write into it: a folder to import is the user's own and no one else may write it";

/// Why a folder to import that the user owns and that its group may write is refused, on the
/// systems with file modes.
pub const GROUP_WRITE: &str = "its group may write into the folder: a group write is taken only on Linux, from the user's private group, on a folder with no access ACL that lies on a local file system that keeps its ACLs (ext2, ext3, ext4, xfs, btrfs, tmpfs, f2fs or zfs); on any other file system, as on a home on a network, a folder to import shows no group write";

/// Why a folder above a folder to import refuses it.
pub const ABOVE: &str = "the folder is neither the user's own nor the system's, or another account may write into it, or remove or rename what it holds: each folder above a folder to import is the user's own or the system's, and another account may write into it only where it carries the sticky bit, or on Windows only add to it";

/// Why a folder to import is refused on Windows where another account may delete it, or a child
/// of it, which the judge of the daemon's home does not count as a write.
pub const DELETED: &str = "another account may delete or rename the folder, or what it holds: a folder to import is the user's own, and no one else may write it, delete it or rename it";

/// Why a folder to import, or a folder under it that the walk enters, is refused on Windows where
/// it is itself a reparse point, read without following it.
pub const REPARSE: &str = "the folder is itself a junction, a link or another reparse point: on Windows a folder to import, and each folder under it, is a folder and no reparse point, so that what the import reads is what it checked; a folder to import is listed by its own path, and not by the path of a junction to it";

/// Why a folder to import, or a folder under it that the walk enters, is refused on Windows where
/// another account holds a right that changes where its path leads, read without following it.
pub const RETARGETED: &str = "another account may make the folder a junction, retarget or remove one, or rename or delete the folder: on Windows no other account may write the data or the attributes of a folder to import, or of a folder under it, add a folder to it, or delete it";

/// Why an entry of the way to a folder to import, judged as itself, refuses it.
pub const ENTRY: &str = "the entry itself, not what it leads to, is neither the user's own nor the system's, or another account may remove, rename or retarget it: each entry of the way to a folder to import, a link as much as a folder, is the user's own or the system's, and no other account may change it";

/// Why a reparse point on the way to a folder to import that names another entry, and is neither a
/// link of the system nor a junction, refuses it on Windows.
pub const UNFOLLOWED: &str = "the entry is a link of a kind that the check does not follow: the way to a folder to import passes folders, links of the system and junctions alone";

/// The most links that the way to a listed folder passes through: a way through more is refused,
/// as the system refuses a path through too many links.
pub const LINKS_MOST: usize = 40;

/// Holds a folder to import to the user's own: its owner is the user, or the system, and no other
/// user may write into it. A folder that is not is the error `PermissionDenied` with [`NOT_OWN`],
/// or with [`GROUP_WRITE`] where the one beside its owner that may write is its group; a folder
/// whose rights do not read is the error of the system. On Linux a folder that the user's private
/// group may write is the user's own where it lies on a file system that [`keeping_acls`] names
/// and has no access ACL (`own_among`).
pub fn own(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        own_among(folder, &SystemUsers)
    }
    #[cfg(not(unix))]
    {
        if others_may_write(folder)? {
            return Err(not_own());
        }
        Ok(())
    }
}

/// [`own`] with the answers of the looks over the accounts that `looks` keeps, which keeps the
/// answer of each look that it makes. The walk holds each folder under a listed folder, and each
/// transcript that it finds, to it: the rule reads the owner, the mode, the access ACL and the
/// DACL of a file as of a folder.
pub fn own_with(folder: &Path, looks: &Looks) -> io::Result<()> {
    #[cfg(unix)]
    {
        own_among(folder, looks)
    }
    #[cfg(not(unix))]
    {
        let _ = looks;
        own(folder)
    }
}

/// [`own_with`] for a folder under a listed folder that the walk enters, and on Windows the folder
/// read as itself as well, without following it (the module doc): a reparse point is refused with
/// [`REPARSE`], and a folder on which another account holds a right that changes where its path
/// leads with [`RETARGETED`], so that no other account can put another folder in its place between
/// its check and its read.
pub fn own_entered(folder: &Path, looks: &Looks) -> io::Result<()> {
    own_with(folder, looks)?;
    #[cfg(windows)]
    itself_takes(rights::entry(folder)?, false)
        .map_err(|why| io::Error::new(io::ErrorKind::PermissionDenied, why))?;
    Ok(())
}

/// Holds a folder on the list to the user's own, where no other account can put another folder in
/// its place: the folder itself by [`Rule::listed`], then every folder above it, up to the root, on
/// its path as listed, made absolute, and on its canonical path, by [`Rule::above`], and then each
/// entry of the way to it as itself, by [`Rule::entry`], and each folder that holds one by
/// [`Rule::above`], each folder once (the module doc). A folder above, or an entry, that fails
/// refuses the listed folder with an error of its kind that names it.
pub fn own_listed(folder: &Path, looks: &Looks) -> io::Result<()> {
    own_listed_by(folder, looks)
}

/// [`own_listed`] by the rule that `rule` gives: the seam through which a test judges the folders
/// and the entries of a path of its own.
pub fn own_listed_by(folder: &Path, rule: &dyn Rule) -> io::Result<()> {
    rule.listed(folder)?;
    let folder = std::path::absolute(folder)?;
    let canonical = rule.canonical(&folder)?;
    let mut judged = BTreeSet::new();
    let mut above_it = |above: &Path| -> io::Result<()> {
        if !judged.insert(above.to_owned()) {
            return Ok(());
        }
        rule.above(above).map_err(|error| {
            if wanting(&error) {
                return error;
            }
            io::Error::new(
                error.kind(),
                format!(
                    "the folder {} above it is refused: {error}",
                    above.display()
                ),
            )
        })
    };
    for above in folder
        .ancestors()
        .skip(1)
        .chain(canonical.ancestors().skip(1))
    {
        above_it(above)?;
    }
    for holder in way(&folder, rule)? {
        above_it(&holder)?;
    }
    Ok(())
}

/// One step of the way to a folder: a component of a path, held apart from the path.
enum Step {
    /// The prefix of a path on Windows, or its root: where the way starts again.
    Start(PathBuf),
    /// The folder that holds the one the way is at.
    Up,
    /// An entry of the folder the way is at.
    Name(std::ffi::OsString),
}

/// The steps of `path`, in their order.
fn steps(path: &Path) -> Vec<Step> {
    path.components()
        .filter_map(|part| match part {
            std::path::Component::Prefix(_) | std::path::Component::RootDir => {
                Some(Step::Start(PathBuf::from(part.as_os_str())))
            }
            std::path::Component::CurDir => None,
            std::path::Component::ParentDir => Some(Step::Up),
            std::path::Component::Normal(name) => Some(Step::Name(name.to_owned())),
        })
        .collect()
}

/// Walks the way to the folder `folder`, an absolute path, entry by entry as the system resolves
/// it, and judges each entry, the folder itself among them, as itself by [`Rule::entry`], once. A
/// link that passes is followed to its target, from the folder that holds it where the target is
/// relative, and a `..` after it leaves the folder that it led to. It gives each folder that holds
/// an entry of the way, once and in the order of the way, for the rule of a folder above: the
/// folders of the links that the way passes through, and those above the folder. An entry that
/// fails is the error of its kind that names it, and a way through more than [`LINKS_MOST`] links
/// is refused.
fn way(folder: &Path, rule: &dyn Rule) -> io::Result<Vec<PathBuf>> {
    // The steps left, the next one last.
    let mut left = steps(folder);
    left.reverse();
    let mut at = PathBuf::new();
    let mut judged: BTreeMap<PathBuf, Option<PathBuf>> = BTreeMap::new();
    let mut holders: Vec<PathBuf> = Vec::new();
    let mut links = 0;
    while let Some(step) = left.pop() {
        match step {
            Step::Start(start) => at.push(start),
            Step::Up => {
                at.pop();
            }
            Step::Name(name) => {
                if !holders.contains(&at) {
                    holders.push(at.clone());
                }
                let entry = at.join(name);
                let target = if let Some(target) = judged.get(&entry) {
                    target.clone()
                } else {
                    let target = rule.entry(&entry).map_err(|error| {
                        if wanting(&error) {
                            return error;
                        }
                        io::Error::new(
                            error.kind(),
                            format!(
                                "the entry {} on the way to it is refused: {error}",
                                entry.display()
                            ),
                        )
                    })?;
                    judged.insert(entry.clone(), target.clone());
                    target
                };
                match target {
                    None => at = entry,
                    Some(target) => {
                        links += 1;
                        if links > LINKS_MOST {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                format!("the way to it passes more than {LINKS_MOST} links"),
                            ));
                        }
                        let mut next = steps(&target);
                        next.reverse();
                        left.extend(next);
                    }
                }
            }
        }
    }
    Ok(holders)
}

/// The rule of the folders and the entries of the path of a listed folder, as [`own_listed_by`]
/// asks it of each: [`Looks`] gives the system's, and a test gives one of its own.
pub trait Rule {
    /// Holds the listed folder `folder` itself to the user's own: [`own_with`], and on Windows,
    /// read as itself, no right of another account to delete it or a child of it ([`DELETED`]), no
    /// reparse point ([`REPARSE`]) and no right of another account that changes where its path
    /// leads ([`RETARGETED`]).
    fn listed(&self, folder: &Path) -> io::Result<()>;

    /// Holds the folder `folder`, above a listed folder, to the user's own or the system's, which
    /// no other account may write unless it carries the sticky bit, or on Windows may only add to
    /// ([`ABOVE`]).
    fn above(&self, folder: &Path) -> io::Result<()>;

    /// Holds the entry `entry` of the way to a listed folder, read as itself and not through it, to
    /// the user's own or the system's, which no other account may change ([`ENTRY`]), and gives
    /// the target of a link that passes, `None` for an entry that is no link.
    fn entry(&self, entry: &Path) -> io::Result<Option<PathBuf>>;

    /// The canonical path of `folder`, with no link and no `..` in it.
    fn canonical(&self, folder: &Path) -> io::Result<PathBuf>;
}

impl Rule for Looks {
    fn listed(&self, folder: &Path) -> io::Result<()> {
        own_with(folder, self)?;
        #[cfg(windows)]
        itself_takes(rights::entry(folder)?, true)
            .map_err(|why| io::Error::new(io::ErrorKind::PermissionDenied, why))?;
        Ok(())
    }

    fn above(&self, folder: &Path) -> io::Result<()> {
        #[cfg(unix)]
        {
            above_among(folder, self)
        }
        #[cfg(windows)]
        {
            if !above_takes(rights::read(folder)?, false) {
                return Err(above());
            }
            Ok(())
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = folder;
            Ok(())
        }
    }

    fn entry(&self, entry: &Path) -> io::Result<Option<PathBuf>> {
        #[cfg(unix)]
        {
            entry_among(entry, self)
        }
        #[cfg(windows)]
        {
            let read = rights::entry(entry)?;
            if !above_takes(read.read, read.reparse.is_some()) {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, ENTRY));
            }
            match read.reparse {
                Some(rights::MOUNT_POINT | rights::SYMLINK) => std::fs::read_link(entry).map(Some),
                Some(tag) if tag & rights::NAME_SURROGATE != 0 => {
                    Err(io::Error::new(io::ErrorKind::PermissionDenied, UNFOLLOWED))
                }
                _ => Ok(None),
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = entry;
            Ok(None)
        }
    }

    fn canonical(&self, folder: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(folder)
    }
}

/// Whether the rule of a folder above takes what the owner and the DACL of a folder say on
/// Windows, or of an entry of the way to a listed folder read as itself, where `reparse` says
/// that the entry is a reparse point: its owner is the user's own or the system's, and no other
/// account may delete it, delete a child of it, or change its rights or its owner; and no other
/// account holds a right of a reparse point that changes where it leads (`rights::RETARGETS`).
#[cfg(windows)]
fn above_takes(read: rights::Read, reparse: bool) -> bool {
    let mut refusing = rights::REMOVES | rights::CHANGES;
    if reparse {
        refusing |= rights::RETARGETS;
    }
    read.owner && read.others & refusing == 0
}

/// Whether the rule of a folder read as itself takes `entry` on Windows, for the listed folder
/// where `listed` says so and for a folder under it that the walk enters otherwise, beside what
/// [`own_with`] reads: on the listed folder no other account may delete it or a child of it
/// ([`DELETED`]); and it is no reparse point ([`REPARSE`]), and no other account holds a right
/// that changes where its path leads, or that gives one in two steps, a change of its rights or of
/// its owner ([`RETARGETED`]). The refusal is the words of its kind.
#[cfg(windows)]
fn itself_takes(entry: rights::Entry, listed: bool) -> Result<(), &'static str> {
    if listed && entry.read.others & rights::REMOVES != 0 {
        return Err(DELETED);
    }
    if entry.reparse.is_some() {
        return Err(REPARSE);
    }
    if entry.read.others & (rights::RETARGETS | rights::CHANGES) != 0 {
        return Err(RETARGETED);
    }
    Ok(())
}

/// The refusal of a folder above a folder to import.
fn above() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, ABOVE)
}

/// [`Rule::entry`] on the systems with file modes, with the user that `users` gives: the entry,
/// read without following it, is owned by the user or by root, and the target of a link among
/// them is given, `None` for an entry that is no link. An entry of another account, a link above
/// all, is refused with [`ENTRY`]: in a folder with the sticky bit its owner may remove it and put
/// another in its place.
#[cfg(unix)]
pub fn entry_among(entry: &Path, users: &dyn Users) -> io::Result<Option<PathBuf>> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = std::fs::symlink_metadata(entry)?;
    if metadata.uid() != users.effective() && metadata.uid() != 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, ENTRY));
    }
    if metadata.file_type().is_symlink() {
        return std::fs::read_link(entry).map(Some);
    }
    Ok(None)
}

/// [`Rule::above`] on the systems with file modes, with the users and the groups that `users`
/// gives: the folder's owner is the user or root, and either it carries the sticky bit, or its
/// mode lets no other user write, or the one beside its owner that may write is its group under
/// the rule of a group write of [`own_among`]. A folder that every user may write and that
/// carries no sticky bit is refused with [`ABOVE`], and a group write that the rule does not take
/// with [`GROUP_WRITE`].
#[cfg(unix)]
pub fn above_among(folder: &Path, users: &dyn Users) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    let metadata = std::fs::metadata(folder)?;
    let user = users.effective();
    if metadata.uid() != user && metadata.uid() != 0 {
        return Err(above());
    }
    let mode = metadata.mode();
    if mode & 0o1000 != 0 || mode & 0o022 == 0 {
        return Ok(());
    }
    if mode & 0o002 != 0 {
        return Err(above());
    }
    users.room()?;
    if access_acl(Place::Path(folder), users) == Some(false)
        && is_private(metadata.gid(), user, users)
    {
        return Ok(());
    }
    users.room()?;
    Err(io::Error::new(io::ErrorKind::PermissionDenied, GROUP_WRITE))
}

/// The answers of the looks over the accounts of the user database that the checks of folders
/// made, each kept for its group and its user (decision D35 of block B13), so that the checks of
/// many folders make one look for a group and not one each. The importer keeps them for
/// [`PROGRESS_TICKS`](super::importer::PROGRESS_TICKS) ticks, a minute, and then forgets them, so
/// that a change of the accounts reaches the check within a minute; `hive import transcripts`
/// keeps them for one of its looks. Nothing else is kept: the user, the group and the ACL of each
/// folder are read at each check. A system without file modes makes no look, and keeps nothing.
pub struct Looks {
    /// The users and the groups that the looks read.
    #[cfg(unix)]
    users: Box<dyn Users + Send>,
    /// The answer of each look, by the group and the user that it was asked of.
    #[cfg(unix)]
    answers: RefCell<BTreeMap<(u32, u32), Option<bool>>>,
}

impl Default for Looks {
    /// The looks over the user database of the system, none made yet.
    fn default() -> Self {
        Self {
            #[cfg(unix)]
            users: Box::new(SystemUsers),
            #[cfg(unix)]
            answers: RefCell::default(),
        }
    }
}

impl Looks {
    /// The looks over the accounts of `users`, none made yet.
    #[cfg(unix)]
    pub fn of(users: Box<dyn Users + Send>) -> Self {
        Self {
            users,
            answers: RefCell::default(),
        }
    }

    /// Forgets the answer of every look: the next check of each group looks again.
    pub fn forget(&mut self) {
        #[cfg(unix)]
        self.answers.get_mut().clear();
    }
}

#[cfg(unix)]
impl Users for Looks {
    fn effective(&self) -> u32 {
        self.users.effective()
    }

    fn user(&self, uid: u32) -> Option<(String, u32)> {
        self.users.user(uid)
    }

    fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
        self.users.group(gid)
    }

    fn file_system(&self, place: Place<'_>) -> Option<i64> {
        self.users.file_system(place)
    }

    fn accounts_changed(&self) -> Option<u128> {
        self.users.accounts_changed()
    }

    fn access_acl(&self, place: Place<'_>) -> Option<bool> {
        self.users.access_acl(place)
    }

    /// The answer kept for `gid` and `user`, or the answer of a look, which is kept.
    fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
        if let Some(answer) = self.answers.borrow().get(&(gid, user)) {
            return *answer;
        }
        let answer = self.users.another_has_primary(gid, user);
        self.answers.borrow_mut().insert((gid, user), answer);
        answer
    }

    fn room(&self) -> io::Result<()> {
        self.users.room()
    }
}

/// The refusal of a folder that is not the user's own.
fn not_own() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, NOT_OWN)
}

/// Where the check of a folder reads what the mode does not show, the file system and the access
/// ACL: at a path, through its links, or through a handle that holds the folder or the file open.
#[cfg(unix)]
#[derive(Clone, Copy, Debug)]
pub enum Place<'a> {
    /// The folder or the file at a path, through the links of the path.
    Path(&'a Path),
    /// The folder or the file that a handle holds open.
    Open(&'a File),
}

/// The users and the groups of the system, and the file system and the access ACL of a folder, as
/// the check of a folder looks them up on the systems with file modes: the seam through which a
/// test gives users, groups, file systems and ACLs of its own, and reads no user database.
#[cfg(unix)]
pub trait Users {
    /// The effective user of this process.
    fn effective(&self) -> u32;

    /// The name of the user `uid` and the id of its primary group, `None` where the system knows no
    /// such user or does not say.
    fn user(&self, uid: u32) -> Option<(String, u32)>;

    /// The name of the group `gid` and the names of the users that it lists as its members, `None`
    /// where the system knows no such group or does not say.
    fn group(&self, gid: u32) -> Option<(String, Vec<String>)>;

    /// The kind of the file system that holds the folder or the file at `place`, the `f_type` that
    /// `statfs` or `fstatfs` gives on Linux, `None` where the read fails or the system gives no
    /// such read.
    fn file_system(&self, place: Place<'_>) -> Option<i64>;

    /// Whether the folder or the file at `place` has an access ACL, which its mode does not show,
    /// by the attribute that holds it: `Some(false)` where the system says that it has none,
    /// `Some(true)` where it has one, and `None` where the read fails or the system gives no such
    /// read. The check takes the answer only on a file system that [`keeping_acls`] names, and asks
    /// for it nowhere else.
    fn access_acl(&self, place: Place<'_>) -> Option<bool>;

    /// Whether an account of another user than `user` has the group `gid` as its primary group,
    /// by a look over the accounts that the user database lists; `None` where the look fails or
    /// the system gives no such look.
    fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool>;

    /// When the accounts and the groups last changed, in nanoseconds since 1970, by the files that
    /// hold them, and `None` where the system does not tell it.
    fn accounts_changed(&self) -> Option<u128> {
        None
    }

    /// Whether the process may open the files that a look over the accounts opens: the error of
    /// the system where it has none for it ([`wanting`]). A look that finds no room fails in
    /// silence, as an account that the database does not hold, and the check would take that for
    /// what the accounts are. So the check asks for the room before it looks, and again before it
    /// refuses, as another thread of the process may have taken it meanwhile.
    fn room(&self) -> io::Result<()> {
        Ok(())
    }
}

/// [`own`] with the users and the groups that `users` gives. A folder that others may write by the
/// check of the daemon's home is the user's own still where the one beside its owner that may
/// write is its group, that group is the user's private group, the folder lies on a file system
/// that [`keeping_acls`] names and it has no access ACL. The private group is the user's primary
/// group, of the user's name, which lists no member beside the user and is the primary group of no
/// other account that the user database lists. An ACL that names a user or a group shows its mask
/// in the bits of the group, so a folder with an ACL, one whose ACL does not read, and one on any
/// other file system, whose word on its ACL does not hold, are refused a group write. Any other
/// group, a group that the system does not know, a group of which the look over the accounts
/// fails, and a folder that every user may write are refused. A folder whose mode shows no write
/// but its owner's is the user's own whatever its ACL on Linux: the mask of an ACL holds every
/// entry that names a user or a group.
#[cfg(unix)]
pub fn own_among(folder: &Path, users: &dyn Users) -> io::Result<()> {
    own_by(&std::fs::metadata(folder)?, Place::Path(folder), users)
}

/// [`own_among`] of the folder or the file that the handle `file` holds open, read from the
/// handle and not by a path: its owner and its mode from the handle, and on Linux its file system
/// and its access ACL from the handle as well.
#[cfg(unix)]
pub fn own_open_among(file: &File, users: &dyn Users) -> io::Result<()> {
    own_by(&file.metadata()?, Place::Open(file), users)
}

/// The rule of [`own_among`] over the owner and the mode that `metadata` gives, with the file
/// system and the access ACL read at `place`. What the check of the daemon's home takes, owned by
/// the user of this process or by root and written by its owner alone, is taken first.
#[cfg(unix)]
fn own_by(metadata: &std::fs::Metadata, place: Place<'_>, users: &dyn Users) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    let process = database::effective();
    if (metadata.uid() == process || metadata.uid() == 0) && metadata.mode() & 0o022 == 0 {
        return Ok(());
    }
    let user = users.effective();
    let owned = metadata.uid() == user || metadata.uid() == 0;
    if !owned || metadata.mode() & 0o002 != 0 {
        return Err(not_own());
    }
    users.room()?;
    if access_acl(place, users) == Some(false) && is_private(metadata.gid(), user, users) {
        return Ok(());
    }
    users.room()?;
    Err(io::Error::new(io::ErrorKind::PermissionDenied, GROUP_WRITE))
}

/// [`own_entered`] of a folder under a listed folder where `folder` says so, and [`own_with`] of a
/// transcript otherwise, read from the handle `file` that holds it open as itself and not by a
/// path ([`super::handle`]). On Windows the owner is the user's own or the system's,
/// TrustedInstaller among the system's as on the way to a listed folder, and no other account may
/// write the data, the DACL or the owner; a folder holds no right of another account that changes
/// where its path leads ([`RETARGETED`]). A handle holds no reparse point, which is passed over as
/// itself.
pub fn own_open(file: &File, folder: bool, looks: &Looks) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = folder;
        own_open_among(file, looks)
    }
    #[cfg(windows)]
    {
        let _ = looks;
        open_takes(rights::read_of(file)?, folder.then_some(false))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, folder, looks);
        Ok(())
    }
}

/// Whether an account other than the user's own and the system's could hold the folder that `file`
/// holds open, so that no other open lists it: on Windows by a right on it to list or to traverse
/// it, to write it or to delete it, as an open that asks for one of these may share the folder with
/// nobody, or by the right to delete a child of the folder `above` it, which lets it be opened to
/// delete it. An open that asks for none of these keeps no other from it. On the systems with file
/// modes no open is kept from a folder so, and it is `true`: a caller that asks there waits for
/// nobody.
pub(super) fn others_may_hold(file: &File, above: Option<&File>) -> io::Result<bool> {
    #[cfg(windows)]
    {
        if rights::read_of(file)?.others & rights::HOLDS != 0 {
            return Ok(true);
        }
        Ok(match above {
            Some(above) => rights::read_of(above)?.others & rights::REMOVES != 0,
            None => false,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (file, above);
        Ok(true)
    }
}

/// Whether the account of the user id `owner` is the user of this process or root.
#[cfg(unix)]
#[must_use]
pub fn owned_by(owner: u32) -> bool {
    owner == database::effective() || owner == 0
}

/// Whether the user or the system owns the folder or the file that the handle `file` holds open,
/// as the judgement of a handle reads its owner: on the systems with file modes the user of this
/// process or root, and on Windows the user, SYSTEM, TrustedInstaller or the Administrators.
pub fn owned_open(file: &File) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        Ok(owned_by(file.metadata()?.uid()))
    }
    #[cfg(windows)]
    {
        Ok(rights::read_of(file)?.owner)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = file;
        Ok(true)
    }
}

/// [`Rule::listed`] of a listed folder, read from the handle `file` that holds it open and not by
/// a path: on Windows no other account may delete it or a child of it either ([`DELETED`]).
pub fn own_open_listed(file: &File, looks: &Looks) -> io::Result<()> {
    #[cfg(unix)]
    {
        own_open_among(file, looks)
    }
    #[cfg(windows)]
    {
        let _ = looks;
        open_takes(rights::read_of(file)?, Some(true))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (file, looks);
        Ok(())
    }
}

/// Whether the rule of a handle on Windows takes what its owner and its DACL say: the rule of a
/// file, and where `folder` is given the rule of a folder read as itself beside it, of the listed
/// folder where it says so ([`itself_takes`]).
#[cfg(windows)]
fn open_takes(read: rights::Read, folder: Option<bool>) -> io::Result<()> {
    if !read.owner || read.others & rights::WRITES != 0 {
        return Err(not_own());
    }
    if let Some(listed) = folder {
        itself_takes(
            rights::Entry {
                read,
                reparse: None,
            },
            listed,
        )
        .map_err(|why| io::Error::new(io::ErrorKind::PermissionDenied, why))?;
    }
    Ok(())
}

/// Whether the folder `folder` has an access ACL, as the check of a group write reads it: the kind
/// of its file system first, and the ACL only where that kind is one that [`keeping_acls`] names,
/// so that `Some(false)` is the word of a file system that keeps its ACLs and shows them. On any
/// other file system it is `None`: a file system of a network or of FUSE may let another user
/// write by rights that the attribute does not show, and an NFSv4 client says that a folder has no
/// such attribute whatever the server holds, by `ENODATA` on some kernels (6.2 to 6.6) and by
/// `ENOTSUP` on later ones, so neither answer is taken there.
#[cfg(unix)]
fn access_acl(place: Place<'_>, users: &dyn Users) -> Option<bool> {
    let kind = users.file_system(place)?;
    if !keeping_acls().contains(&kind) {
        return None;
    }
    users.access_acl(place)
}

/// The kind that OpenZFS gives its file systems in `statfs`, under the name that it gives it: the
/// kernel, which does not hold ZFS, names none.
#[cfg(target_os = "linux")]
const ZFS_SUPER_MAGIC: u32 = 0x2fc1_2fc1;

/// The kinds of the local file systems on which a group write is taken, by the `f_type` that
/// `statfs` gives, under the names that Linux gives them: ext2, ext3 and ext4, which share one kind
/// (`EXT4_SUPER_MAGIC`), xfs, btrfs, tmpfs, f2fs and zfs. Each keeps POSIX ACLs and says through
/// their attribute whether a folder has one; one mounted without ACLs says that it keeps none
/// (`ENOTSUP`), and its modes then hold every right. ZFS keeps them only where its `acltype` is
/// `posixacl`: a ZFS that enforces NFSv4 ACLs (`acltype=nfsv4`, which some storage systems patch
/// their kernel to enforce) says that a folder has no POSIX ACL while an NFSv4 ACL may let another
/// account write, a limit of the check (the module doc). Any other file system is refused a group
/// write, and on a system other than Linux the list is empty.
#[cfg(target_os = "linux")]
pub fn keeping_acls() -> Vec<i64> {
    [
        kind(libc::EXT4_SUPER_MAGIC),
        kind(libc::XFS_SUPER_MAGIC),
        kind(libc::BTRFS_SUPER_MAGIC),
        kind(libc::TMPFS_MAGIC),
        kind(libc::F2FS_SUPER_MAGIC),
        kind(ZFS_SUPER_MAGIC),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The kinds of the file systems on which a group write is taken: on a system other than Linux,
/// none.
#[cfg(not(target_os = "linux"))]
pub fn keeping_acls() -> Vec<i64> {
    Vec::new()
}

/// A kind of file system as the check holds it: the word of `statfs`, whose type differs between
/// the C libraries and the processors, as an `i64`, `None` where it does not fit.
#[cfg(target_os = "linux")]
fn kind(word: impl TryInto<i64>) -> Option<i64> {
    word.try_into().ok()
}

/// Whether the group `gid` is the private group of the user `user`: the user's primary group, of
/// the user's name, which lists no member beside the user and is the primary group of no other
/// account that the user database lists. The look over the accounts comes last, where the rest
/// holds.
#[cfg(unix)]
fn is_private(gid: u32, user: u32, users: &dyn Users) -> bool {
    let (Some((name, primary)), Some((group, members))) = (users.user(user), users.group(gid))
    else {
        return false;
    };
    primary == gid
        && group == name
        && members.iter().all(|member| *member == name)
        && users.another_has_primary(gid, user) == Some(false)
}

/// The users and the groups of the system's user database.
#[cfg(unix)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemUsers;

#[cfg(unix)]
impl Users for SystemUsers {
    fn effective(&self) -> u32 {
        database::effective()
    }

    fn user(&self, uid: u32) -> Option<(String, u32)> {
        database::user(uid)
    }

    fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
        database::group(gid)
    }

    fn file_system(&self, place: Place<'_>) -> Option<i64> {
        database::file_system(place)
    }

    fn access_acl(&self, place: Place<'_>) -> Option<bool> {
        database::access_acl(place)
    }

    fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
        database::another_has_primary(gid, user)
    }

    /// The later change of `/etc/passwd` and `/etc/group` on Linux. An account of a directory
    /// service is in neither. macOS keeps its accounts in another place, which only the system
    /// reads, so it tells nothing there.
    fn accounts_changed(&self) -> Option<u128> {
        #[cfg(target_os = "linux")]
        {
            let changed =
                |file: &str| super::handle::changed(&std::fs::metadata(Path::new(file)).ok()?);
            Some(changed("/etc/passwd")?.max(changed("/etc/group")?))
        }
        #[cfg(not(target_os = "linux"))]
        None
    }

    fn room(&self) -> io::Result<()> {
        database::room()
    }
}

/// The calls of the system that read its user database, and the file system and the access ACL of
/// a folder.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the calls of the system that read the user of this process, its user database, and the file system and the access ACL of a folder, which the standard library does not give"
)]
mod database {
    use std::ffi::CStr;

    use libc::c_char;

    use super::Place;

    /// The extended attribute in which Linux holds the access ACL of a file.
    #[cfg(target_os = "linux")]
    const ACCESS_ACL: &CStr = c"system.posix_acl_access";

    /// The kind of the file system that holds the folder or the file at `place`: the `f_type`
    /// that `statfs` gives of a path, which follows a link as the check's read of the folder does,
    /// or `fstatfs` of a handle. `None` where the call fails.
    #[cfg(target_os = "linux")]
    pub(super) fn file_system(place: Place<'_>) -> Option<i64> {
        use std::os::fd::AsRawFd as _;
        use std::os::unix::ffi::OsStrExt as _;
        // SAFETY: a `statfs` of zeros is a value of the type, its numbers 0, and it is read only
        // after the call wrote it.
        let mut found: libc::statfs = unsafe { std::mem::zeroed() };
        let read = match place {
            Place::Path(folder) => {
                let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
                // SAFETY: the path is a text ended by a zero, the value is of the type that the
                // call writes, and both outlive the call.
                unsafe { libc::statfs(path.as_ptr(), &raw mut found) }
            }
            // SAFETY: the descriptor is open, and the value is of the type that the call writes
            // and outlives it.
            Place::Open(file) => unsafe { libc::fstatfs(file.as_raw_fd(), &raw mut found) },
        };
        if read != 0 {
            return None;
        }
        super::kind(found.f_type)
    }

    /// A system whose file systems this check does not tell apart, macOS among them: the read
    /// fails, and a group write is refused.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn file_system(_place: Place<'_>) -> Option<i64> {
        None
    }

    /// Whether the folder or the file at `place` has an access ACL: the extended attribute that
    /// holds it reads, at the path or through the handle, which asks the system for its size alone.
    /// The system says that it has none where the attribute is not there (`ENODATA`), or where the
    /// file system was mounted without ACLs or the kernel was built without them (`ENOTSUP`), so
    /// that the mode holds every right; any other failure is `None`. The check asks only on a file
    /// system that [`super::keeping_acls`] names, on which those two answers hold: elsewhere an
    /// NFSv4 client gives either whatever the server holds.
    #[cfg(target_os = "linux")]
    pub(super) fn access_acl(place: Place<'_>) -> Option<bool> {
        use std::os::fd::AsRawFd as _;
        use std::os::unix::ffi::OsStrExt as _;
        let size = match place {
            Place::Path(folder) => {
                let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
                // SAFETY: both texts are ended by a zero and outlive the call, and a value of
                // length 0 at a null pointer asks for the size of the attribute alone, so the call
                // writes nothing.
                unsafe {
                    libc::getxattr(path.as_ptr(), ACCESS_ACL.as_ptr(), std::ptr::null_mut(), 0)
                }
            }
            // SAFETY: the descriptor is open, the name is a text ended by a zero that outlives
            // the call, and a value of length 0 at a null pointer asks for the size alone.
            Place::Open(file) => unsafe {
                libc::fgetxattr(
                    file.as_raw_fd(),
                    ACCESS_ACL.as_ptr(),
                    std::ptr::null_mut(),
                    0,
                )
            },
        };
        if size >= 0 {
            return Some(true);
        }
        match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ENODATA | libc::ENOTSUP) => Some(false),
            _ => None,
        }
    }

    /// A system whose ACLs this check does not read, macOS among them: the read fails, and a group
    /// write is refused.
    #[cfg(not(target_os = "linux"))]
    pub(super) fn access_acl(_place: Place<'_>) -> Option<bool> {
        None
    }

    /// The files that a look over the accounts opens at once at the most: a file of the database,
    /// and the sockets of the services that the system asks beside it.
    const ROOM: usize = 8;

    /// Whether the process may open [`ROOM`] more files, by opening the root folder that many
    /// times. An open that fails for another cause says nothing of the room.
    pub(super) fn room() -> std::io::Result<()> {
        let mut held = Vec::with_capacity(ROOM);
        for _ in 0..ROOM {
            match std::fs::File::open("/") {
                Ok(file) => held.push(file),
                Err(error) if super::wanting(&error) => return Err(error),
                Err(_) => break,
            }
        }
        Ok(())
    }

    /// The size of the first buffer of a look-up.
    const BUFFER_FIRST: usize = 1024;

    /// The most bytes of the buffer of one look-up: a group of many members needs a large one.
    const BUFFER_MOST: usize = 1024 * 1024;

    /// The effective user of this process.
    pub(super) fn effective() -> u32 {
        // SAFETY: the call takes nothing, reads the user of the process and cannot fail.
        unsafe { libc::geteuid() }
    }

    /// The name and the primary group of the user `uid`, `None` where the database holds no such
    /// user or the look-up fails.
    pub(super) fn user(uid: u32) -> Option<(String, u32)> {
        let mut size = BUFFER_FIRST;
        loop {
            let mut buffer: Vec<c_char> = vec![0; size];
            // SAFETY: a `passwd` of zeros is a value of the type, its pointers null and its numbers
            // 0, and it is read only after the call wrote it.
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            // SAFETY: each pointer is of a value of this frame that outlives the call, and the
            // length is that of the buffer.
            let error = unsafe {
                libc::getpwuid_r(
                    uid,
                    &raw mut entry,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &raw mut found,
                )
            };
            if error == libc::ERANGE && size < BUFFER_MOST {
                size *= 2;
                continue;
            }
            if error != 0 || found.is_null() || entry.pw_name.is_null() {
                return None;
            }
            // SAFETY: the call pointed the name at a text ended by a zero in the buffer, which
            // lives until the end of this turn of the loop.
            let name = unsafe { CStr::from_ptr(entry.pw_name) };
            return Some((name.to_str().ok()?.to_owned(), entry.pw_gid));
        }
    }

    /// The name and the members of the group `gid`, `None` where the database holds no such group
    /// or the look-up fails.
    pub(super) fn group(gid: u32) -> Option<(String, Vec<String>)> {
        let mut size = BUFFER_FIRST;
        loop {
            let mut buffer: Vec<c_char> = vec![0; size];
            // SAFETY: a `group` of zeros is a value of the type, its pointers null and its numbers
            // 0, and it is read only after the call wrote it.
            let mut entry: libc::group = unsafe { std::mem::zeroed() };
            let mut found: *mut libc::group = std::ptr::null_mut();
            // SAFETY: each pointer is of a value of this frame that outlives the call, and the
            // length is that of the buffer.
            let error = unsafe {
                libc::getgrgid_r(
                    gid,
                    &raw mut entry,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &raw mut found,
                )
            };
            if error == libc::ERANGE && size < BUFFER_MOST {
                size *= 2;
                continue;
            }
            if error != 0 || found.is_null() || entry.gr_name.is_null() {
                return None;
            }
            // SAFETY: the call pointed the name at a text ended by a zero in the buffer, which
            // lives until the end of this turn of the loop.
            let name = unsafe { CStr::from_ptr(entry.gr_name) };
            let mut members = Vec::new();
            let mut at = entry.gr_mem;
            // SAFETY: the call pointed `gr_mem` at a list of pointers in the buffer ended by a null
            // one, each at a text ended by a zero in the buffer.
            while !at.is_null() && !unsafe { *at }.is_null() {
                // SAFETY: as above: `*at` is a member's name, ended by a zero.
                let member = unsafe { CStr::from_ptr(*at) };
                members.push(member.to_str().ok()?.to_owned());
                // SAFETY: the list goes on after a pointer that is not null.
                at = unsafe { at.add(1) };
            }
            return Some((name.to_str().ok()?.to_owned(), members));
        }
    }

    /// The one look over the accounts of the user database at a time in this process: the
    /// database keeps one place of reading for the whole process.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Whether an account of another user than `user` has the group `gid` as its primary group,
    /// by a look over every account that the user database lists, under [`LOOK`], opened at its
    /// start and closed again after it; `None` where the look fails.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    pub(super) fn another_has_primary(gid: u32, user: u32) -> Option<bool> {
        let _one = LOOK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // SAFETY: the call takes nothing and sets the reading of the database at its first
        // account; no other look of this process reads it meanwhile, under the lock.
        unsafe { libc::setpwent() };
        let found = accounts(gid, user);
        // SAFETY: the call takes nothing and closes the database, under the lock.
        unsafe { libc::endpwent() };
        found
    }

    /// The accounts of the database from where its reading stands, until one of another user than
    /// `user` has the primary group `gid`, or the last.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    fn accounts(gid: u32, user: u32) -> Option<bool> {
        let mut size = BUFFER_FIRST;
        let mut buffer: Vec<c_char> = vec![0; size];
        loop {
            // SAFETY: a `passwd` of zeros is a value of the type, its pointers null and its numbers
            // 0, and it is read only after the call wrote it.
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            // SAFETY: each pointer is of a value of this frame that outlives the call, and the
            // length is that of the buffer.
            let error = unsafe {
                libc::getpwent_r(
                    &raw mut entry,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &raw mut found,
                )
            };
            match error {
                0 if !found.is_null() => {
                    if entry.pw_gid == gid && entry.pw_uid != user {
                        return Some(true);
                    }
                }
                libc::ENOENT => return Some(false),
                // The account is read again with a larger buffer: the call keeps its place.
                libc::ERANGE if size < BUFFER_MOST => {
                    size *= 2;
                    buffer = vec![0; size];
                }
                _ => return None,
            }
        }
    }

    /// A system with no look over the accounts of its user database that keeps its place where a
    /// buffer is too small, macOS among them: the look fails, and a group write is refused.
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    pub(super) fn another_has_primary(_gid: u32, _user: u32) -> Option<bool> {
        None
    }
}

/// The owner and the DACL of a folder on Windows, as the check of the path of a listed folder reads
/// them beside the judge of the daemon's home, which counts no right to delete as a write and
/// takes no owner but the user, SYSTEM and the Administrators; and of an entry of the way to it,
/// read as itself, with the tag of its reparse point.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that read the user of this process, the owner and the DACL of a folder, and the reparse tag of an entry, which the standard library does not give"
)]
mod rights {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{
        ERROR_SUCCESS, GENERIC_ALL, GENERIC_EXECUTE, GENERIC_READ, GENERIC_WRITE, HANDLE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
        DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation, GetLengthSid,
        GetTokenInformation, INHERIT_ONLY_ACE, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO,
        FILE_DELETE_CHILD, FILE_EXECUTE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA,
        FileAttributeTagInfo, GetFileInformationByHandleEx, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
    };
    use windows_sys::Win32::System::SystemServices::{
        ACCESS_ALLOWED_ACE_TYPE, ACCESS_ALLOWED_CALLBACK_ACE_TYPE, ACCESS_DENIED_ACE_TYPE,
        ACCESS_DENIED_CALLBACK_ACE_TYPE, ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE,
        ACCESS_DENIED_OBJECT_ACE_TYPE, IO_REPARSE_TAG_MOUNT_POINT, IO_REPARSE_TAG_SYMLINK,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// The rights by which another account removes or renames a folder or what it holds: a delete
    /// of the folder, a delete of a child of it, and every right.
    pub(super) const REMOVES: u32 = DELETE | FILE_DELETE_CHILD | GENERIC_ALL;

    /// The rights by which another account changes who may do what with a folder, and so may take
    /// any right of it: a write of its DACL and of its owner.
    pub(super) const CHANGES: u32 = WRITE_DAC | WRITE_OWNER;

    /// The rights by which another account changes where the path of an entry leads, measured one
    /// by one on NTFS, each on a handle that held it and no other right but the read of the
    /// attributes and the right to wait on the handle, which every open adds and which do nothing
    /// alone: a write of the data, an append of the data (on a folder, an add of a file and of a
    /// folder) and a write of the attributes each make an empty folder a junction, retarget a
    /// junction and remove one, and a delete renames the entry and deletes it. No other right of a
    /// file does any of these. The generic write and every right count with the rights that they
    /// hold; the generic read and the generic execute hold none of them.
    pub(super) const RETARGETS: u32 = FILE_WRITE_DATA
        | FILE_APPEND_DATA
        | FILE_WRITE_ATTRIBUTES
        | DELETE
        | GENERIC_WRITE
        | GENERIC_ALL;

    /// The rights by which another account changes what a file holds or who may, as the judge of
    /// the daemon's home counts them: a write of its data, of its DACL and of its owner, and the
    /// generic rights that hold a write.
    pub(super) const WRITES: u32 =
        FILE_WRITE_DATA | FILE_APPEND_DATA | WRITE_DAC | WRITE_OWNER | GENERIC_WRITE | GENERIC_ALL;

    /// The rights by which another account opens a folder so that it shares it with nobody, and no
    /// other open lists it: the system holds an open against the share mode of another only where
    /// that one asks to read, to write, to execute or to delete, which on a folder are to list it,
    /// to add to it, to traverse it and to delete it. The rights to change who may do what count as
    /// well, as they give any of these.
    pub(super) const HOLDS: u32 = FILE_READ_DATA
        | FILE_EXECUTE
        | FILE_WRITE_DATA
        | FILE_APPEND_DATA
        | DELETE
        | CHANGES
        | GENERIC_READ
        | GENERIC_EXECUTE
        | GENERIC_WRITE
        | GENERIC_ALL;

    /// The tag of a junction, which a mount of a volume in a folder shares.
    pub(super) const MOUNT_POINT: u32 = IO_REPARSE_TAG_MOUNT_POINT;

    /// The tag of a link of the system.
    pub(super) const SYMLINK: u32 = IO_REPARSE_TAG_SYMLINK;

    /// The bit of a reparse tag that says that the reparse point names another entry, as a link
    /// does: what `IsReparseTagNameSurrogate` reads.
    pub(super) const NAME_SURROGATE: u32 = 0x2000_0000;

    /// What the owner and the DACL of a folder say.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Read {
        /// Whether its owner is the user of this process or the system's: SYSTEM, TrustedInstaller
        /// or the Administrators.
        pub(super) owner: bool,
        /// Every right that an ACE that applies to the folder grants to an account other than
        /// those, and every right where the DACL is null or holds an ACE of a type that the read
        /// does not know and that does not deny.
        pub(super) others: u32,
    }

    /// A SID in a buffer of its own, aligned as the calls that read it need.
    pub(super) struct Sid(Vec<u32>);

    impl Sid {
        /// The SID as the calls of Windows take it.
        pub(super) fn as_psid(&self) -> PSID {
            self.0.as_ptr().cast_mut().cast()
        }

        /// The SID of the authority of the NT, `S-1-5-...`, with the parts `parts` after it.
        fn of_nt(parts: &[u32]) -> Self {
            // Its revision, the number of its parts, the authority in six bytes from the highest,
            // and each part in four bytes from the lowest.
            let count = u8::try_from(parts.len()).unwrap_or(u8::MAX);
            let mut bytes = vec![1, count, 0, 0, 0, 0, 0, 5];
            for part in parts {
                bytes.extend(part.to_le_bytes());
            }
            Self(
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|word| u32::from_ne_bytes(*word))
                    .collect(),
            )
        }
    }

    /// The SID of SYSTEM, `S-1-5-18`.
    pub(super) fn system() -> Sid {
        Sid::of_nt(&[18])
    }

    /// The SID of the Administrators of the computer, `S-1-5-32-544`.
    pub(super) fn administrators() -> Sid {
        Sid::of_nt(&[32, 544])
    }

    /// The SID of TrustedInstaller, the service that owns the files of the system, `S-1-5-80-...`.
    pub(super) fn trusted_installer() -> Sid {
        Sid::of_nt(&[
            80,
            956_008_885,
            3_418_522_649,
            1_831_038_044,
            1_853_292_631,
            2_271_478_464,
        ])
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

    /// The accounts whose rights on a folder of the path of a listed folder are the user's own:
    /// the user of this process, SYSTEM, TrustedInstaller and the Administrators.
    pub(super) fn own() -> io::Result<[Sid; 4]> {
        Ok([user()?, system(), trusted_installer(), administrators()])
    }

    /// Whether `sid`, a whole SID, is one of `own`.
    pub(super) fn is_own(sid: PSID, own: &[Sid]) -> bool {
        // SAFETY: both SIDs are whole.
        own.iter()
            .any(|one| unsafe { EqualSid(sid, one.as_psid()) } != 0)
    }

    /// Memory that a call of Windows allocated for its caller, freed when it drops.
    struct Local(*mut c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            // SAFETY: the call that allocated the memory hands it to its caller to free with
            // `LocalFree`, and nothing reads it after the drop.
            unsafe { LocalFree(self.0) };
        }
    }

    /// What the owner and the DACL of the folder `folder` say, read through a handle that may read
    /// its rights alone, which follows a link as the check's other reads do.
    pub(super) fn read(folder: &Path) -> io::Result<Read> {
        let opened = std::fs::OpenOptions::new()
            .access_mode(READ_CONTROL)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(folder)?;
        read_of(&opened)
    }

    /// What an entry of the way to a listed folder is, read as itself and not through it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(super) struct Entry {
        /// What its owner and its DACL say.
        pub(super) read: Read,
        /// The tag of its reparse point, where it is one: a junction, a link of the system, or a
        /// reparse point of another kind.
        pub(super) reparse: Option<u32>,
    }

    /// What the entry `entry` is, opened as itself with `FILE_FLAG_OPEN_REPARSE_POINT`, so that a
    /// junction or a link is read and not what it leads to.
    pub(super) fn entry(entry: &Path) -> io::Result<Entry> {
        let opened = std::fs::OpenOptions::new()
            .access_mode(READ_CONTROL | FILE_READ_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(entry)?;
        let read = read_of(&opened)?;
        let mut tag = FILE_ATTRIBUTE_TAG_INFO::default();
        let size = u32::try_from(size_of::<FILE_ATTRIBUTE_TAG_INFO>()).map_err(io::Error::other)?;
        // SAFETY: the handle is open with the right to read its attributes, and the call writes
        // one `FILE_ATTRIBUTE_TAG_INFO` into `tag`, of `size` bytes.
        let given = unsafe {
            GetFileInformationByHandleEx(
                opened.as_raw_handle(),
                FileAttributeTagInfo,
                (&raw mut tag).cast(),
                size,
            )
        };
        if given == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Entry {
            read,
            reparse: (tag.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0)
                .then_some(tag.ReparseTag),
        })
    }

    /// What the owner and the DACL of the file that `opened` holds open say.
    pub(super) fn read_of(opened: &std::fs::File) -> io::Result<Read> {
        let own = own()?;
        let mut owner: PSID = ptr::null_mut();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: the handle is open with the right to read its rights; the owner and the DACL
        // point into the descriptor that the call allocates, which `Local` frees once they are
        // read.
        let read = unsafe {
            GetSecurityInfo(
                opened.as_raw_handle(),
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
        Ok(Read {
            owner: !owner.is_null() && is_own(owner, &own),
            // A DACL that is null lets everyone do all.
            others: if dacl.is_null() {
                u32::MAX
            } else {
                granted(dacl, &own)?
            },
        })
    }

    /// Every right that an ACE of `dacl` that applies to its folder grants to an account other
    /// than those of `own`. An ACE that applies only to what is made in the folder, and an ACE
    /// that denies, are passed over; an ACE of a type that the read does not know grants all.
    fn granted(dacl: *const ACL, own: &[Sid]) -> io::Result<u32> {
        let mut size = ACL_SIZE_INFORMATION::default();
        let length = u32::try_from(size_of::<ACL_SIZE_INFORMATION>()).map_err(io::Error::other)?;
        // SAFETY: the DACL is whole, and the call writes its sizes into `size`, of `length` bytes.
        if unsafe { GetAclInformation(dacl, (&raw mut size).cast(), length, AclSizeInformation) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut others = 0;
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
                    if !is_own(sid, own) {
                        others |= mask;
                    }
                }
                ACCESS_DENIED_ACE_TYPE
                | ACCESS_DENIED_OBJECT_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_ACE_TYPE
                | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => {}
                _ => others = u32::MAX,
            }
        }
        Ok(others)
    }
}

/// The file of the list of a harness in a home.
pub fn list_file(home: &Path, harness: &str) -> PathBuf {
    home.join(FOLDER).join(harness)
}

/// The folders on the list of a harness, in the order they were added. A home with no list has
/// none.
pub fn listed(home: &Path, harness: &str) -> io::Result<Vec<PathBuf>> {
    #[cfg(test)]
    super::handle::open::one_more()?;
    let text = match read_own(&list_file(home, harness), LIST_MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let text = String::from_utf8(text).map_err(|_| not_utf8())?;
    let mut folders: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if !line.is_empty() && !folders.iter().any(|folder| folder.as_os_str() == line) {
            folders.push(PathBuf::from(line));
        }
    }
    Ok(folders)
}

/// The most that a change of the list waits for its lock, which another holds for the time of one
/// read and one write: past it something holds the lock that does not end.
const LOCK_MOST: Duration = Duration::from_secs(10);

/// The lock of the list of a harness, for as long as the file is held: an empty file beside the
/// list, since the list itself is another file after each write. Where another holds it for `most`,
/// it is an error of the kind `TimedOut`.
fn changing(home: &Path, harness: &str, most: Duration) -> io::Result<File> {
    make_own_folder(&home.join(FOLDER))?;
    let path = home.join(FOLDER).join(format!("{harness}.lock"));
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)?;
    match lock.try_lock() {
        Ok(()) => return Ok(lock),
        Err(TryLockError::WouldBlock) => {}
        Err(TryLockError::Error(error)) => return Err(error),
    }
    // No system bounds the wait for a lock of a file. The thread of a wait that was given up ends once
    // the lock is free, and lets go of it at once, since nobody receives it.
    let (sent, came) = mpsc::channel();
    std::thread::spawn(move || {
        let locked = lock.lock().map(|()| lock);
        let _ = sent.send(locked);
    });
    came.recv_timeout(most).unwrap_or_else(|_| {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!(
                "another program holds the lock {} of the list of folders to import, and did not let go of it within {} s",
                path.display(),
                most.as_secs()
            ),
        ))
    })
}

/// Adds a folder to the list of a harness, where it is not on it. It says whether it added it.
/// The folder is written as its absolute path, and the list written again whole.
pub fn add(home: &Path, harness: &str, folder: &Path) -> io::Result<bool> {
    let folder = std::path::absolute(folder)?;
    let Some(line) = folder.to_str().filter(|line| !line.contains(['\n', '\r'])) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a folder whose path is not UTF-8, or holds the end of a line, cannot be listed",
        ));
    };
    let _changing = changing(home, harness, LOCK_MOST)?;
    let mut text = String::new();
    for listed in listed(home, harness)? {
        if listed == folder {
            return Ok(false);
        }
        // A folder on the list came from a line of UTF-8.
        text.push_str(&listed.to_string_lossy());
        text.push('\n');
    }
    text.push_str(line);
    text.push('\n');
    if text.len() > LIST_MOST {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the list of folders to import would be longer than {LIST_MOST} bytes"),
        ));
    }
    write_own(&list_file(home, harness), text.as_bytes())?;
    Ok(true)
}

/// Takes a folder off the list of a harness: the line that is its absolute path as [`add`] wrote it,
/// and no other spelling of it. It says whether there was one. Every other line stays byte for
/// byte, and a list that loses its last line stays as an empty file. A list that does not read is an
/// error, and is left as it is.
pub fn remove(home: &Path, harness: &str, folder: &Path) -> io::Result<bool> {
    let folder = std::path::absolute(folder)?;
    let file = list_file(home, harness);
    if !file.try_exists()? {
        return Ok(false);
    }
    let _changing = changing(home, harness, LOCK_MOST)?;
    let text = String::from_utf8(read_own(&file, LIST_MOST)?).map_err(|_| not_utf8())?;
    let left: String = text
        .split_inclusive('\n')
        .filter(|line| {
            let line = line.strip_suffix('\n').unwrap_or(line);
            folder.as_os_str() != line.strip_suffix('\r').unwrap_or(line)
        })
        .collect();
    if left.len() == text.len() {
        return Ok(false);
    }
    write_own(&file, left.as_bytes())?;
    Ok(true)
}

/// The error of a list that is no text.
fn not_utf8() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the list of folders to import is not UTF-8",
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::NotOwn;

    #[test]
    fn a_folder_is_listed_once() {
        let home = Home::new("import-folders").unwrap();
        let projects = home.folder().join("projects");
        let other = home.folder().join("other");
        assert_eq!(
            listed(home.folder(), "claude-code").unwrap(),
            Vec::<PathBuf>::new()
        );
        assert!(add(home.folder(), "claude-code", &projects).unwrap());
        assert!(!add(home.folder(), "claude-code", &projects).unwrap());
        assert!(add(home.folder(), "claude-code", &other).unwrap());
        assert!(
            !add(home.folder(), "claude-code", &projects.join(".")).unwrap(),
            "a spelling that the absolute path makes the same is listed once"
        );
        assert_eq!(
            listed(home.folder(), "claude-code").unwrap(),
            [
                std::path::absolute(&projects).unwrap(),
                std::path::absolute(&other).unwrap()
            ]
        );
        assert_eq!(
            listed(home.folder(), "another").unwrap(),
            Vec::<PathBuf>::new(),
            "each harness has a list of its own"
        );
        let text = fs::read_to_string(list_file(home.folder(), "claude-code")).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(!text.contains('\r'));
    }

    /// A folder that is taken off the list is the one line of that path, and every other line stays
    /// byte for byte, also one that a person wrote.
    #[test]
    fn a_folder_is_taken_off_the_list_and_no_other_line_changes() {
        let home = Home::new("import-folders-remove").unwrap();
        let at = |name: &str| std::path::absolute(home.folder().join(name)).unwrap();
        let (one, two) = (at("one"), at("two"));
        assert!(!remove(home.folder(), "claude-code", &one).unwrap());
        assert!(
            !home.folder().join(FOLDER).exists(),
            "a home that lists nothing gets no list"
        );
        assert!(add(home.folder(), "claude-code", &one).unwrap());
        let file = list_file(home.folder(), "claude-code");
        let write = |text: &str| write_own(&file, text.as_bytes()).unwrap();
        let read = || fs::read_to_string(&file).unwrap();
        let (one_line, two_line) = (one.display(), two.display());
        write(&format!(
            "{two_line}\r\n\n{one_line}\n{one_line}{0}below\n{two_line}\n{one_line}\r\n{one_line}s",
            std::path::MAIN_SEPARATOR
        ));
        for other in [home.folder().to_path_buf(), one.join("other"), at("ONE")] {
            let before = read();
            assert!(!remove(home.folder(), "claude-code", &other).unwrap());
            assert_eq!(read(), before, "{}", other.display());
        }
        assert!(remove(home.folder(), "claude-code", &one).unwrap());
        assert_eq!(
            read(),
            format!(
                "{two_line}\r\n\n{one_line}{0}below\n{two_line}\n{one_line}s",
                std::path::MAIN_SEPARATOR
            )
        );
        assert!(!remove(home.folder(), "claude-code", &one).unwrap());
        write(&format!("{one_line}\n"));
        assert!(remove(home.folder(), "claude-code", &one.join(".")).unwrap());
        assert_eq!(read(), "", "an empty list stays as an empty file");
        assert!(listed(home.folder(), "claude-code").unwrap().is_empty());
        assert!(add(home.folder(), "claude-code", &two).unwrap());
        assert_eq!(read(), format!("{two_line}\n"));
    }

    #[test]
    fn a_list_that_does_not_read_is_never_written_anew() {
        let home = Home::new("import-folders-unread").unwrap();
        let folder = home.folder().join("projects");
        assert!(add(home.folder(), "claude-code", &folder).unwrap());
        let file = list_file(home.folder(), "claude-code");
        let mut bytes = fs::read(&file).unwrap();
        bytes.extend_from_slice(b"\xff\n");
        write_own(&file, &bytes).unwrap();
        assert!(remove(home.folder(), "claude-code", &folder).is_err());
        assert!(add(home.folder(), "claude-code", &home.folder().join("other")).is_err());
        assert_eq!(fs::read(&file).unwrap(), bytes);
    }

    /// Some add and some take away at one moment, each a folder of its own: no line is lost, and none
    /// comes back.
    #[test]
    fn those_who_change_the_list_at_one_moment_lose_no_line() {
        const EACH: usize = 12;
        let home = Home::new("import-folders-at-once").unwrap();
        let at = |name: String| std::path::absolute(home.folder().join(name)).unwrap();
        for n in 0..EACH {
            assert!(add(home.folder(), "claude-code", &at(format!("old-{n}"))).unwrap());
        }
        let start = std::sync::Barrier::new(4);
        std::thread::scope(|scope| {
            for of in 0..4 {
                let (start, at, home) = (&start, &at, home.folder());
                scope.spawn(move || {
                    start.wait();
                    for n in 0..EACH {
                        if of > 0 {
                            assert!(
                                add(home, "claude-code", &at(format!("new-{of}-{n}"))).unwrap()
                            );
                        } else {
                            assert!(remove(home, "claude-code", &at(format!("old-{n}"))).unwrap());
                        }
                    }
                });
            }
        });
        let mut left = listed(home.folder(), "claude-code").unwrap();
        left.sort();
        let mut new: Vec<PathBuf> = (1..4)
            .flat_map(|of| (0..EACH).map(move |n| format!("new-{of}-{n}")))
            .map(at)
            .collect();
        new.sort();
        assert_eq!(left, new);
    }

    /// Whoever holds the lock and does not let go of it hangs nobody: the wait ends with an error that
    /// names the lock.
    #[test]
    fn the_wait_for_the_lock_of_the_list_has_a_bound() {
        let home = Home::new("import-folders-lock").unwrap();
        let held = changing(home.folder(), "claude-code", Duration::ZERO).unwrap();
        let error = changing(home.folder(), "claude-code", Duration::ZERO).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(error.to_string().contains("claude-code.lock"), "{error}");
        changing(home.folder(), "another", Duration::ZERO).expect("each harness has its own");
        drop(held);
        assert!(add(home.folder(), "claude-code", &home.folder().join("one")).unwrap());
    }

    /// The list is written as the daemon writes its own files, so the reader of its own files
    /// takes it, on every system; and a list that is not a plain file is not read.
    #[test]
    fn the_list_is_a_file_of_the_users_own() {
        let home = Home::new("import-folders-own").unwrap();
        let projects = home.folder().join("projects");
        assert!(add(home.folder(), "claude-code", &projects).unwrap());
        let file = list_file(home.folder(), "claude-code");
        assert_eq!(
            read_own(&file, LIST_MOST).unwrap(),
            format!("{}\n", std::path::absolute(&projects).unwrap().display()).into_bytes()
        );
        fs::create_dir_all(list_file(home.folder(), "another")).unwrap();
        assert!(
            listed(home.folder(), "another").is_err(),
            "a list that is a folder is not read"
        );
    }

    /// A list that others may change is not taken, nor added to: whoever may change it decides what
    /// the daemon reads. Others may change it by its mode on the systems that have file modes, and
    /// by its DACL on Windows.
    #[test]
    fn a_list_that_others_may_change_is_refused() {
        let home = Home::new("import-folders-others").unwrap();
        assert!(
            add(
                home.folder(),
                "claude-code",
                &home.folder().join("projects")
            )
            .unwrap()
        );
        let file = list_file(home.folder(), "claude-code");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o622)).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let own = format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", acl::user_text());
            acl::set_dacl(&file, &format!("{own}(A;;FW;;;BU)"));
        }
        let refused = listed(home.folder(), "claude-code").unwrap_err();
        assert_eq!(NotOwn::of(&refused), Some(NotOwn::Writable), "{refused}");
        let refused = add(home.folder(), "claude-code", &home.folder().join("other")).unwrap_err();
        assert_eq!(NotOwn::of(&refused), Some(NotOwn::Writable), "{refused}");
    }

    /// A folder to import is the user's own, and no one else may write it: one that others may
    /// write into is refused, on the systems with file modes by its mode, and on Windows by its
    /// DACL, and the same folder made the user's alone again is taken.
    #[test]
    fn a_folder_that_others_may_write_into_is_refused() {
        let home = Home::new("import-folders-own-folder").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
            own(&folder).unwrap();
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();
            let refused = own(&folder).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
            own(&folder).unwrap();
        }
        #[cfg(windows)]
        {
            use crate::daemon::home::testing::acl;
            let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
            acl::set_dacl(&folder, &mine);
            own(&folder).unwrap();
            acl::set_dacl(&folder, &format!("{mine}(A;OICI;FW;;;BU)"));
            let refused = own(&folder).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
            acl::set_dacl(&folder, &format!("{mine}(A;OICI;FR;;;BU)"));
            own(&folder).unwrap();
        }
        assert_eq!(
            own(&home.folder().join("none")).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    /// The users of a test of the folders: the user `dana`, the owner of the folder, whose primary
    /// group is `primary`, and the group of the folder, of the name and the members given. A group
    /// write is taken on Linux alone, so the tests that take one run there.
    #[cfg(target_os = "linux")]
    struct Given {
        user: u32,
        primary: u32,
        gid: u32,
        group: &'static str,
        members: &'static [&'static str],
        /// The kind of the folder's file system, or a read that fails.
        file_system: Option<i64>,
        /// What the read of the folder's access ACL finds: one, none, or a read that fails.
        acl: Option<bool>,
        /// The reads of the folder's access ACL that the check made.
        acl_reads: std::cell::Cell<u32>,
        /// What the look over the accounts finds: another user's account of the primary group
        /// `gid`, none, or a look that fails.
        another: Option<bool>,
    }

    /// [`own_among`] of the folder `folder`, held to agree with [`own_open_among`] of a handle of
    /// it as the walk opens one ([`super::super::handle`]): the judgement of a handle gives what
    /// the judgement by path gives, a refusal in the same words.
    #[cfg(target_os = "linux")]
    fn own_both(folder: &Path, users: &dyn Users) -> io::Result<()> {
        let by_path = own_among(folder, users);
        let handle = super::super::handle::Handle::listed(folder).unwrap();
        let by_handle = own_open_among(handle.file(), users);
        let said = |judged: &io::Result<()>| {
            judged
                .as_ref()
                .map_err(|why| (why.kind(), why.to_string()))
                .copied()
        };
        assert_eq!(said(&by_path), said(&by_handle), "{}", folder.display());
        by_path
    }

    /// The kind of ext4, a file system that keeps its ACLs.
    #[cfg(target_os = "linux")]
    fn ext4() -> Option<i64> {
        kind(libc::EXT4_SUPER_MAGIC)
    }

    #[cfg(target_os = "linux")]
    impl Users for Given {
        fn effective(&self) -> u32 {
            self.user
        }

        fn user(&self, uid: u32) -> Option<(String, u32)> {
            (uid == self.user).then(|| ("dana".to_owned(), self.primary))
        }

        fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
            (gid == self.gid).then(|| {
                let members = self.members.iter().map(|member| (*member).to_owned());
                (self.group.to_owned(), members.collect())
            })
        }

        fn file_system(&self, _place: Place<'_>) -> Option<i64> {
            self.file_system
        }

        fn access_acl(&self, _place: Place<'_>) -> Option<bool> {
            self.acl_reads.set(self.acl_reads.get() + 1);
            self.acl
        }

        fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
            assert_eq!(user, self.user, "the look is of the user's group");
            if gid == self.gid {
                self.another
            } else {
                Some(false)
            }
        }
    }

    /// The accounts of `given`, where the process has no room for a look over them at the ask
    /// `at`, counted from none.
    #[cfg(target_os = "linux")]
    struct Crowded {
        given: Given,
        at: u32,
        asked: std::cell::Cell<u32>,
    }

    #[cfg(target_os = "linux")]
    impl Users for Crowded {
        fn effective(&self) -> u32 {
            self.given.effective()
        }

        fn user(&self, uid: u32) -> Option<(String, u32)> {
            self.given.user(uid)
        }

        fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
            self.given.group(gid)
        }

        fn file_system(&self, place: Place<'_>) -> Option<i64> {
            self.given.file_system(place)
        }

        fn access_acl(&self, place: Place<'_>) -> Option<bool> {
            self.given.access_acl(place)
        }

        fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
            self.given.another_has_primary(gid, user)
        }

        fn room(&self) -> io::Result<()> {
            let asked = self.asked.replace(self.asked.get() + 1);
            if asked == self.at {
                return Err(io::Error::from_raw_os_error(libc::EMFILE));
            }
            Ok(())
        }
    }

    /// Where the process has no room for the files that a look over the accounts opens, the check of
    /// a folder that its group may write gives that want and no refusal: before the look, and
    /// after one that found the group shared, which it may have done for want of room. The looks
    /// that the importer keeps ask as well.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_look_over_the_accounts_without_room_refuses_no_folder() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-room").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o775)).unwrap();
        let metadata = fs::metadata(&folder).unwrap();
        let crowded = |members: &'static [&'static str], at: u32| Crowded {
            given: Given {
                user: metadata.uid(),
                primary: metadata.gid(),
                gid: metadata.gid(),
                group: "dana",
                members,
                file_system: ext4(),
                acl: Some(false),
                acl_reads: std::cell::Cell::new(0),
                another: Some(false),
            },
            at,
            asked: std::cell::Cell::new(0),
        };
        let handle = super::super::handle::Handle::listed(&folder).unwrap();
        /// A judgement by the accounts that it is given.
        type Check<'a> = &'a dyn Fn(&dyn Users) -> io::Result<()>;
        let checks: [Check<'_>; 3] = [
            &|users| own_among(&folder, users),
            &|users| own_open_among(handle.file(), users),
            &|users| above_among(&folder, users),
        ];
        for check in checks {
            for (members, at, wants) in [
                (&[][..], 0, true),
                (&[][..], 9, false),
                (&["eli"][..], 0, true),
                (&["eli"][..], 1, true),
                (&["eli"][..], 9, false),
            ] {
                for judged in [
                    check(&crowded(members, at)),
                    check(&Looks::of(Box::new(crowded(members, at)))),
                ] {
                    let said = judged.as_ref().map_err(ToString::to_string);
                    match &judged {
                        Err(error) if wants => {
                            assert!(wanting(error), "{members:?} {at}: {said:?}")
                        }
                        Err(error) => assert_eq!(error.to_string(), GROUP_WRITE),
                        Ok(()) => assert!(!wants && members.is_empty(), "{members:?} {at}"),
                    }
                }
            }
        }
        database::room().unwrap();
    }

    /// D30, finding N2 of the narrow check of B13. On the systems with file modes, a folder that
    /// its group may write is the user's own where the group is the user's private group: the
    /// user's primary group, of the user's name, listing no member beside the user and the primary
    /// group of no other user's account, as a mask of `002` makes a folder where each user has a
    /// group of their own. A group that other users share as members, a group that another account
    /// has as its primary group, a group of which the look over the accounts fails, a group of
    /// another name, a group that is not the user's primary one and one that the system does not
    /// know are refused, and so is a folder that every user may write.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_that_only_the_users_private_group_may_write_is_the_users_own() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-group").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o775)).unwrap();
        let metadata = fs::metadata(&folder).unwrap();
        let given = |group: &'static str, members: &'static [&'static str], primary: u32| Given {
            user: metadata.uid(),
            primary,
            gid: metadata.gid(),
            group,
            members,
            file_system: ext4(),
            acl: Some(false),
            acl_reads: std::cell::Cell::new(0),
            another: Some(false),
        };
        let gid = metadata.gid();
        own_both(&folder, &given("dana", &[], gid)).unwrap();
        own_both(&folder, &given("dana", &["dana"], gid)).unwrap();
        for shared in [
            given("dana", &["dana", "lee"], gid),
            given("staff", &[], gid),
            given("dana", &[], gid.wrapping_add(1)),
            Given {
                gid: gid.wrapping_add(1),
                ..given("dana", &[], gid)
            },
            Given {
                another: Some(true),
                ..given("dana", &[], gid)
            },
            Given {
                another: None,
                ..given("dana", &[], gid)
            },
        ] {
            let refused = own_both(&folder, &shared).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();
        let refused = own_both(&folder, &given("dana", &[], gid)).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        own_both(&folder, &given("staff", &["dana", "lee"], gid)).unwrap();
    }

    /// D33, finding F1 of the second narrow check of B13. An ACL that names a user or a group
    /// shows its mask in the bits of the folder's group, so a folder that its group may write by
    /// its mode is the user's own only where the system says that it has no access ACL: a folder
    /// of the user's private group that has an ACL is refused, and so is one whose ACL does not
    /// read. A folder whose mode shows no write but its owner's is the user's own whatever its ACL,
    /// as the mask holds every entry that names a user or a group.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_group_write_is_taken_only_where_the_folder_has_no_access_acl() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-acl").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o775)).unwrap();
        let metadata = fs::metadata(&folder).unwrap();
        let private = |acl: Option<bool>| Given {
            user: metadata.uid(),
            primary: metadata.gid(),
            gid: metadata.gid(),
            group: "dana",
            members: &[],
            file_system: ext4(),
            acl,
            acl_reads: std::cell::Cell::new(0),
            another: Some(false),
        };
        own_both(&folder, &private(Some(false))).unwrap();
        for acl in [Some(true), None] {
            let refused = own_both(&folder, &private(acl)).unwrap_err();
            assert_eq!(
                refused.kind(),
                io::ErrorKind::PermissionDenied,
                "{acl:?}: {refused}"
            );
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        for acl in [Some(true), None] {
            own_both(&folder, &private(acl)).unwrap();
        }
    }

    /// D33. The read of the access ACL of a folder on Linux: a folder with no ACL has none, a
    /// folder given an ACL that names a user has one, shows the ACL's mask in the bits of its group
    /// and is refused a group write by the user's private group, and a folder that is not there
    /// does not read. The ACL is written as the extended attribute that holds it, so the test needs
    /// no program of the system; where the file system of the temporary folder holds no ACL, the
    /// test says so and holds the read of a folder with none alone.
    #[cfg(target_os = "linux")]
    #[test]
    #[allow(
        unsafe_code,
        reason = "the calls of the system that give a folder an access ACL and take it off again, which the standard library does not give"
    )]
    fn the_access_acl_of_a_folder_is_read_from_the_system() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt as _;
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-acl-system").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(SystemUsers.access_acl(Place::Path(&folder)), Some(false));
        assert_eq!(
            SystemUsers.access_acl(Place::Open(&File::open(&folder).unwrap())),
            Some(false)
        );
        assert_eq!(
            SystemUsers.access_acl(Place::Path(&home.folder().join("none"))),
            None,
            "a folder that is not there does not read"
        );
        let metadata = fs::metadata(&folder).unwrap();
        // The ACL `user::rwx user:<the user>:rwx group::r-x mask::rwx other::r-x` in the form of
        // its attribute: its version, and then the tag, the rights and the id of each entry.
        let mut acl = 2_u32.to_le_bytes().to_vec();
        for (tag, rights, id) in [
            (0x01_u16, 7_u16, u32::MAX),
            (0x02, 7, metadata.uid()),
            (0x04, 5, u32::MAX),
            (0x10, 7, u32::MAX),
            (0x20, 5, u32::MAX),
        ] {
            acl.extend(tag.to_le_bytes());
            acl.extend(rights.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let path = CString::new(folder.as_os_str().as_bytes()).unwrap();
        let name = c"system.posix_acl_access";
        // SAFETY: both texts are ended by a zero, the value is of the length given, and each
        // outlives the call.
        let set = unsafe {
            libc::setxattr(
                path.as_ptr(),
                name.as_ptr(),
                acl.as_ptr().cast(),
                acl.len(),
                0,
            )
        };
        if set != 0 {
            let error = io::Error::last_os_error();
            assert_eq!(error.raw_os_error(), Some(libc::ENOTSUP), "{error}");
            eprintln!("the file system of the temporary folder holds no ACL: no ACL is given");
            return;
        }
        assert_eq!(
            fs::metadata(&folder).unwrap().mode() & 0o777,
            0o775,
            "the bits of the group show the mask of the ACL"
        );
        assert_eq!(SystemUsers.access_acl(Place::Path(&folder)), Some(true));
        assert_eq!(
            SystemUsers.access_acl(Place::Open(&File::open(&folder).unwrap())),
            Some(true)
        );
        let private = Given {
            user: metadata.uid(),
            primary: metadata.gid(),
            gid: metadata.gid(),
            group: "dana",
            members: &[],
            file_system: ext4(),
            acl: SystemUsers.access_acl(Place::Path(&folder)),
            acl_reads: std::cell::Cell::new(0),
            another: Some(false),
        };
        let refused = own_both(&folder, &private).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied, "{refused}");
        // SAFETY: both texts are ended by a zero and outlive the call.
        let removed = unsafe { libc::removexattr(path.as_ptr(), name.as_ptr()) };
        assert_eq!(removed, 0, "{}", io::Error::last_os_error());
        assert_eq!(SystemUsers.access_acl(Place::Path(&folder)), Some(false));
        let private = Given {
            acl: SystemUsers.access_acl(Place::Path(&folder)),
            ..private
        };
        own_both(&folder, &private).unwrap();
    }

    /// D39, finding F2 of the third narrow check of B13. A group write is taken only on a local
    /// file system that keeps its ACLs and shows them: on any other, and where the kind of the file
    /// system does not read, the check asks nothing of the ACL and refuses the folder with
    /// [`GROUP_WRITE`], though the read of the ACL would find none, as an NFSv4 client says; on
    /// each file system of the list it goes on to the read of the ACL, and takes the folder of the
    /// user's private group only where the read finds none.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_group_write_is_taken_only_on_a_file_system_that_keeps_its_acls() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-file-system").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o775)).unwrap();
        let metadata = fs::metadata(&folder).unwrap();
        let private = |file_system: Option<i64>, acl: Option<bool>| Given {
            user: metadata.uid(),
            primary: metadata.gid(),
            gid: metadata.gid(),
            group: "dana",
            members: &[],
            file_system,
            acl,
            acl_reads: std::cell::Cell::new(0),
            another: Some(false),
        };
        let others = [
            libc::NFS_SUPER_MAGIC,
            libc::FUSE_SUPER_MAGIC,
            libc::SMB_SUPER_MAGIC,
            libc::OVERLAYFS_SUPER_MAGIC,
            libc::ECRYPTFS_SUPER_MAGIC,
            0,
        ]
        .map(kind);
        for other in others.into_iter().chain([None]) {
            let given = private(other, Some(false));
            let refused = own_both(&folder, &given).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, GROUP_WRITE.to_owned()),
                "{other:?}"
            );
            assert_eq!(given.acl_reads.get(), 0, "{other:?}: the ACL is not read");
        }
        let kept = keeping_acls();
        assert_eq!(kept.len(), 6, "{kept:?}");
        for local in kept {
            let given = private(Some(local), Some(false));
            own_both(&folder, &given).unwrap();
            assert_eq!(
                given.acl_reads.get(),
                2,
                "{local:#x}: the ACL is read, by the path and through the handle"
            );
            for acl in [Some(true), None] {
                let refused = own_both(&folder, &private(Some(local), acl)).unwrap_err();
                assert_eq!(refused.to_string(), GROUP_WRITE, "{local:#x} {acl:?}");
            }
        }
    }

    /// D39. The kind of a file system as Linux gives it: a tmpfs that the system mounts gives the
    /// kind of tmpfs, the folder of the test gives the kind of the file system that its mount
    /// names, or one that the list does not hold where the list does not name that file system,
    /// and a folder that is not there does not read. The mounts are read from the table of the
    /// process, in which a later mount at a place covers an earlier one.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_kind_of_a_file_system_is_read_from_the_system() {
        let home = Home::new("import-folders-kind").unwrap();
        let folder = home.folder().join("projects");
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(
            SystemUsers.file_system(Place::Path(&home.folder().join("none"))),
            None
        );
        let table = fs::read_to_string("/proc/self/mounts").unwrap();
        // The place and the file system of each mount, where the place has no escaped sign.
        let mounts: Vec<(PathBuf, &str)> = table
            .lines()
            .filter_map(|line| {
                let mut words = line.split(' ').skip(1);
                let (place, file_system) = (words.next()?, words.next()?);
                (!place.contains('\\')).then(|| (PathBuf::from(place), file_system))
            })
            .collect();
        let named = |name: &str| match name {
            "ext2" | "ext3" | "ext4" => kind(libc::EXT4_SUPER_MAGIC),
            "xfs" => kind(libc::XFS_SUPER_MAGIC),
            "btrfs" => kind(libc::BTRFS_SUPER_MAGIC),
            "tmpfs" => kind(libc::TMPFS_MAGIC),
            "f2fs" => kind(libc::F2FS_SUPER_MAGIC),
            "zfs" => kind(ZFS_SUPER_MAGIC),
            _ => None,
        };
        match mounts
            .iter()
            .find(|(place, name)| *name == "tmpfs" && place.is_dir())
        {
            Some((place, _)) => assert_eq!(
                SystemUsers.file_system(Place::Path(place)),
                kind(libc::TMPFS_MAGIC),
                "{}",
                place.display()
            ),
            None => eprintln!("the system mounts no tmpfs: the test holds the folder of the test"),
        }
        let at = fs::canonicalize(&folder).unwrap();
        // The deepest mount that holds the folder, and of two at one place the later.
        let (place, name) = mounts
            .iter()
            .filter(|(place, _)| at.starts_with(place))
            .max_by_key(|(place, _)| place.components().count())
            .unwrap();
        let found = SystemUsers.file_system(Place::Path(&folder));
        assert_eq!(
            SystemUsers.file_system(Place::Open(&File::open(&folder).unwrap())),
            found
        );
        match named(name) {
            Some(expected) => assert_eq!(found, Some(expected), "{name} at {}", place.display()),
            None => {
                let found = found.unwrap();
                assert!(!keeping_acls().contains(&found), "{name}: {found:#x}");
            }
        }
    }

    /// The rule of a test of the folders of a path: it refuses the listed folder where it is told
    /// to, refuses each folder above that it names, gives a canonical path of its own, and keeps
    /// the folders above that it was asked of, in their order; and of the entries of the way, it
    /// gives the target of each link that it names, refuses each entry that it names, and keeps the
    /// entries that it was asked of, in their order.
    #[derive(Default)]
    struct Judged {
        listed: bool,
        refused: Vec<PathBuf>,
        canonical: PathBuf,
        asked: std::cell::RefCell<Vec<PathBuf>>,
        links: Vec<(PathBuf, PathBuf)>,
        refused_entries: Vec<PathBuf>,
        entries: std::cell::RefCell<Vec<PathBuf>>,
    }

    impl Rule for Judged {
        fn listed(&self, _folder: &Path) -> io::Result<()> {
            if self.listed { Ok(()) } else { Err(not_own()) }
        }

        fn above(&self, folder: &Path) -> io::Result<()> {
            self.asked.borrow_mut().push(folder.to_owned());
            if self.refused.iter().any(|refused| refused == folder) {
                return Err(above());
            }
            Ok(())
        }

        fn entry(&self, entry: &Path) -> io::Result<Option<PathBuf>> {
            self.entries.borrow_mut().push(entry.to_owned());
            if self.refused_entries.iter().any(|refused| refused == entry) {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, ENTRY));
            }
            Ok(self
                .links
                .iter()
                .find(|(link, _)| link == entry)
                .map(|(_, target)| target.clone()))
        }

        fn canonical(&self, _folder: &Path) -> io::Result<PathBuf> {
            Ok(self.canonical.clone())
        }
    }

    /// D44, finding F4 of the narrow check of the fifth round of B13, through the seam of the
    /// rule, on every system. A listed folder is taken only where every folder above it, up to the
    /// root, on its path as listed and on its canonical path, passes the rule, each asked once and
    /// the listed path first; a folder above that fails, on either path and the root among them,
    /// refuses the listed folder with an error that names it, and nothing above it is asked. A
    /// listed folder that fails is refused before any folder above it is asked.
    #[test]
    fn a_listed_folder_is_refused_where_a_folder_above_it_fails() {
        let home = Home::new("import-folders-above-seam").unwrap();
        let base = std::path::absolute(home.folder()).unwrap();
        let listed = base.join("one").join("two").join("projects");
        let canonical = base.join("real").join("projects");
        let judged = |listed_passes: bool, refused: &[&Path]| Judged {
            listed: listed_passes,
            refused: refused.iter().map(|path| path.to_path_buf()).collect(),
            canonical: canonical.clone(),
            ..Judged::default()
        };
        let every = judged(true, &[]);
        own_listed_by(&listed, &every).unwrap();
        let mut expected: Vec<PathBuf> = listed.ancestors().skip(1).map(Path::to_owned).collect();
        expected.push(base.join("real"));
        assert_eq!(
            every.asked.into_inner(),
            expected,
            "each folder above, once"
        );
        let root = listed.ancestors().last().unwrap().to_owned();
        for refused in [base.join("one"), base.join("real"), root] {
            let rule = judged(true, &[&refused]);
            let error = own_listed_by(&listed, &rule).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{error}");
            assert_eq!(
                error.to_string(),
                format!(
                    "the folder {} above it is refused: {ABOVE}",
                    refused.display()
                )
            );
            assert_eq!(
                rule.asked.into_inner().last(),
                Some(&refused),
                "nothing above it is asked"
            );
        }
        let rule = judged(false, &[]);
        let error = own_listed_by(&listed, &rule).unwrap_err();
        assert_eq!(error.to_string(), NOT_OWN);
        assert!(rule.asked.into_inner().is_empty());
    }

    /// D48, finding N1 of the narrow check of the seventh round of B13, through the seam of the
    /// rule, on every system. The way to a listed folder is walked entry by entry as the system
    /// resolves it: each entry, the listed folder among them, is judged as itself once, a link is
    /// followed to its target, absolute or relative to the folder that holds it, and each folder
    /// that holds an entry of the way is held to the rule of a folder above. So the folder of a
    /// link that the way passes through, which lies on neither the path as listed nor the canonical
    /// path, is asked, and refuses the listed folder where it fails; an entry that fails, a link or
    /// the listed folder itself, refuses it with an error that names the entry; and a way through
    /// more links than [`LINKS_MOST`], as a loop, is refused.
    #[test]
    fn the_way_to_a_listed_folder_is_judged_entry_by_entry() {
        let home = Home::new("import-folders-way-seam").unwrap();
        let base = std::path::absolute(home.folder()).unwrap();
        // `one/link` leads to `mid/next`, an absolute target, which leads on to `../real`, a
        // relative one.
        let link = base.join("one").join("link");
        let next = base.join("mid").join("next");
        let listed = link.join("projects");
        let canonical = base.join("real").join("projects");
        let judged = |refused: &[&Path], refused_entries: &[&Path]| Judged {
            listed: true,
            refused: refused.iter().map(|path| path.to_path_buf()).collect(),
            canonical: canonical.clone(),
            links: vec![
                (link.clone(), next.clone()),
                (next.clone(), Path::new("..").join("real")),
            ],
            refused_entries: refused_entries
                .iter()
                .map(|path| path.to_path_buf())
                .collect(),
            ..Judged::default()
        };
        let every = judged(&[], &[]);
        own_listed_by(&listed, &every).unwrap();
        // Each entry once, in the order of the way: down to the link, then down its target, whose
        // entries above `mid` were judged already, then on from `mid` to `real`.
        let mut entries: Vec<PathBuf> = base.ancestors().map(Path::to_owned).collect();
        entries.pop();
        entries.reverse();
        entries.extend([
            base.join("one"),
            link.clone(),
            base.join("mid"),
            next.clone(),
            base.join("real"),
            canonical.clone(),
        ]);
        assert_eq!(every.entries.into_inner(), entries);
        let mut asked: Vec<PathBuf> = listed.ancestors().skip(1).map(Path::to_owned).collect();
        asked.push(base.join("real"));
        asked.push(base.join("mid"));
        assert_eq!(
            every.asked.into_inner(),
            asked,
            "each folder above, once, and then the folder of the link that the way passes through"
        );
        let mid = base.join("mid");
        let error = own_listed_by(&listed, &judged(&[&mid], &[])).unwrap_err();
        assert_eq!(
            (error.kind(), error.to_string()),
            (
                io::ErrorKind::PermissionDenied,
                format!("the folder {} above it is refused: {ABOVE}", mid.display())
            )
        );
        for refused in [&link, &next, &canonical] {
            let error = own_listed_by(&listed, &judged(&[], &[refused])).unwrap_err();
            assert_eq!(
                (error.kind(), error.to_string()),
                (
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "the entry {} on the way to it is refused: {ENTRY}",
                        refused.display()
                    )
                )
            );
        }
        let looped = Judged {
            listed: true,
            canonical: canonical.clone(),
            links: vec![(link.clone(), next.clone()), (next.clone(), link.clone())],
            ..Judged::default()
        };
        let error = own_listed_by(&listed, &looped).unwrap_err();
        assert_eq!(
            (error.kind(), error.to_string()),
            (
                io::ErrorKind::PermissionDenied,
                format!("the way to it passes more than {LINKS_MOST} links")
            )
        );
    }

    /// The users of a test of the folders above a listed folder on the systems with file modes:
    /// the effective user `user`, and no other answer, so that a group write is refused.
    #[cfg(unix)]
    struct Owner(u32);

    #[cfg(unix)]
    impl Users for Owner {
        fn effective(&self) -> u32 {
            self.0
        }

        fn user(&self, _uid: u32) -> Option<(String, u32)> {
            None
        }

        fn group(&self, _gid: u32) -> Option<(String, Vec<String>)> {
            None
        }

        fn file_system(&self, _place: Place<'_>) -> Option<i64> {
            None
        }

        fn access_acl(&self, _place: Place<'_>) -> Option<bool> {
            None
        }

        fn another_has_primary(&self, _gid: u32, _user: u32) -> Option<bool> {
            None
        }
    }

    /// D44 on the systems with file modes. A folder above a listed folder is the user's own or
    /// root's, and no other user may write into it unless it carries the sticky bit: one that every
    /// user may write refuses the listed folder, by its path as listed and by its canonical path
    /// through a link, and the refusal names it; the same folder with the sticky bit is taken, as
    /// the temporary folder of the system is; a group write that the rule of a group write does not
    /// take refuses; a folder of another user refuses though it carries the sticky bit; and the
    /// root, root's, is taken whoever the user is.
    #[cfg(unix)]
    #[test]
    fn a_folder_above_a_listed_folder_is_held_to_the_strict_modes() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-above-modes").unwrap();
        let above = home.folder().join("above");
        let listed = above.join("projects");
        fs::create_dir_all(&listed).unwrap();
        fs::set_permissions(&listed, fs::Permissions::from_mode(0o700)).unwrap();
        let mode = |folder: &Path, mode: u32| {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(&above, 0o755);
        own_listed(&listed, &Looks::default()).unwrap();
        mode(&above, 0o777);
        let refused = own_listed(&listed, &Looks::default()).unwrap_err();
        assert_eq!(
            (refused.kind(), refused.to_string()),
            (
                io::ErrorKind::PermissionDenied,
                format!(
                    "the folder {} above it is refused: {ABOVE}",
                    above.display()
                )
            )
        );
        own(&listed).unwrap();
        mode(&above, 0o1777);
        own_listed(&listed, &Looks::default()).unwrap();
        let user = fs::metadata(&above).unwrap().uid();
        above_among(&above, &Owner(user)).unwrap();
        let refused = above_among(&above, &Owner(user.wrapping_add(1))).unwrap_err();
        assert_eq!(refused.to_string(), ABOVE, "a folder of another user");
        above_among(Path::new("/"), &Owner(user.wrapping_add(1))).unwrap();
        mode(&above, 0o775);
        let refused = above_among(&above, &Owner(user)).unwrap_err();
        assert_eq!(refused.to_string(), GROUP_WRITE);
        mode(&above, 0o755);
        // A link whose folder lies under a folder that every user may write.
        let shared = home.folder().join("shared");
        let real = shared.join("real");
        fs::create_dir_all(&real).unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o700)).unwrap();
        mode(&shared, 0o777);
        let link = above.join("linked");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let refused = own_listed(&link, &Looks::default()).unwrap_err();
        let shared_at = fs::canonicalize(&shared).unwrap();
        assert_eq!(
            refused.to_string(),
            format!(
                "the folder {} above it is refused: {ABOVE}",
                shared_at.display()
            ),
            "by its canonical path"
        );
        mode(&shared, 0o1777);
        own_listed(&link, &Looks::default()).unwrap();
    }

    /// D48, finding N1 of the narrow check of the seventh round of B13, on the systems with file
    /// modes. A link on the way to a listed folder is judged as itself: one that another account
    /// than the user or root owns is refused, through the seam of the user, as any entry of
    /// another account is. The folder of a link that the way passes through, which lies on neither
    /// the path as listed nor the canonical path, is held to the rule of a folder above: one that
    /// every user may write refuses the listed folder, and the refusal names it, and with the
    /// sticky bit it is taken.
    #[cfg(unix)]
    #[test]
    fn a_link_on_the_way_to_a_listed_folder_is_judged_as_itself() {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

        let home = Home::new("import-folders-way-links").unwrap();
        let mode = |folder: &Path, mode: u32| {
            fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
        };
        let real = home.folder().join("real");
        fs::create_dir_all(real.join("projects")).unwrap();
        mode(&real, 0o700);
        mode(&real.join("projects"), 0o700);
        let mid = home.folder().join("mid");
        let above = home.folder().join("above");
        for folder in [&mid, &above] {
            fs::create_dir_all(folder).unwrap();
            mode(folder, 0o755);
        }
        // `above/link` leads to `mid/next`, which leads to `real`.
        let next = mid.join("next");
        std::os::unix::fs::symlink(&real, &next).unwrap();
        let link = above.join("link");
        std::os::unix::fs::symlink(&next, &link).unwrap();
        let listed = link.join("projects");
        own_listed(&listed, &Looks::default()).unwrap();
        mode(&mid, 0o777);
        let refused = own_listed(&listed, &Looks::default()).unwrap_err();
        let mid_at = fs::canonicalize(&mid).unwrap();
        assert_eq!(
            (refused.kind(), refused.to_string()),
            (
                io::ErrorKind::PermissionDenied,
                format!(
                    "the folder {} above it is refused: {ABOVE}",
                    mid_at.display()
                )
            ),
            "the folder of a link that the way passes through"
        );
        mode(&mid, 0o1777);
        own_listed(&listed, &Looks::default()).unwrap();
        mode(&mid, 0o755);
        let user = fs::symlink_metadata(&link).unwrap().uid();
        assert_eq!(
            entry_among(&link, &Owner(user)).unwrap(),
            Some(next.clone())
        );
        assert_eq!(entry_among(&real, &Owner(user)).unwrap(), None);
        for entry in [&link, &next, &real] {
            let refused = entry_among(entry, &Owner(user.wrapping_add(1))).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, ENTRY.to_owned()),
                "an entry of another account: {}",
                entry.display()
            );
        }
    }

    /// D44 on Windows. A folder above a listed folder is the user's own or the system's, and no
    /// other account may delete it, delete a child of it, or change its rights: each of those,
    /// granted to the users of the computer, refuses the listed folder, by its path as listed and
    /// by its canonical path through a junction, and the refusal names it, while a right to add
    /// alone, which the root of a drive gives every user, is taken. On the listed folder itself a
    /// right of another account to delete it, or a child of it, refuses, which the judge of the
    /// daemon's home does not count.
    #[cfg(windows)]
    #[test]
    fn a_folder_above_a_listed_folder_is_the_users_or_the_systems_and_removes_nothing() {
        use crate::daemon::home::testing::acl;

        let home = Home::new("import-folders-above-dacl").unwrap();
        let above = home.folder().join("above");
        let listed = above.join("projects");
        fs::create_dir_all(&listed).unwrap();
        let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
        acl::set_dacl(&listed, &mine);
        acl::set_dacl(&above, &mine);
        own_listed(&listed, &Looks::default()).unwrap();
        // Add a file and add a folder: what the root of a drive gives every user.
        acl::set_dacl(&above, &format!("{mine}(A;;0x6;;;BU)"));
        own_listed(&listed, &Looks::default()).unwrap();
        // Delete a child, delete, write the DACL, write the owner, and every right.
        for right in ["0x40", "0x10000", "0x40000", "0x80000", "GA"] {
            acl::set_dacl(&above, &format!("{mine}(A;;{right};;;BU)"));
            let refused = own_listed(&listed, &Looks::default()).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "the folder {} above it is refused: {ABOVE}",
                        above.display()
                    )
                ),
                "{right}"
            );
        }
        acl::set_dacl(&above, &mine);
        // Delete the listed folder, and delete a child of it.
        for right in ["0x10000", "0x40"] {
            acl::set_dacl(&listed, &format!("{mine}(A;;{right};;;BU)"));
            own(&listed).unwrap();
            let refused = own_listed(&listed, &Looks::default()).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, DELETED.to_owned()),
                "{right}"
            );
        }
        acl::set_dacl(&listed, &mine);
        own_listed(&listed, &Looks::default()).unwrap();
        // A junction whose folder lies under a folder whose children others may delete.
        let shared = home.folder().join("shared");
        let real = shared.join("real");
        fs::create_dir_all(real.join("projects")).unwrap();
        acl::set_dacl(&real.join("projects"), &mine);
        acl::set_dacl(&real, &mine);
        acl::set_dacl(&shared, &format!("{mine}(A;;0x40;;;BU)"));
        let link = above.join("linked");
        // `mklink` reads a `/` as the start of a switch, so each path is written again from its
        // parts, with the separator of the system alone.
        let plain = |path: &Path| -> PathBuf { path.components().collect() };
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(plain(&link))
            .arg(plain(&real))
            .output()
            .unwrap();
        assert!(made.status.success(), "a junction is made: {made:?}");
        let refused = own_listed(&link.join("projects"), &Looks::default()).unwrap_err();
        let shared_at = fs::canonicalize(&shared).unwrap();
        assert_eq!(
            refused.to_string(),
            format!(
                "the folder {} above it is refused: {ABOVE}",
                shared_at.display()
            ),
            "by its canonical path"
        );
        acl::set_dacl(&shared, &mine);
        own_listed(&link.join("projects"), &Looks::default()).unwrap();
        // The junction listed itself is a reparse point, which the listed folder read as itself is
        // not: it is listed by the path of the folder that it leads to.
        let refused = own_listed(&link, &Looks::default()).unwrap_err();
        assert_eq!(
            (refused.kind(), refused.to_string()),
            (io::ErrorKind::PermissionDenied, REPARSE.to_owned())
        );
        own_listed(&real, &Looks::default()).unwrap();
    }

    /// The probe of finding N2 of the narrow check of the eighth round of B13, on Windows. An empty
    /// listed folder on which another account may write the attributes alone, which the judge of
    /// the daemon's home takes and by which that account could make it a junction to a folder of
    /// its own between its check and its read, is refused, read as itself; so is one on which it
    /// may delete it, and one that is a junction. The same folder made the user's alone again is
    /// taken.
    #[cfg(windows)]
    #[test]
    fn an_empty_listed_folder_that_another_account_may_make_a_junction_is_refused() {
        use crate::daemon::home::testing::acl;

        let home = Home::new("import-folders-listed-itself").unwrap();
        let listed = home.folder().join("projects");
        fs::create_dir_all(&listed).unwrap();
        let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
        acl::set_dacl(&listed, &mine);
        own_listed(&listed, &Looks::default()).unwrap();
        for (right, why) in [("0x100", RETARGETED), ("0x10000", DELETED)] {
            acl::set_dacl(&listed, &format!("{mine}(A;;{right};;;BU)"));
            own(&listed).unwrap();
            let refused = own_listed(&listed, &Looks::default()).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, why.to_owned()),
                "{right}"
            );
        }
        acl::set_dacl(&listed, &mine);
        own_listed(&listed, &Looks::default()).unwrap();
    }

    /// The rights of another account that change where the path of a folder leads, as the probe of
    /// the ninth round of B13 measured them one by one on NTFS, each on a handle that held it
    /// alone: each makes an empty folder a junction, retargets a junction and removes one, or
    /// renames the entry and deletes it. The set is those rights and the generic rights that hold
    /// any of them, and no other: a reparse point on the way to a listed folder, the listed folder
    /// itself and a folder that the walk enters are refused where another account holds any one of
    /// them, and taken where it holds a right that the probe measured to do none of it, as to read
    /// the attributes or to write the extended attributes. A write of the rights or of the owner,
    /// which gives any of them in two steps, refuses as well.
    #[cfg(windows)]
    #[test]
    fn the_rights_that_change_where_a_folder_leads_are_those_measured() {
        use windows_sys::Win32::Foundation::{
            GENERIC_ALL, GENERIC_EXECUTE, GENERIC_READ, GENERIC_WRITE,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_APPEND_DATA, FILE_DELETE_CHILD, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
            FILE_READ_EA, FILE_TRAVERSE, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, FILE_WRITE_EA,
            READ_CONTROL, SYNCHRONIZE, WRITE_DAC, WRITE_OWNER,
        };

        let measured = [
            ("write the data, or add a file to a folder", FILE_WRITE_DATA),
            ("append data, or add a folder to a folder", FILE_APPEND_DATA),
            ("write the attributes", FILE_WRITE_ATTRIBUTES),
            ("delete, which renames as well", DELETE),
            ("the generic write", GENERIC_WRITE),
            ("every right", GENERIC_ALL),
        ];
        assert_eq!(
            rights::RETARGETS,
            measured.iter().fold(0, |all, (_, right)| all | right)
        );
        let entry = |others: u32, reparse: Option<u32>| rights::Entry {
            read: rights::Read {
                owner: true,
                others,
            },
            reparse,
        };
        for (name, right) in measured {
            assert!(
                !above_takes(entry(right, None).read, true),
                "a reparse point on the way: {name}"
            );
            assert_eq!(
                itself_takes(entry(right, None), false),
                Err(RETARGETED),
                "a folder that the walk enters: {name}"
            );
            assert!(
                itself_takes(entry(right, None), true).is_err(),
                "the listed folder: {name}"
            );
        }
        for right in [WRITE_DAC, WRITE_OWNER] {
            assert!(!above_takes(entry(right, None).read, true), "{right:#x}");
            assert_eq!(itself_takes(entry(right, None), false), Err(RETARGETED));
        }
        for right in [
            FILE_LIST_DIRECTORY,
            FILE_READ_EA,
            FILE_WRITE_EA,
            FILE_TRAVERSE,
            FILE_READ_ATTRIBUTES,
            READ_CONTROL,
            SYNCHRONIZE,
            GENERIC_READ,
            GENERIC_EXECUTE,
        ] {
            assert_eq!(rights::RETARGETS & right, 0, "{right:#x}");
            assert!(above_takes(entry(right, None).read, true), "{right:#x}");
            assert_eq!(itself_takes(entry(right, None), true), Ok(()), "{right:#x}");
        }
        // A delete of a child changes where no path of the folder itself leads, and removes what
        // it holds: the listed folder and a folder above refuse it, a folder that the walk enters,
        // whose children are judged as it enters them, does not.
        assert_eq!(rights::RETARGETS & FILE_DELETE_CHILD, 0);
        assert_eq!(
            itself_takes(entry(FILE_DELETE_CHILD, None), true),
            Err(DELETED)
        );
        assert_eq!(itself_takes(entry(FILE_DELETE_CHILD, None), false), Ok(()));
        assert!(!above_takes(entry(FILE_DELETE_CHILD, None).read, false));
        // A reparse point read as itself is refused whatever its rights.
        for tag in [rights::MOUNT_POINT, rights::SYMLINK, 0x9000_001a] {
            assert_eq!(
                itself_takes(entry(0, Some(tag)), false),
                Err(REPARSE),
                "{tag:#x}"
            );
            assert_eq!(
                itself_takes(entry(0, Some(tag)), true),
                Err(REPARSE),
                "{tag:#x}"
            );
        }
        assert_eq!(itself_takes(entry(0, None), true), Ok(()));
    }

    /// D44 on Windows. The owners of a folder above a listed folder that are the user's own or the
    /// system's: the user, SYSTEM, TrustedInstaller and the Administrators, and no other, as the
    /// users of the computer, every account and every account that signed in.
    #[cfg(windows)]
    #[test]
    fn the_owners_of_a_folder_above_are_the_user_and_the_system() {
        use crate::daemon::home::testing::acl::TextSid;

        let own = rights::own().unwrap();
        assert!(rights::is_own(rights::user().unwrap().as_psid(), &own));
        for text in [
            "S-1-5-18",
            "S-1-5-32-544",
            "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464",
        ] {
            assert!(rights::is_own(TextSid::new(text).as_psid(), &own), "{text}");
        }
        for text in ["S-1-5-32-545", "S-1-1-0", "S-1-5-11"] {
            assert!(
                !rights::is_own(TextSid::new(text).as_psid(), &own),
                "{text}"
            );
        }
    }

    /// D50, a low of the narrow check of the seventh round of B13, on Windows. The rule of a folder
    /// above takes a folder only where its owner is the user's own or the system's, whatever its
    /// DACL: one that another account owns is refused though no other account holds a right of it,
    /// since its owner may give itself any right. A right of another account to write the data, to
    /// add a folder or to write the attributes refuses a reparse point and not a folder, and a
    /// right to remove or to change the rights refuses both. The owner of a folder
    /// of the user's own reads as the user's, through it and as itself.
    #[cfg(windows)]
    #[test]
    fn a_folder_above_that_another_account_owns_is_refused() {
        use windows_sys::Win32::Storage::FileSystem::{
            DELETE, FILE_ADD_SUBDIRECTORY, FILE_DELETE_CHILD, FILE_WRITE_ATTRIBUTES,
            FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER,
        };

        let read = |owner: bool, others: u32| rights::Read { owner, others };
        for reparse in [false, true] {
            assert!(above_takes(read(true, 0), reparse));
            assert!(
                !above_takes(read(false, 0), reparse),
                "another account owns it: {reparse}"
            );
            for right in [DELETE, FILE_DELETE_CHILD, WRITE_DAC, WRITE_OWNER] {
                assert!(!above_takes(read(true, right), reparse), "{right:#x}");
            }
        }
        for right in [
            FILE_WRITE_DATA,
            FILE_ADD_SUBDIRECTORY,
            FILE_WRITE_ATTRIBUTES,
        ] {
            assert!(above_takes(read(true, right), false), "{right:#x}");
            assert!(!above_takes(read(true, right), true), "{right:#x}");
        }
        let home = Home::new("import-folders-owner").unwrap();
        assert!(rights::read(home.folder()).unwrap().owner);
        let entry = rights::entry(home.folder()).unwrap();
        assert_eq!((entry.read.owner, entry.reparse), (true, None));
    }

    /// D48, the probe of finding N1 of the narrow check of the seventh round of B13, on Windows. A
    /// junction on the way to a listed folder is judged as itself, opened without following it. One
    /// made in a folder shaped as the root of a drive, where every account that signed in may add a
    /// folder and holds Modify on what is made in it, refuses the listed folder, and the refusal
    /// names the junction, as a folder made in its place is refused. A junction that the users of
    /// the computer may write the data of, add a folder to or write the attributes of, each of
    /// which retargets it, is refused, while a folder above with the same rights is taken. The
    /// folder of a junction that the way passes through, on neither the path as listed nor the
    /// canonical path, whose children others may delete, refuses the listed folder as an entry of
    /// the way, and the refusal names it.
    #[cfg(windows)]
    #[test]
    fn a_junction_on_the_way_to_a_listed_folder_is_judged_as_itself() {
        use crate::daemon::home::testing::acl;

        let home = Home::new("import-folders-way-junctions").unwrap();
        let mine = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", acl::user_text());
        // `mklink` reads a `/` as the start of a switch, so each path is written again from its
        // parts, with the separator of the system alone.
        let plain = |path: &Path| -> PathBuf { path.components().collect() };
        let junction = |link: &Path, target: &Path| {
            let made = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(plain(link))
                .arg(plain(target))
                .output()
                .unwrap();
            assert!(made.status.success(), "a junction is made: {made:?}");
        };
        let refused_by = |listed: &Path, by: String| {
            let refused = own_listed(listed, &Looks::default()).unwrap_err();
            assert_eq!(
                (refused.kind(), refused.to_string()),
                (io::ErrorKind::PermissionDenied, by),
                "{}",
                listed.display()
            );
        };
        let entry = |entry: &Path| {
            format!(
                "the entry {} on the way to it is refused: {ENTRY}",
                entry.display()
            )
        };
        let above = |above: &Path| {
            format!(
                "the folder {} above it is refused: {ABOVE}",
                above.display()
            )
        };
        let real = home.folder().join("real");
        fs::create_dir_all(real.join("projects")).unwrap();
        acl::set_dacl(&real.join("projects"), &mine);
        acl::set_dacl(&real, &mine);
        // As the root of a drive: every account that signed in may add a folder to it, and holds
        // Modify on what is made in it.
        let root = home.folder().join("root");
        fs::create_dir_all(&root).unwrap();
        acl::set_dacl(
            &root,
            &format!("{mine}(A;;0x4;;;AU)(A;OICIIO;0x1301bf;;;AU)"),
        );
        let made = root.join("j");
        junction(&made, &real);
        refused_by(&made.join("projects"), entry(&made));
        let folder = root.join("d");
        fs::create_dir_all(folder.join("projects")).unwrap();
        acl::set_dacl(&folder.join("projects"), &mine);
        refused_by(&folder.join("projects"), above(&folder));
        // A write of the data, an add of a folder, and a write of the attributes, of what is made
        // in the folder.
        for (name, right) in [("data", "0x2"), ("folders", "0x4"), ("attributes", "0x100")] {
            let holder = home.folder().join(name);
            fs::create_dir_all(&holder).unwrap();
            acl::set_dacl(&holder, &format!("{mine}(A;CIIO;{right};;;BU)"));
            let made = holder.join("j");
            junction(&made, &real);
            refused_by(&made.join("projects"), entry(&made));
            let folder = holder.join("d");
            fs::create_dir_all(folder.join("projects")).unwrap();
            acl::set_dacl(&folder.join("projects"), &mine);
            own_listed(&folder.join("projects"), &Looks::default()).unwrap();
        }
        // `above/link` leads to `mid/next`, which leads to `real`.
        let mid = home.folder().join("mid");
        let up = home.folder().join("above");
        for folder in [&mid, &up] {
            fs::create_dir_all(folder).unwrap();
            acl::set_dacl(folder, &mine);
        }
        let next = mid.join("next");
        junction(&next, &real);
        let link = up.join("link");
        junction(&link, &next);
        let listed = link.join("projects");
        own_listed(&listed, &Looks::default()).unwrap();
        acl::set_dacl(&mid, &format!("{mine}(A;;0x40;;;BU)"));
        // The way passes the folder as an entry, which is held to the rule of a folder above as
        // itself, and names it as the junction's target spells it.
        let target = fs::read_link(&link).unwrap();
        refused_by(&listed, entry(target.parent().unwrap()));
        acl::set_dacl(&mid, &mine);
        own_listed(&listed, &Looks::default()).unwrap();
    }

    #[test]
    fn a_folder_that_holds_the_end_of_a_line_is_refused() {
        let home = Home::new("import-folders-line").unwrap();
        let refused = add(home.folder(), "claude-code", Path::new("one\ntwo")).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            listed(home.folder(), "claude-code").unwrap(),
            Vec::<PathBuf>::new()
        );
    }
}
