//! The place of the file. A database on a file system that is shared over a network, or in a
//! folder that a sync client copies, is refused with a message that names what was found and how
//! to move the home: SQLite's journal of write-ahead needs memory that the processes of one
//! machine share, and a sync client copies a file that is half written.
//!
//! The opening judges the folder of the file before it opens it, after the folder is made:
//!
//! | System | A file system shared over a network | A synced folder |
//! |---|---|---|
//! | Windows | the canonical path is one of a share, `\\?\UNC\server\share\...`, whether it was reached by the share's own name or by a letter mapped to it: an SMB share, WebDAV, `\\tsclient`, a shared folder of a virtual machine, `\\wsl.localhost` | a root that the system names (`OneDrive`, `OneDriveConsumer`, `OneDriveCommercial`, `iCloudDrive` in the profile), or a mark of a client |
//! | Linux | the file system of the mount that holds the folder, from `/proc/self/mountinfo`, is one of [`NETWORK`]: among them `9p` and `drvfs`, which WSL mounts a drive of Windows with | a mark of a client |
//! | macOS | `statfs` says that the file system is not local, and names it | under `~/Library/CloudStorage` or `~/Library/Mobile Documents`, or a mark of a client |
//!
//! A mark is a file or a folder that a sync client keeps in the root of what it syncs ([`MARKS`]),
//! looked for in the folder and in each folder above it. The lists grow by use. Nothing overrides
//! a refusal: the person sets `HIVE_HOME` to a local folder, which the message says.

use core::fmt;
use std::path::{Path, PathBuf};

/// Why a folder is no place for the database.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NotLocal {
    /// The folder lies on a file system that is shared over a network.
    Network {
        /// The folder, canonical.
        folder: PathBuf,
        /// The file system, as the system names it, or the share where Windows names none.
        system: String,
    },
    /// The folder lies in what a sync client copies elsewhere.
    Synced {
        /// The folder, canonical.
        folder: PathBuf,
        /// The root of the synced folder.
        root: PathBuf,
        /// The client.
        by: &'static str,
    },
}

impl fmt::Display for NotLocal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network { folder, system } => write!(
                f,
                "the database would lie in {}, on a file system that is shared over a network ({system}), where SQLite cannot keep it whole. Set HIVE_HOME to a folder on a local disk",
                shown(folder)
            ),
            Self::Synced { folder, root, by } => write!(
                f,
                "the database would lie in {}, inside {}, which {by} copies elsewhere while it is written. Set HIVE_HOME to a folder that no sync client copies",
                shown(folder),
                shown(root)
            ),
        }
    }
}

impl std::error::Error for NotLocal {}

/// The file systems that are shared over a network, by the name that `/proc/self/mountinfo` gives
/// on Linux. A drive of Windows that WSL mounts is among them, `9p` under WSL 2 and `drvfs` under
/// WSL 1, since its locks and its shared memory are not those of a local disk, and so is a shared
/// folder of a virtual machine (`vboxsf`, `vmhgfs`, `prl_fs`), whose files lie outside it.
pub const NETWORK: &[&str] = &[
    "nfs",
    "nfs4",
    "cifs",
    "smb3",
    "smbfs",
    "9p",
    "drvfs",
    "afs",
    "ceph",
    "glusterfs",
    "lustre",
    "beegfs",
    "gpfs",
    "ncpfs",
    "coda",
    "davfs",
    "vboxsf",
    "vmhgfs",
    "prl_fs",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.s3fs",
    "fuse.gcsfuse",
    "fuse.gvfsd-fuse",
    "fuse.vmhgfs-fuse",
];

/// The marks that a sync client keeps in the root of what it syncs: a name in the folder, and the
/// client. A `*` in a name stands for any run of characters.
///
/// Dropbox is known by `.dropbox.cache`, the folder that it keeps in the root of what it syncs,
/// and not by `.dropbox`: on Linux and macOS Dropbox keeps its settings in a folder of that name
/// in the home folder of the user, above the home of Hive, so that name would refuse the home of
/// every person who runs Dropbox.
pub const MARKS: &[(&str, &str)] = &[
    (".dropbox.cache", "Dropbox"),
    (".stfolder", "Syncthing"),
    (".sync_*.db", "Nextcloud or ownCloud"),
    ("._sync_*.db", "Nextcloud or ownCloud"),
    (".csync_journal.db", "Nextcloud or ownCloud"),
    (".owncloudsync.log", "Nextcloud or ownCloud"),
    (".nextcloudsync.log", "Nextcloud"),
];

