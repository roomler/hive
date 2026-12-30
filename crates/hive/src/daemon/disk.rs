//! The disk of this node, as the daemon asks it for folders and for the files of the registry.
//!
//! **No job of the writer asks it.** Every session waits for the one thread that writes the log, so a folder on a drive that
//! gives no answer would hold up all of them. What a job needs of the disk is read before it, on another thread: the folder of a
//! session and its checkouts by the picture (`picture.rs`), those of a launch and of a confirmation as its request comes
//! (`placing/laid.rs`). The debug build holds that: a job that asks here panics, and with it each test in which one does, so the
//! tests that start the program hold it over all that they do.
//!
//! It holds no job that asks in another way. The files of Hive's own home are read so, as the records of the sessions that Hive
//! launched: they lie where the log lies. Most tests of the library are left out, since they have a hub without a picture. Those
//! that serve a whole daemon by `OverHttp` of `listen.rs` hold it (`Hub::asks_no_disk`).

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};

use hive_core::place::links::Stands;
use hive_core::place::{Folder, System};
use hive_registry::file::{Disk as Read, Files, Item, Stamp, Standing};
use hive_store::ingest::places::{Disk as Placed, Resolution, Resolve};

thread_local! {
    /// Whether this thread runs a job of the writer.
    static WRITES: Cell<bool> = const { Cell::new(false) };
    /// Whether a test of the library holds the rule here.
    static IS_HELD: Cell<bool> = const { Cell::new(!cfg!(test)) };
}

/// Sets a mark of the thread back to what it was, also where a job panics.
struct Before(bool);

impl Drop for Before {
    fn drop(&mut self) {
        WRITES.set(self.0);
    }
}

/// Runs `job` as one of the writer, which asks no disk. So it is for what is called behind a job, which the same thread runs.
pub fn asking_none<T>(job: impl FnOnce() -> T) -> T {
    let _before = Before(WRITES.replace(true));
    job()
}

/// Whether this thread runs a job of the writer.
#[cfg(test)]
pub fn is_a_job() -> bool {
    WRITES.get()
}

/// Holds the rule on this thread from now on, where it runs jobs: a test of the library whose hub has a picture says so in a job.
#[cfg(test)]
pub fn is_held_here() {
    IS_HELD.set(true);
}

/// Notes that somebody asks the disk.
fn asked() {
    debug_assert!(
        !(WRITES.get() && IS_HELD.get()),
        "a job of the writer asks the disk, and every session waits for it (daemon/disk.rs)"
    );
}

/// The files of this node.
#[derive(Clone, Copy, Debug)]
pub struct FilesOnDisk;

impl Files for FilesOnDisk {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        asked();
        Read.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        asked();
        Read.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        asked();
        Read.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        asked();
        Read.canonical(path)
    }

    fn entries(&self, folder: &Path) -> io::Result<Vec<Item>> {
        asked();
        Read.entries(folder)
    }

    fn standing(&self, path: &Path) -> io::Result<Standing> {
        asked();
        Read.standing(path)
    }

    fn read_here(&self, file: &Path) -> io::Result<Vec<u8>> {
        asked();
        Read.read_here(file)
    }
}

/// The folders of this node.
#[derive(Clone, Copy, Debug)]
pub struct FoldersOnDisk;

impl Resolve for FoldersOnDisk {
    fn system(&self) -> System {
        Placed.system()
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        asked();
        Placed.resolve(folder)
    }

    fn resolve_where(&self, folder: &Folder, may: &dyn Fn(&Folder) -> bool) -> Resolution {
        asked();
        Placed.resolve_where(folder, may)
    }

    fn stands(&self, path: &str) -> Stands {
        asked();
        Placed.stands(path)
    }
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::*;

    /// Each question of a job is refused in the debug build, and none beside it: before it, after it, and after one that
    /// panicked.
    #[test]
    #[cfg(debug_assertions)]
    fn a_job_of_the_writer_that_asks_the_disk_panics() {
        let here = std::env::temp_dir();
        let folder = Folder::new(here.to_str().expect("a text")).expect("a folder");
        let text = folder.as_str();
        let questions: [(&str, &(dyn Fn() + std::panic::RefUnwindSafe)); 10] = [
            ("items", &|| drop(FilesOnDisk.items(&here))),
            ("stamp", &|| drop(FilesOnDisk.stamp(&here))),
            ("read", &|| drop(FilesOnDisk.read(&here))),
            ("canonical", &|| drop(FilesOnDisk.canonical(&here))),
            ("entries", &|| drop(FilesOnDisk.entries(&here))),
            ("standing", &|| drop(FilesOnDisk.standing(&here))),
            ("read_here", &|| drop(FilesOnDisk.read_here(&here))),
            ("resolve", &|| drop(FoldersOnDisk.resolve(&folder))),
            ("resolve_where", &|| {
                drop(FoldersOnDisk.resolve_where(&folder, &|_| true));
            }),
            ("stands", &|| drop(FoldersOnDisk.stands(text))),
        ];
        is_held_here();
        for (name, question) in questions {
            question();
            assert!(catch_unwind(|| asking_none(question)).is_err(), "{name}");
            question();
        }
    }
}
