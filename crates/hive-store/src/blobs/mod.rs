//! The blob store: the bodies of a store as files under `blobs/` in the home, each named by the
//! SHA-256 of its content, `blobs/sha256/<first two digits>/<the other 62>`.
//!
//! # The gate
//!
//! Nothing is written here before it has passed the sanitizer. `Files::put` is the one function
//! that writes a file, and it takes a [`Passed`], which only `Passed::through` makes, from the
//! answer of a sanitizer at the door `stored`. The sanitizer of phase 1 passes nothing, so phase 1
//! stores no body. A test of this module reads the source of this folder and holds every write of
//! a file to that function, and another reads the source of the workspace for an implementation
//! of `Sanitizer` outside the sanitizer's own folders and the contract.
//!
//! Only the store makes and resolves a reference. `Files` is no part of the face of the crate, so
//! no other crate writes a file without its row, or removes one without its mark.
//!
//! # A transcript is a pointer
//!
//! A transcript is not copied in phase 1. The importer keeps a pointer to it, the node, the path
//! and the size, in an event of a kind that its block adds (#13), and the log holds that event as
//! it holds any other.
//!
//! # A put
//!
//! The body is written under a name of its own beside its place, synced, and moved onto its name,
//! so a reader never sees half of it, and on Linux and macOS the folder is synced after the move,
//! so the name is on the disk as well. The move is the store's one move onto a name
//! (`crate::sqlite::moving`), tried again with the pause that the store was opened with where
//! another program holds the file. A body that is there already is the same body, so a second
//! put of it writes nothing and gives the same reference, and a move that is refused while the
//! name holds a file is a put of the body that is there: what the put wrote beside it goes. The store records the reference in its
//! table `bodies` after the file is in place (`sqlite/bodies.rs`), so a reference that the store
//! gave always has its file, until the body is removed after its time, which the table records.
//! A file that a put which died left beside its place, and a file whose reference has no row, are
//! removed by the opening after that unclean stop (`Files::sweep`). A file that the system does
//! not let go when it is removed waits on a list of the blob store, which the store tries again
//! (`sqlite/bodies.rs`). So does the body of a put whose sync of a folder failed after the move:
//! its file is on its name and the put writes no row, and the end of its group removes the file
//! where no row holds the body. The files of a group whose commit failed are left to the sweep of
//! the next opening, which alone knows whether the commit is on the disk
//! (`Files::leave_to_the_sweep`).

#[cfg(any(test, feature = "suite"))]
pub mod clean;

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::body::BodyRef;
use sha2::{Digest as _, Sha256};

use crate::contract::{BlobError, Passed, StoreError};
use crate::sqlite::moving::{self, Moved, Onto, Pause};

/// The folder of the blob store in the home.
pub const FOLDER: &str = "blobs";

/// The scheme of the references that this store makes.
const SCHEME: &str = "sha256";

/// The ending of the name under which a body is written before it is moved onto its own.
const PART: &str = ".part";

/// The files of the bodies of one store.
#[derive(Clone, Debug)]
pub(crate) struct Files {
    root: PathBuf,
    /// The bodies that wait for the end of the transaction that put or removed them, and those
    /// whose file the system did not let go when they were removed (`sqlite/bodies.rs`). A body
    /// is added at the end, so those of a group come after those that waited when it began.
    pending: Vec<BodyRef>,
    /// The parts of puts that failed, which the system did not let go when they were removed.
    parts: Vec<PathBuf>,
    /// The bodies that a group whose commit failed put or removed, whose files stay for the life
    /// of the store ([`Files::leave_to_the_sweep`]).
    left: BTreeSet<BodyRef>,
    /// Whether the sweep after an unclean stop is owed, since it could not see everything
    /// ([`Files::owe_sweep`]), or since a commit failed.
    owed: bool,
    /// What a put does between two tries of its move ([`moving::moved`]).
    pause: Pause,
    /// Whether a put syncs its file and the names of its folders. Only a store that a test opens
    /// to hold what the store keeps, and not the disk, syncs none.
    synced: bool,
    /// The files of bodies that the puts wrote and synced, which a test build counts so that a
    /// test holds the sync of a body.
    #[cfg(test)]
    bodies_synced: u64,
}