/// The roots of synced folders that the system names, each with its client.
#[derive(Clone, Default, Debug)]
pub struct Roots {
    /// The roots.
    pub synced: Vec<(PathBuf, &'static str)>,
}

impl Roots {
    /// The roots that this process can see: on Windows the folders of OneDrive that the
    /// environment names and `iCloudDrive` in the profile, on macOS the folders of the File
    /// Provider and of iCloud Drive in the home folder.
    pub fn of_this_process() -> Self {
        let mut synced = Vec::new();
        if cfg!(windows) {
            for name in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
                if let Some(root) = std::env::var_os(name) {
                    synced.push((PathBuf::from(root), "OneDrive"));
                }
            }
            if let Some(home) = std::env::home_dir() {
                synced.push((home.join("iCloudDrive"), "iCloud Drive"));
            }
        }
        if cfg!(target_os = "macos")
            && let Some(home) = std::env::home_dir()
        {
            synced.push((
                home.join("Library").join("CloudStorage"),
                "a client of the File Provider",
            ));
            synced.push((
                home.join("Library").join("Mobile Documents"),
                "iCloud Drive",
            ));
        }
        Self { synced }
    }
}

/// Judges the folder that holds the database file, which exists: `Ok` where it lies on a local
/// disk and in no synced folder.
pub fn judge(folder: &Path, roots: &Roots) -> Result<(), NotLocal> {
    let Ok(canonical) = std::fs::canonicalize(folder) else {
        // A folder that cannot be made canonical is judged as it is named. The opening fails on
        // it next, with the error of the system.
        return judge_canonical(folder, roots, network(folder));
    };
    let system = network(&canonical);
    judge_canonical(&canonical, roots, system)
}

/// [`judge`] for a canonical folder whose file system is known: `system` names it where it is
/// shared over a network. A root that is not absolute, as an empty variable names one, is no
/// root: every path starts with the empty path.
fn judge_canonical(folder: &Path, roots: &Roots, system: Option<String>) -> Result<(), NotLocal> {
    if let Some(system) = system {
        return Err(NotLocal::Network {
            folder: folder.to_owned(),
            system,
        });
    }
    for (root, by) in &roots.synced {
        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.clone());
        if root.is_absolute() && folder.starts_with(&root) {
            return Err(NotLocal::Synced {
                folder: folder.to_owned(),
                root,
                by,
            });
        }
    }
    for above in folder.ancestors() {
        if let Some(by) = marked(above) {
            return Err(NotLocal::Synced {
                folder: folder.to_owned(),
                root: above.to_owned(),
                by,
            });
        }
    }
    Ok(())
}

/// The client whose mark the folder holds, where it holds one. A folder that cannot be read holds
/// none.
fn marked(folder: &Path) -> Option<&'static str> {
    let names: Vec<String> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.file_name().to_string_lossy().into_owned()))
        .collect();
    MARKS
        .iter()
        .find_map(|(mark, by)| names.iter().any(|name| is_mark(name, mark)).then_some(*by))
}

/// Whether a name is a mark: the mark itself, or, where the mark holds a `*`, a name that starts
/// with what stands before it and ends with what stands after it.
fn is_mark(name: &str, mark: &str) -> bool {
    match mark.split_once('*') {
        Some((start, end)) => {
            name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
        }
        None => name == mark,
    }
}

/// The file system that holds a canonical path, where it is shared over a network.
#[cfg(windows)]
fn network(canonical: &Path) -> Option<String> {
    let text = canonical.as_os_str().to_string_lossy();
    server(&text).map(|server| format!("a share of {server}"))
}

/// The file system that holds a canonical path, where it is shared over a network.
#[cfg(target_os = "linux")]
fn network(canonical: &Path) -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
    network_in(&mounts, canonical)
}

/// The file system that holds a canonical path, where it is shared over a network: `statfs` says
/// so where its flags lack `MNT_LOCAL`, and names it (`smbfs`, `nfs`, `afpfs`, `webdav`, `macfuse`).
#[cfg(target_os = "macos")]
fn network(canonical: &Path) -> Option<String> {
    let (system, local) = statfs::mounted(canonical).ok()?;
    (!local).then_some(system)
}

/// The file system that holds a canonical path, where it is shared over a network: on a system
/// that this module does not read, none.
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn network(_canonical: &Path) -> Option<String> {
    None
}

