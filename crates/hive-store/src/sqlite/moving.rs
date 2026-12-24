//! The one move of a file onto its name, which the copy before a migration, the put of a body and
//! `hive db backup` share.
//!
//! A file is written under a name of its own beside its place, synced, and moved onto its name, so
//! that a reader never finds half of it under the name. Windows refuses the move while another
//! program holds the file open without sharing its deletion, as a scanner of endpoint protection
//! does with a new file, or while it holds so the file that the name holds: the system then says a
//! sharing violation (32) or a denied access (5). The move is then tried again, [`MOVE_TRIES`]
//! times at the most, with a [`Pause`] between two tries that its caller gives. The store never
//! waits on its own: [`super::SqliteStore::open`] takes the pause and keeps it for the store's life,
//! the daemon and `hive db` give one that waits on the timer of the daemon's sources, and a test
//! gives one that counts the tries and waits for nothing. Linux and macOS move a file that another
//! program holds open, so there the first try is the last.
//!
//! What stands under the name decides the rest ([`Onto`]): a backup replaces no file, the copy
//! before a migration replaces a copy of another state, and a body under its name is the same body,
//! since the name is the hash of the body.

use core::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

/// How often a move onto a name is tried, where another program holds the file.
pub const MOVE_TRIES: u32 = 20;

/// What a caller does between two tries of a move, told of the refusal: it waits, or in a test it
/// counts. It is cheap to clone, and a store keeps it for its life.
#[derive(Clone)]
pub struct Pause(Arc<dyn Fn(&io::Error) + Send + Sync>);

impl Pause {
    /// A pause that runs `pause` between two tries.
    pub fn new(pause: impl Fn(&io::Error) + Send + Sync + 'static) -> Self {
        Self(Arc::new(pause))
    }

    /// Runs the pause after a try that `refusal` ended.
    pub(crate) fn runs(&self, refusal: &io::Error) {
        (self.0)(refusal);
    }

    /// A pause that waits for nothing, so that every try follows the one before at once: for a
    /// test, and for a caller that would rather fail soon than wait.
    pub fn none() -> Self {
        Self::new(|_| {})
    }
}

impl fmt::Debug for Pause {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pause")
    }
}

/// What a move does where its name is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Onto {
    /// The name is looked at before each try, and a file that is there, or that came meanwhile, is
    /// not replaced: the move fails with `AlreadyExists`. A backup moves so.
    Free,
    /// A file under the name is replaced, at once, so that a stop leaves the one or the other
    /// whole. The copy before a migration moves so.
    Replaced,
    /// A file under the name holds what the part holds, so a move that is refused while the name
    /// is taken is done: the caller removes the part. A body moves so, since its name is its hash.
    Same,
}

/// How a move ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moved {
    /// The part is under the name.
    Moved,
    /// The move was refused, and the name holds the same content already ([`Onto::Same`]). The
    /// part stays for its caller to remove.
    There,
}

/// Moves `part` onto `name`, with what stands there decided by `onto`, and tries again, `pause`
/// apart and [`MOVE_TRIES`] times at the most, where another program holds a file of the move
/// ([`held_open`]). Any other refusal is not tried again. An error names the part, the name and
/// the tries.
pub fn moved(part: &Path, name: &Path, onto: Onto, pause: &Pause) -> io::Result<Moved> {
    let mut tries = 1;
    loop {
        if onto == Onto::Free && taken(name) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} is there already, and {} is not moved over it",
                    name.display(),
                    part.display()
                ),
            ));
        }
        match std::fs::rename(part, name) {
            Ok(()) => return Ok(Moved::Moved),
            Err(_) if onto == Onto::Same && taken(name) => return Ok(Moved::There),
            Err(error) if tries < MOVE_TRIES && held_open(&error) => {
                pause.runs(&error);
                tries += 1;
            }
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!(
                        "{} was not moved onto {} after {tries} tries: {error}",
                        part.display(),
                        name.display()
                    ),
                ));
            }
        }
    }
}

/// Whether the system refused because another program holds a file of the move open: a sharing
/// violation or a denied access on Windows, which a scanner causes while it reads a new file. On
/// Linux and macOS no refusal is one.
pub fn held_open(error: &io::Error) -> bool {
    /// `ERROR_SHARING_VIOLATION`.
    const SHARING_VIOLATION: i32 = 32;
    /// `ERROR_ACCESS_DENIED`.
    const ACCESS_DENIED: i32 = 5;
    cfg!(windows)
        && matches!(
            error.raw_os_error(),
            Some(SHARING_VIOLATION | ACCESS_DENIED)
        )
}