impl Files {
    /// The bodies under a folder, `<home>/blobs`, whose puts pause between two tries of a move
    /// with `pause`, and sync what they write where `synced` says so.
    pub(crate) fn new(root: PathBuf, pause: Pause, synced: bool) -> Self {
        Self {
            root,
            pending: Vec::new(),
            parts: Vec::new(),
            left: BTreeSet::new(),
            owed: false,
            pause,
            synced,
            #[cfg(test)]
            bodies_synced: 0,
        }
    }

    /// How many files of bodies the puts synced. Only a test build counts them.
    #[cfg(test)]
    pub(crate) fn bodies_synced(&self) -> u64 {
        self.bodies_synced
    }

    /// The folder.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Writes a body that passed, and gives its reference. This is the one write of a body. A part
    /// that it wrote and cannot remove waits on the list of parts ([`Files::remove_parts`]). Where
    /// a sync of a folder fails after the move, the file is on its name and its caller writes no
    /// row: the reference waits on the list of the bodies before the error is given, as the body
    /// of a put does, so that the end of the group removes the file where no row holds the body.
    pub(crate) fn put(&mut self, body: &Passed) -> Result<BodyRef, BlobError> {
        let bytes = body.body();
        let digest = hex(&Sha256::digest(bytes));
        let reference = BodyRef::try_from(format!("{SCHEME}:{digest}"))
            .map_err(|_| BlobError::Store(StoreError::new("a SHA-256 makes no reference")))?;
        let path = self.path_of(&digest);
        if path.exists() {
            return Ok(reference);
        }
        let folder = path.parent().unwrap_or(&self.root);
        let made: Vec<&Path> = folder
            .ancestors()
            .take_while(|above| *above != self.root.parent().unwrap_or(&self.root))
            .filter(|above| !above.exists())
            .collect();
        std::fs::create_dir_all(folder).map_err(stored)?;
        static TEMPORARY: AtomicU64 = AtomicU64::new(0);
        let beside = folder.join(format!(
            "{digest}.{}-{}{PART}",
            std::process::id(),
            TEMPORARY.fetch_add(1, Ordering::Relaxed)
        ));
        // Whether the file was synced, where it was written.
        let written = std::fs::File::create_new(&beside).and_then(|mut file| {
            file.write_all(bytes)?;
            match self.synced {
                true => crate::probe::layer::body(|| file.sync_all()).map(|()| true),
                false => Ok(false),
            }
        });
        #[cfg(test)]
        if let Ok(synced) = written {
            crate::sqlite::points::reached(crate::sqlite::points::Point::BodyWritten);
            self.bodies_synced += u64::from(synced);
        }
        let moved = written.and_then(|_| moving::moved(&beside, &path, Onto::Same, &self.pause));
        match moved {
            Ok(Moved::Moved) => {}
            Ok(Moved::There) => {
                // The name holds the same body: what this put wrote beside it goes.
                if std::fs::remove_file(&beside).is_err() {
                    self.parts.push(beside);
                }
                return Ok(reference);
            }
            Err(error) => {
                // What this put left beside the place goes with it, or waits; the next opening
                // after an unclean stop removes what a put that died left.
                if beside.exists() && std::fs::remove_file(&beside).is_err() {
                    self.parts.push(beside);
                }
                return Err(stored(error));
            }
        }
        #[cfg(test)]
        crate::sqlite::points::reached(crate::sqlite::points::Point::BodyMoved);
        // The name of the file, and of each folder that this put made, is on the disk.
        if self.synced {
            let names = synced(folder).and_then(|()| {
                made.into_iter()
                    .try_for_each(|above| synced(above.parent().unwrap_or(above)))
            });
            if let Err(error) = names {
                // The file is on its name, and the put writes no row: the body waits, as the
                // body of a put that did not last does.
                self.pending.push(reference);
                return Err(stored(error));
            }
        }
        Ok(reference)
    }