/// Whether a path of Windows is one of a share: `\\server\share\...` as a person writes it, or
/// `\\?\UNC\server\share\...`, which the system gives as the canonical path of a share, whether it
/// was named by a letter that maps to it or by its own name.
pub fn share(path: &Path) -> bool {
    server(&path.as_os_str().to_string_lossy()).is_some()
}

/// The server of a path of a share of Windows ([`share`]). Windows takes `/` for `\`. A path that
/// starts with `\\?\` and no `UNC\`, or with `\\.\`, is one of a drive or of a device.
fn server(path: &str) -> Option<String> {
    let path = path.replace('/', "\\");
    let rest = match path.strip_prefix(r"\\?\") {
        Some(verbatim) => verbatim
            .get(..4)
            .filter(|unc| unc.eq_ignore_ascii_case(r"UNC\"))
            .and_then(|_| verbatim.get(4..))?,
        None => path
            .strip_prefix(r"\\")
            .filter(|rest| !rest.starts_with(r".\"))?,
    };
    let server = rest
        .split('\\')
        .next()
        .filter(|server| !server.is_empty())?;
    Some(server.to_owned())
}

/// The file system that holds a path, from the text of `/proc/self/mountinfo`, where it is one of
/// [`NETWORK`]: what Linux reads for the path, and what a test reads from a text of its own.
pub fn network_in(mountinfo: &str, path: &Path) -> Option<String> {
    let (_, system) = mount_of(mountinfo, path)?;
    NETWORK.contains(&system).then(|| system.to_owned())
}

/// The mount point and the file system of the mount that holds a path, from the text of
/// `/proc/self/mountinfo`: the mount whose point is the longest that the path starts with, and of
/// two at one point the later, which hides the earlier. The point is read with its escapes undone
/// (`\040` for a space).
pub fn mount_of<'a>(mountinfo: &'a str, path: &Path) -> Option<(PathBuf, &'a str)> {
    let mut best: Option<(PathBuf, &'a str)> = None;
    for line in mountinfo.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let Some(point) = fields.get(4) else {
            continue;
        };
        let Some(dash) = fields.iter().position(|field| *field == "-") else {
            continue;
        };
        let Some(system) = fields.get(dash + 1) else {
            continue;
        };
        let point = PathBuf::from(unescape(point));
        let longer = best
            .as_ref()
            .is_none_or(|(held, _)| point.as_os_str().len() >= held.as_os_str().len());
        if path.starts_with(&point) && longer {
            best = Some((point, system));
        }
    }
    best
}

/// A field of `mountinfo` with its octal escapes undone.
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = bytes.get(i + 1..i + 4).filter(|digits| {
            bytes[i] == b'\\' && digits.iter().all(|digit| (b'0'..=b'7').contains(digit))
        });
        match octal {
            Some(digits) => {
                let value = digits
                    .iter()
                    .fold(0u32, |value, digit| value * 8 + u32::from(digit - b'0'));
                out.push(u8::try_from(value).unwrap_or(b'?'));
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A path as a person writes it: a canonical path of Windows without its prefix `\\?\`, and a
/// share as `\\server\share`.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{share}");
    }
    match text.strip_prefix(r"\\?\") {
        Some(drive) => drive.to_owned(),
        None => text,
    }
}

/// The file system of a folder on macOS, through `statfs`, which the standard library does not
/// call.
#[cfg(target_os = "macos")]
#[allow(
    unsafe_code,
    reason = "the call of the system that says of a folder whether its file system is local and names it, which the standard library does not give"
)]
mod statfs {
    use std::ffi::CString;
    use std::io;
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt as _;
    use std::path::Path;

    /// The file system that holds a path: its name, as `statfs` gives it in `f_fstypename`, and
    /// whether `f_flags` hold `MNT_LOCAL`.
    pub(super) fn mounted(path: &Path) -> io::Result<(String, bool)> {
        let named = CString::new(path.as_os_str().as_bytes())
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let mut stats = MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `named` ends with a zero byte and lives through the call, and `stats` has the
        // size and the alignment of the struct that the call fills.
        let done = unsafe { libc::statfs(named.as_ptr(), stats.as_mut_ptr()) };
        if done != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call returned 0, so it filled the struct.
        let stats = unsafe { stats.assume_init() };
        let name: Vec<u8> = stats
            .f_fstypename
            .iter()
            .take_while(|byte| **byte != 0)
            .map(|byte| byte.to_ne_bytes()[0])
            .collect();
        let local = (stats.f_flags & libc::MNT_LOCAL.cast_unsigned()) != 0;
        Ok((String::from_utf8_lossy(&name).into_owned(), local))
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::sqlite::{FILE, OpenError, SqliteStore};

    /// Three mounts as Linux writes them, with invented names: the root, a share of NFS under
    /// `/srv/team`, and a disk mounted over a point with a space in its name.
    const MOUNTS: &str = "\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
40 22 0:44 / /srv/team rw,relatime shared:20 - nfs4 files.example:/team rw,vers=4.2
41 22 8:17 / /data/my\\040disk rw,relatime shared:21 - xfs /dev/sdb1 rw
";

    /// The mounts of WSL 2, with invented values: the disk of the distribution at the root, and
    /// the drive `C:` of Windows under `/mnt/c`, which WSL 2 mounts with `9p`.
    const WSL_2: &str = "\
63 58 8:48 / / rw,relatime - ext4 /dev/sdd rw,discard,errors=remount-ro,data=ordered
90 63 0:66 / /mnt/c rw,noatime - 9p C:\\134 rw,dirsync,aname=drvfs;path=C:\\;uid=1000;gid=1000;symlinkroot=/mnt/,mmap,access=client,msize=65536,trans=fd,rfd=5,wfd=5
";

    /// The mounts of WSL 1, with invented values: the drive `C:` under `/mnt/c` is `drvfs`.
    const WSL_1: &str = "\
2 2 0:2 / / rw,relatime - lxfs rootfs rw
8 2 0:8 / /mnt/c rw,noatime - drvfs C:\\134 rw,uid=1000,gid=1000
";

    /// What a store of a test is made with.
    fn made() -> hive_core::clock::Draw {
        draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(8))
            .expect("a seeded source never fails")
    }

    #[test]
    fn the_mount_of_a_path_is_the_longest_point_it_starts_with() {
        let (point, system) = mount_of(MOUNTS, Path::new("/srv/team/alice/.hive")).unwrap();
        assert_eq!((point.as_path(), system), (Path::new("/srv/team"), "nfs4"));
        let (_, system) = mount_of(MOUNTS, Path::new("/home/alice/.hive")).unwrap();
        assert_eq!(system, "ext4");
        let (point, _) = mount_of(MOUNTS, Path::new("/data/my disk/.hive")).unwrap();
        assert_eq!(point, Path::new("/data/my disk"));
        assert_eq!(
            network_in(MOUNTS, Path::new("/srv/team/alice/.hive")).as_deref(),
            Some("nfs4")
        );
        assert_eq!(network_in(MOUNTS, Path::new("/data/my disk/.hive")), None);
    }

    /// A drive of Windows that WSL mounts is shared over a network, under WSL 2 and WSL 1 alike,
    /// and the disk of the distribution is local. Read from a text, so it runs on the three
    /// systems.
    #[test]
    fn a_drive_of_windows_under_wsl_is_a_network_share() {
        for (mounts, system) in [(WSL_2, "9p"), (WSL_1, "drvfs")] {
            assert_eq!(
                network_in(mounts, Path::new("/mnt/c/Users/alice/.hive")).as_deref(),
                Some(system),
                "a home on the drive C: of Windows under WSL is on {system}, which NETWORK names"
            );
            assert_eq!(
                network_in(mounts, Path::new("/home/alice/.hive")),
                None,
                "a home on the disk of the distribution is local"
            );
        }
    }

    /// Linux: the mounts of the machine that runs the test read, the root among them, and the
    /// temporary folder lies on a local disk.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_mounts_of_this_machine_read() {
        let mounts =
            std::fs::read_to_string("/proc/self/mountinfo").expect("the mounts of the process");
        let (root, _) = mount_of(&mounts, Path::new("/")).expect("a mount at the root");
        assert_eq!(root, Path::new("/"));
        let home = Home::new("local-mounts").unwrap();
        let canonical = std::fs::canonicalize(home.folder()).unwrap();
        let (point, system) =
            mount_of(&mounts, &canonical).expect("a mount holds the temporary folder");
        assert!(
            canonical.starts_with(&point) && !system.is_empty(),
            "{point:?} {system}"
        );
        assert_eq!(
            network_in(&mounts, &canonical),
            None,
            "the temporary folder lies on {system}"
        );
        assert_eq!(judge(home.folder(), &Roots::default()), Ok(()));
    }

    /// macOS: `statfs` reads the temporary folder, names its file system and says that it is
    /// local, so the folder is judged a place for the database.
    #[cfg(target_os = "macos")]
    #[test]
    fn statfs_says_the_temporary_folder_is_local() {
        let home = Home::new("local-statfs").unwrap();
        let (system, local) = statfs::mounted(home.folder()).expect("statfs reads the folder");
        assert!(
            local,
            "statfs says that the temporary folder, on {system}, is not local"
        );
        assert!(
            !system.is_empty(),
            "statfs names no file system of the temporary folder"
        );
        assert_eq!(judge(home.folder(), &Roots::default()), Ok(()));
        assert!(
            statfs::mounted(&home.folder().join("missing")).is_err(),
            "statfs of a folder that is not there fails"
        );
    }

    #[test]
    fn a_path_of_a_share_is_a_share() {
        for shared in [
            r"\\?\UNC\files.example\team\.hive",
            r"\\?\unc\files.example\team\.hive",
            r"\\files.example\team\.hive",
            r"\\localhost\C$\Users\alice\.hive",
            "//files.example/team/.hive",
        ] {
            assert!(share(Path::new(shared)), "{shared} is a path of a share");
        }
        for local in [
            r"\\?\C:\Users\alice\.hive",
            r"C:\Users\alice\.hive",
            r"\\.\C:\Users\alice\.hive",
            "/home/alice/.hive",
            r"\\?\UNC\",
        ] {
            assert!(!share(Path::new(local)), "{local} is no path of a share");
        }
        assert_eq!(
            server(r"\\?\UNC\files.example\team").as_deref(),
            Some("files.example")
        );
    }

    /// A refusal names the folder as a person writes it, what it found, and `HIVE_HOME`.
    #[test]
    fn a_refusal_names_the_place_and_hive_home() {
        let network = NotLocal::Network {
            folder: PathBuf::from(r"\\?\UNC\files.example\team\.hive"),
            system: "a share of files.example".to_owned(),
        }
        .to_string();
        assert!(
            network.contains(r"\\files.example\team\.hive")
                && !network.contains(r"\\?\")
                && network.contains("a share of files.example")
                && network.contains("HIVE_HOME"),
            "{network}"
        );
        let synced = NotLocal::Synced {
            folder: PathBuf::from(r"\\?\C:\Users\alice\OneDrive\.hive"),
            root: PathBuf::from(r"\\?\C:\Users\alice\OneDrive"),
            by: "OneDrive",
        }
        .to_string();
        assert!(
            synced.contains(r"C:\Users\alice\OneDrive\.hive")
                && !synced.contains(r"\\?\")
                && synced.contains("OneDrive copies")
                && synced.contains("HIVE_HOME"),
            "{synced}"
        );
    }

    #[test]
    fn a_folder_under_the_mark_of_a_client_is_synced() {
        let home = Home::new("local-marks").unwrap();
        let root = home.folder().join("Dropbox");
        let folder = root.join("work").join(".hive");
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(judge(&folder, &Roots::default()), Ok(()));
        std::fs::create_dir(root.join(".dropbox.cache")).unwrap();
        assert!(matches!(
            judge(&folder, &Roots::default()),
            Err(NotLocal::Synced { by: "Dropbox", .. })
        ));
        let other = home.folder().join("Nextcloud");
        let below = other.join(".hive");
        std::fs::create_dir_all(&below).unwrap();
        std::fs::write(other.join(".sync_0a1b2c3d4e5f.db"), b"").unwrap();
        assert!(matches!(
            judge(&below, &Roots::default()),
            Err(NotLocal::Synced {
                by: "Nextcloud or ownCloud",
                ..
            })
        ));
    }

    /// The folder of the settings of a client in the home folder of the user, as `.dropbox` of
    /// Dropbox on Linux and macOS, is no mark: the home of Hive below it is local.
    #[test]
    fn a_folder_beside_the_settings_of_a_client_is_local() {
        let home = Home::new("local-settings").unwrap();
        std::fs::create_dir(home.folder().join(".dropbox")).unwrap();
        std::fs::write(home.folder().join(".sync_history"), b"").unwrap();
        let folder = home.folder().join(".hive");
        std::fs::create_dir(&folder).unwrap();
        assert_eq!(judge(&folder, &Roots::default()), Ok(()));
    }

    #[test]
    fn a_mark_is_a_name_or_a_start_and_an_end() {
        assert!(is_mark(".stfolder", ".stfolder"));
        assert!(!is_mark(".stfolder.bak", ".stfolder"));
        assert!(is_mark(".sync_0a1b2c.db", ".sync_*.db"));
        assert!(is_mark("._sync_0a1b2c.db", "._sync_*.db"));
        assert!(!is_mark(".sync_0a1b2c.db-wal", ".sync_*.db"));
        assert!(!is_mark(".sync_.d", ".sync_*.db"));
        assert!(!is_mark(".sync_history", ".sync_*.db"));
    }

    #[test]
    fn a_folder_under_a_root_that_the_system_names_is_synced() {
        let home = Home::new("local-roots").unwrap();
        let folder = home.folder().join("OneDrive").join(".hive");
        std::fs::create_dir_all(&folder).unwrap();
        let roots = Roots {
            synced: vec![(home.folder().join("OneDrive"), "OneDrive")],
        };
        assert!(matches!(
            judge(&folder, &roots),
            Err(NotLocal::Synced { by: "OneDrive", .. })
        ));
    }

    /// The path of a folder of this machine reached through the administrative share of its own
    /// drive, `\\localhost\C$\...`, which a hosted runner of Windows has.
    #[cfg(windows)]
    fn through_the_share(local: &Path) -> PathBuf {
        let canonical = std::fs::canonicalize(local).unwrap();
        let text = canonical.to_string_lossy().into_owned();
        let Some(rest) = text.strip_prefix(r"\\?\") else {
            panic!("{text} is no canonical path of a drive");
        };
        let (drive, path) = rest.split_once(':').unwrap();
        PathBuf::from(format!(r"\\localhost\{drive}${path}"))
    }

    /// Windows: the folder of a share of this machine, reached through the administrative share
    /// of its own drive, is refused.
    #[cfg(windows)]
    #[test]
    fn a_folder_on_a_share_of_this_machine_is_refused() {
        let home = Home::new("local-share").unwrap();
        let shared = through_the_share(home.folder());
        let judged = judge(&shared, &Roots::default());
        assert!(
            matches!(
                &judged,
                Err(NotLocal::Network { system, .. }) if system.eq_ignore_ascii_case("a share of localhost")
            ),
            "{judged:?}"
        );
    }

    /// A root that names no folder, as an empty variable of OneDrive does, holds no folder.
    #[test]
    fn an_empty_root_holds_no_folder() {
        let home = Home::new("local-empty-root").unwrap();
        let roots = Roots {
            synced: vec![(PathBuf::new(), "OneDrive")],
        };
        assert_eq!(judge(home.folder(), &roots), Ok(()));
    }

    /// The opening refuses a home in a folder that a sync client copies, on the three systems,
    /// and on Windows a home on a share, which the test reaches through the share of this
    /// machine's own drive. Linux and macOS have no share on a hosted runner: their judgement of
    /// a share is held by the tests of `mountinfo` and `statfs` above. Each refusal names
    /// `HIVE_HOME`, and the opening made no database file.
    #[test]
    fn the_opening_refuses_a_network_home_with_a_message_that_names_hive_home() {
        let home = Home::new("local-opening").unwrap();
        let synced = home.folder().join("Sync");
        std::fs::create_dir_all(synced.join(".stfolder")).unwrap();
        let inside = synced.join("hive");
        let refused = SqliteStore::open(
            &inside,
            made(),
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .expect_err("a home that Syncthing copies is refused");
        let said = refused.to_string();
        assert!(
            matches!(
                &refused,
                OpenError::NotLocal(NotLocal::Synced {
                    by: "Syncthing",
                    ..
                })
            ) && said.contains("HIVE_HOME"),
            "{said}"
        );
        assert!(
            !inside.join(FILE).exists(),
            "the opening made {FILE} in a refused home"
        );
        #[cfg(windows)]
        {
            let local = home.folder().join("shared");
            std::fs::create_dir(&local).unwrap();
            let shared = through_the_share(&local).join("hive");
            let refused = SqliteStore::open(
                &shared,
                made(),
                &Roots::default(),
                crate::sqlite::moving::Pause::none(),
            )
            .expect_err("a home on a share is refused");
            let said = refused.to_string();
            assert!(
                matches!(&refused, OpenError::NotLocal(NotLocal::Network { .. }))
                    && said.to_ascii_lowercase().contains(r"\\localhost\")
                    && said.contains("HIVE_HOME"),
                "{said}"
            );
            assert!(
                !local.join("hive").join(FILE).exists(),
                "the opening made {FILE} on a share"
            );
        }
    }
}