/// Whether a name is taken by any entry, a link that leads nowhere among them.
fn taken(name: &Path) -> bool {
    std::fs::symlink_metadata(name).is_ok()
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use hive_testkit::runner::home::Home;

    use super::{MOVE_TRIES, Moved, Onto, Pause, moved};

    /// A file held open by this process as a scanner of endpoint protection holds a new file: on
    /// Windows it shares reading alone, so that the system refuses to move the file, to move
    /// another over it, and to remove it. Linux and macOS move and remove an open file.
    fn held(file: &Path) -> std::fs::File {
        let mut open = std::fs::OpenOptions::new();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            /// `FILE_SHARE_READ`: others may read the file, and neither write, move nor remove it.
            const SHARE_READ: u32 = 1;
            open.share_mode(SHARE_READ);
        }
        open.open(file)
            .unwrap_or_else(|error| panic!("{} opens: {error}", file.display()))
    }

    /// A part and its name in a home of the kit, the part written.
    fn part_in(home: &Home) -> (PathBuf, PathBuf) {
        let name = home.folder().join("a copy");
        let part = home.folder().join("a copy.part");
        std::fs::write(&part, b"a copy").expect("the part is written");
        (part, name)
    }

    /// A pause that counts its calls, and runs `at` with the number of each.
    fn counting(at: impl Fn(u32) + Send + Sync + 'static) -> (Pause, Arc<AtomicU32>) {
        let calls = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&calls);
        let pause = Pause::new(move |_| at(counted.fetch_add(1, Ordering::SeqCst) + 1));
        (pause, calls)
    }

    /// On Windows a part that another program holds open, which the pause lets go of at its second
    /// call, is moved at the third try. Linux and macOS move it at the first.
    #[test]
    fn a_held_part_is_moved_once_its_holder_lets_go() {
        let home = Home::new("move-held").expect("a home of the kit");
        let (part, name) = part_in(&home);
        let holder = Arc::new(Mutex::new(Some(held(&part))));
        let letting = Arc::clone(&holder);
        let (pause, calls) = counting(move |call| {
            if call == 2 {
                *letting.lock().expect("no panic held the lock") = None;
            }
        });
        let done = moved(&part, &name, Onto::Free, &pause).expect("the part is moved");
        assert_eq!(done, Moved::Moved);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            if cfg!(windows) { 2 } else { 0 },
            "the pauses before the try that moved"
        );
        assert_eq!(
            std::fs::read(&name).expect("the name holds the part"),
            b"a copy"
        );
        assert!(!part.exists(), "the part is moved, not copied");
        drop(holder);
    }

    /// On every system, a refusal that is not a held file is not tried again: a part that is not
    /// there, and a name that a file takes where nothing may be replaced. The error names the part.
    #[test]
    fn a_refusal_that_is_no_held_file_is_not_tried_again() {
        let home = Home::new("move-refused").expect("a home of the kit");
        let (pause, calls) = counting(|_| {});
        let missing = home.folder().join("a part that is not there");
        let error = moved(&missing, &home.folder().join("a name"), Onto::Free, &pause)
            .expect_err("a part that is not there is not moved");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert!(
            error.to_string().contains(&*missing.to_string_lossy())
                && error.to_string().contains("after 1 tries"),
            "the error names the part and the tries: {error}"
        );

        let (part, name) = part_in(&home);
        std::fs::write(&name, b"a file of the person").expect("a file takes the name");
        let error = moved(&part, &name, Onto::Free, &pause).expect_err("a backup replaces no file");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read(&name).expect("the file of the person"),
            b"a file of the person"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0, "nothing was tried again");
    }

    /// On Windows a part that another program holds for good is tried [`MOVE_TRIES`] times, and the
    /// move then fails with a message that names the part, which stays whole beside its name.
    /// Linux and macOS move it at the first try.
    #[test]
    fn a_part_held_for_good_is_tried_a_bounded_number_of_times() {
        let home = Home::new("move-held-long").expect("a home of the kit");
        let (part, name) = part_in(&home);
        let holder = held(&part);
        let (pause, calls) = counting(|_| {});
        let done = moved(&part, &name, Onto::Replaced, &pause);
        drop(holder);
        if cfg!(windows) {
            let error = done.expect_err("a part held for good is not moved");
            assert!(
                error.to_string().contains(&*part.to_string_lossy())
                    && error
                        .to_string()
                        .contains(&format!("after {MOVE_TRIES} tries")),
                "the error names the part and the tries: {error}"
            );
            assert_eq!(
                calls.load(Ordering::SeqCst),
                MOVE_TRIES - 1,
                "a pause between each two tries"
            );
            assert_eq!(std::fs::read(&part).expect("the part stays"), b"a copy");
            assert!(
                !name.exists(),
                "a move that failed leaves nothing under the name"
            );
        } else {
            assert_eq!(
                done.expect("Linux and macOS move an open file"),
                Moved::Moved
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
        }
    }

    /// A body whose move is refused while its name holds a file is the body that is there: on
    /// Windows a name that another program holds refuses the move, which ends as done and leaves
    /// the part to its caller, and Linux and macOS replace the file with the same bytes. Nothing is
    /// tried again.
    #[test]
    fn a_body_onto_a_name_that_another_program_holds_is_the_body_there() {
        let home = Home::new("move-same").expect("a home of the kit");
        let (part, name) = part_in(&home);
        std::fs::write(&name, b"a copy").expect("the body is under its name");
        let holder = held(&name);
        let (pause, calls) = counting(|_| {});
        let done = moved(&part, &name, Onto::Same, &pause).expect("the move is done");
        drop(holder);
        assert_eq!(
            done,
            if cfg!(windows) {
                Moved::There
            } else {
                Moved::Moved
            }
        );
        assert_eq!(
            part.exists(),
            cfg!(windows),
            "the part is left to its caller"
        );
        assert_eq!(std::fs::read(&name).expect("the body"), b"a copy");
        assert_eq!(calls.load(Ordering::SeqCst), 0, "nothing was tried again");
    }
}