    /// The body of a reference that this store made, read and held to its hash: a reference of
    /// another scheme, or of a body that has no file, is unknown.
    pub(crate) fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        let Some(digest) = digest_of(body) else {
            return Err(BlobError::Unknown);
        };
        let bytes = match std::fs::read(self.path_of(digest)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(BlobError::Unknown);
            }
            Err(error) => return Err(stored(error)),
        };
        if hex(&Sha256::digest(&bytes)) != digest {
            return Err(BlobError::Store(StoreError::new(format!(
                "the body of {} is damaged: its content has another hash",
                body.as_str()
            ))));
        }
        Ok(bytes)
    }

    /// Removes the file of a body, and gives whether there was one. It writes nothing.
    pub(crate) fn remove(&self, body: &BodyRef) -> Result<bool, BlobError> {
        let Some(digest) = digest_of(body) else {
            return Ok(false);
        };
        match std::fs::remove_file(self.path_of(digest)) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(stored(error)),
        }
    }

    /// Removes what a put that died left beside the places of its bodies, and the file of every
    /// reference that `keep` does not keep, and gives how many files. `keep` gives an error where
    /// it cannot tell, and the file stays. It lists the folder once and reads no body, and it
    /// writes nothing. A file that the system does not let go now waits on the lists of the blob
    /// store.
    ///
    /// Where it cannot see everything, the sweep is owed ([`Files::owe_sweep`]): a folder of the
    /// bodies that it cannot list, an entry that it cannot read, and a reference that `keep`
    /// cannot tell. A name among the folders of the bodies that is no folder, by the kind that the
    /// listing gives of the name itself, holds no body: it is passed over and owes nothing.
    ///
    /// A link at any level below the folder of the bodies, a junction on Windows among them, is no
    /// part of the store, since the store makes none: the folder of the scheme, a folder of the
    /// bodies, or a name among the bodies. The sweep passes over it, whether it can be listed or
    /// not: it lists nothing through it, removes nothing through it and removes no link, and owes
    /// nothing for it. The folder of the bodies itself may stand behind a link, as a home on
    /// another drive does. A folder of the scheme that cannot be listed is an error, which its
    /// caller owes.
    pub(crate) fn sweep(
        &mut self,
        mut keep: impl FnMut(&BodyRef) -> Result<bool, BlobError>,
    ) -> Result<u64, BlobError> {
        let scheme = self.root.join(SCHEME);
        // The kind of the name itself, which a link does not change: a link is no folder.
        if std::fs::symlink_metadata(&scheme).is_ok_and(|found| found.file_type().is_symlink()) {
            return Ok(0);
        }
        let firsts = match std::fs::read_dir(&scheme) {
            Ok(firsts) => firsts,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(stored(error)),
        };
        let mut removed = 0;
        for first in firsts {
            let Ok(first) = first else {
                self.owed = true;
                break;
            };
            // The kind of the name itself, which a link does not change: a link is no folder.
            match first.file_type() {
                Ok(kind) if kind.is_dir() => {}
                Ok(_) => continue,
                Err(_) => {
                    self.owed = true;
                    continue;
                }
            }
            let Ok(files) = std::fs::read_dir(first.path()) else {
                self.owed = true;
                continue;
            };
            let first = first.path();
            let digits = first
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            for file in files {
                let Ok(file) = file else {
                    self.owed = true;
                    break;
                };
                match file.file_type() {
                    Ok(kind) if kind.is_symlink() => continue,
                    Ok(_) => {}
                    Err(_) => {
                        self.owed = true;
                        continue;
                    }
                }
                let name = file.file_name().to_string_lossy().into_owned();
                if name.ends_with(PART) {
                    match std::fs::remove_file(file.path()) {
                        Ok(()) => removed += 1,
                        Err(_) => self.parts.push(file.path()),
                    }
                    continue;
                }
                // A name that makes no reference of this store is no body of it, and stays.
                let Some(body) = digits
                    .as_ref()
                    .and_then(|digits| BodyRef::try_from(format!("{SCHEME}:{digits}{name}")).ok())
                else {
                    continue;
                };
                if digest_of(&body).is_none_or(|digest| self.path_of(digest) != file.path()) {
                    continue;
                }
                match keep(&body) {
                    Ok(false) => {}
                    Ok(true) => continue,
                    Err(_) => {
                        self.owed = true;
                        continue;
                    }
                }
                match std::fs::remove_file(file.path()) {
                    Ok(()) => removed += 1,
                    Err(_) => self.pending.push(body),
                }
            }
        }
        Ok(removed)
    }

    /// Removes the parts of puts that wait, and keeps on the list each that the system still does
    /// not let go.
    pub(crate) fn remove_parts(&mut self) {
        self.parts.retain(|part| match std::fs::remove_file(part) {
            Ok(()) => false,
            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
        });
    }

    /// Whether no body and no part waits, and no sweep is owed.
    pub(crate) fn nothing_waits(&self) -> bool {
        self.pending.is_empty() && self.parts.is_empty() && !self.owed
    }

    /// Holds that the sweep after an unclean stop is owed, since it could not see everything or
    /// failed: the close then leaves the store marked as not stopped cleanly, so that the next
    /// opening sweeps again.
    pub(crate) fn owe_sweep(&mut self) {
        self.owed = true;
    }

    /// Leaves to the sweep of the next opening the bodies that wait after the first `from` of the
    /// list, which are those of a group whose commit failed: the group began with `from` bodies
    /// waiting ([`Files::waiting`]). Whether that commit is on the disk is known only when the
    /// store is opened again, which recovers the journal where it holds the commit. So no file of
    /// theirs is removed for the life of the store, and the sweep is owed: the close leaves the
    /// store marked as not stopped cleanly, and the next opening keeps the file of each body whose
    /// row came back present and removes the others, as after an unclean stop. The bodies that
    /// waited before the group stay on the list, so the end of the group tries their files again.
    pub(crate) fn leave_to_the_sweep(&mut self, from: usize) {
        let from = from.min(self.pending.len());
        self.left.extend(self.pending.drain(from..));
        self.owed = true;
    }

    /// How many bodies wait on the list now: a group notes it when it begins.
    pub(crate) fn waiting(&self) -> usize {
        self.pending.len()
    }

    /// Whether the file of a body stays for the life of the store, left to the sweep of the next
    /// opening ([`Files::leave_to_the_sweep`]).
    pub(crate) fn left_to_the_sweep(&self, body: &BodyRef) -> bool {
        self.left.contains(body)
    }

    /// Keeps a body that waits: for the end of the transaction that put or removed it, or for the
    /// system to let its file go.
    pub(crate) fn defer(&mut self, body: BodyRef) {
        self.pending.push(body);
    }

    /// The bodies that waited, taken.
    pub(crate) fn take_pending(&mut self) -> Vec<BodyRef> {
        std::mem::take(&mut self.pending)
    }

    /// The file of a digest.
    fn path_of(&self, digest: &str) -> PathBuf {
        let (first, rest) = digest.split_at(2.min(digest.len()));
        self.root.join(SCHEME).join(first).join(rest)
    }
}

/// The digest of a reference of this store's scheme: 64 lowercase hexadecimal digits, which
/// `BodyRef` holds to for `sha256`.
fn digest_of(body: &BodyRef) -> Option<&str> {
    body.as_str()
        .strip_prefix(SCHEME)
        .and_then(|rest| rest.strip_prefix(':'))
}

/// Puts the names in a folder on the disk: on Linux and macOS a sync of the folder, which a
/// rename needs to last through a lost power supply. Windows gives the standard library no handle
/// of a folder to sync, and its file system logs the rename. A test build asks the test layer of
/// files first, which fails the sync where a test asks it to.
fn synced(folder: &Path) -> std::io::Result<()> {
    if cfg!(unix) {
        #[cfg(test)]
        crate::sqlite::unsynced::folder_synced()?;
        std::fs::File::open(folder)?.sync_all()?;
    }
    Ok(())
}

/// An error of the system as an error of the store.
fn stored(error: std::io::Error) -> BlobError {
    BlobError::Store(StoreError::new(error))
}

/// Lowercase hexadecimal digits.
fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{FOLDER, Files, PART, SCHEME, clean};
    use crate::contract::BlobError;
    use crate::sqlite::moving::Pause;

    /// The calls that write a file, or move or copy one onto a name.
    const WRITES: &[&str] = &[
        "File::create",
        "create_new",
        "OpenOptions",
        "fs::write",
        "fs::rename",
        "moving::moved",
        "fs::copy",
        "fs::hard_link",
        "write_all",
    ];

    /// The calls that remove a file, which write nothing.
    const REMOVES: &[&str] = &["fs::remove_file", "fs::remove_dir"];

    /// The functions that may remove a file: the put, of what it left beside the place, and the
    /// removals and the sweep, which take no body.
    const REMOVERS: &[&str] = &[
        "put(&mut self, body: &Passed)",
        "remove(&self, body: &BodyRef)",
        "sweep(",
        "remove_parts(&mut self)",
    ];

    /// The files that may implement `Sanitizer` outside a folder named `sanitizer`: the sanitizer
    /// of phase 1 and the double of the suite in the contract, and the double of this block's
    /// tests, which passes every body.
    const SANITIZERS: &[&str] = &[
        "hive-store/src/contract/blobs.rs",
        "hive-store/src/contract/suite.rs",
        "hive-store/src/blobs/clean.rs",
    ];

    /// The Rust files under a folder, each with its path.
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                found.push(path);
            }
        }
    }

    /// No crate of the workspace implements `Sanitizer` outside the sanitizer's folders and the
    /// files that [`SANITIZERS`] names, since any implementation makes a pass through the gate.
    #[test]
    fn no_code_outside_the_sanitizer_implements_it() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        sources(&crates, &mut found);
        for path in found {
            let named = path.to_string_lossy().replace('\\', "/");
            let allowed = named.contains("/sanitizer/")
                || SANITIZERS.iter().any(|file| named.ends_with(file));
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            for line in source.lines() {
                let implements = line.trim_start().starts_with("impl")
                    && (line.contains(" Sanitizer for ") || line.contains("::Sanitizer for "));
                assert!(
                    allowed || !implements,
                    "{named}: `{}` implements the sanitizer outside its folders, which would make a pass through the gate of the blob store",
                    line.trim()
                );
            }
        }
    }

    /// The calls of a source that write or remove a file outside the functions that may, each as
    /// `<function>: <line>`. The code is read up to its module of tests; a line that is a comment
    /// is no call.
    fn misplaced(source: &str) -> Vec<String> {
        let code = source
            .split("#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or_default();
        let mut function = "";
        let mut found = Vec::new();
        for line in code.lines() {
            let trimmed = line.trim_start();
            let signature = ["pub(crate) ", "pub(super) ", "pub "]
                .iter()
                .find_map(|visibility| trimmed.strip_prefix(visibility))
                .unwrap_or(trimmed);
            if let Some(rest) = signature.strip_prefix("fn ") {
                function = rest;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            let writes = WRITES.iter().any(|write| line.contains(write));
            let removes = REMOVES.iter().any(|remove| line.contains(remove));
            let allowed = if writes {
                function.starts_with("put(&mut self, body: &Passed)")
            } else {
                !removes || REMOVERS.iter().any(|remover| function.starts_with(remover))
            };
            if !allowed {
                found.push(format!("{function}: {}", line.trim()));
            }
        }
        found
    }

    /// The source of this folder writes a file in `put` alone, and `put` takes a pass. A file is
    /// removed in `put`, `remove` and `sweep` alone, none of which writes one.
    #[test]
    fn the_blob_store_writes_in_one_function_and_it_takes_a_pass() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("blobs");
        let mut found = Vec::new();
        sources(&folder, &mut found);
        assert!(
            found.iter().any(|path| path.ends_with("mod.rs")),
            "{} holds no source",
            folder.display()
        );
        for path in found {
            let source = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let misplaced = misplaced(&source);
            assert!(
                misplaced.is_empty(),
                "{}: {misplaced:?} writes or removes a file outside `put`, the one write of a body, which takes a pass",
                path.display()
            );
        }
    }

    /// The scan of the gate finds a write outside `put`, in a function of any visibility, and a
    /// removal outside the functions that may remove.
    #[test]
    fn the_scan_of_the_gate_finds_a_write_outside_put() {
        let source = "\
impl Files {
    pub fn put(&mut self, body: &Passed) -> Result<BodyRef, BlobError> {
        std::fs::rename(&beside, &path)?;
    }
    pub(crate) fn leak(&self, bytes: &[u8]) {
        let _ = std::fs::write(self.root.join(\"leak\"), bytes);
    }
    fn prune(&self) {
        let _ = std::fs::remove_file(self.root.join(\"old\"));
    }
    // std::fs::write in a comment is no call
}
#[cfg(test)]
mod tests {
    fn writes() { std::fs::write(\"x\", b\"\").unwrap(); }
}
";
        let found = misplaced(source);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("leak(&self"), "{found:?}");
        assert!(found[1].starts_with("prune(&self"), "{found:?}");
    }

    /// A body put twice is one file with one reference, read back as it passed, and a
    /// reference of another body is unknown.
    #[test]
    fn a_body_put_twice_is_one_file_read_back_as_it_passed() {
        let home = hive_testkit::runner::home::Home::new("blob-files").unwrap();
        let mut files = Files::new(home.folder().join(FOLDER), Pause::none(), true);
        let once = files.put(&clean::passed(b"a body")).unwrap();
        let twice = files.put(&clean::passed(b"a body")).unwrap();
        assert_eq!(once, twice);
        assert_eq!(files.get(&once).unwrap(), b"a body");
        let other =
            hive_core::body::BodyRef::try_from(format!("sha256:{}", "0".repeat(64))).unwrap();
        assert!(matches!(files.get(&other), Err(BlobError::Unknown)));
        let mut names = Vec::new();
        files_under(&home.folder().join(FOLDER), &mut names);
        assert_eq!(
            names.len(),
            1,
            "one body is one file and nothing beside it: {names:?}"
        );
    }

    /// Every file under a folder.
    fn files_under(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files_under(&path, found);
            } else {
                found.push(path);
            }
        }
    }

    /// The sweep removes what a put that died left beside a place, and nothing else.
    #[test]
    fn the_sweep_removes_what_a_put_left_beside_and_nothing_else() {
        let home = hive_testkit::runner::home::Home::new("blob-sweep").unwrap();
        let mut files = Files::new(home.folder().join(FOLDER), Pause::none(), true);
        assert_eq!(
            files.sweep(|_| Ok(true)).unwrap(),
            0,
            "a store with no body has nothing to sweep"
        );
        let kept = files.put(&clean::passed(b"a body")).unwrap();
        let digest = kept.as_str().strip_prefix("sha256:").unwrap();
        let left = home
            .folder()
            .join(FOLDER)
            .join(SCHEME)
            .join(&digest[..2])
            .join(format!("{digest}.1-0{PART}"));
        std::fs::write(&left, b"half of a bo").unwrap();
        assert_eq!(files.sweep(|_| Ok(true)).unwrap(), 1);
        assert!(!left.exists(), "the sweep left {}", left.display());
        assert_eq!(
            files.get(&kept).unwrap(),
            b"a body",
            "the sweep kept the body"
        );
    }

    /// A removed file is gone, and a second removal finds none.
    #[test]
    fn a_removed_file_is_gone() {
        let home = hive_testkit::runner::home::Home::new("blob-remove").unwrap();
        let mut files = Files::new(home.folder().join(FOLDER), Pause::none(), true);
        let body = files.put(&clean::passed(b"a body")).unwrap();
        assert!(files.remove(&body).unwrap());
        assert!(matches!(files.get(&body), Err(BlobError::Unknown)));
        assert!(!files.remove(&body).unwrap());
    }
}
