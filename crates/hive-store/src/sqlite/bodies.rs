//! The table `bodies`: each reference that the store gave for a body, and whether the body was
//! removed since. The file of a body is the blob store's (`crate::blobs`); this module keeps its
//! row, on the connection of the writer, in an order that holds two rules: a reference that the
//! store gave has its file, until the store removed the body; and a file under the folder of the
//! bodies is the file of a reference whose row is there and not marked removed, once the
//! transaction that wrote or removed it is over.
//!
//! A put and a removal run in the group that is open, and outside one in a group of their own,
//! which commits before they return, as an append does.
//!
//! - **A put** writes the file first and its row after it ([`put`]), and the body waits for the
//!   end of its group: its commit, or its rollback. Where its row did not last, because the put
//!   failed, its job was dropped, or SQLite or the writer rolled its group back before the
//!   commit, its file goes then ([`settle`]). A body that was held before keeps its file, since
//!   its row is there.
//! - **A put whose sync is owed**, of a job that asks only that what it wrote be written, writes a
//!   mark beside the row, in `bodies_owed`. The mark goes with a later group that changes a row, once
//!   the file is synced ([`unmark`]), or at the close.
//! - **A removal** marks the row first and removes the file once the mark is committed
//!   ([`remove`]): at the end of its group, and only where the mark is still there then, since a
//!   job that was dropped took its mark back. A removal whose mark is committed is done, whatever
//!   the system does with the file.
//! - **A commit that fails** may be on the disk all the same: the journal may hold it, and the
//!   next opening recovers it. Its outcome is known only then, so the files of the bodies that its
//!   group put or removed stay for the life of the store, whatever a later group does, and the
//!   sweep of the next opening is owed: it keeps the file of each body whose row came back present
//!   and removes the others. In the store as it stands, a body that the group put reads as
//!   unknown, and a put of it again writes its row and its file.
//! - **The removals that wait.** A file that the system does not let go, of a removal or of a put
//!   that did not last, and the part of a put that failed, wait on a list of the blob store. The
//!   store tries the list again where it would write anyway: at the end of every group, one whose
//!   commit failed among them, and at its close. A commit that fails leaves to the sweep only the
//!   bodies of its own group. Where something is left at the close, the close leaves the store
//!   marked as not stopped cleanly, so that the next opening sweeps.
//! - **The opening after an unclean stop** holds each body with such a mark to its hash first
//!   ([`hold`]), since a loss of power may have taken its file or a part of it. One that holds is
//!   synced. One that does not is unknown: its row goes, and so its file. One that it cannot open waits
//!   for the syncer. It reads no other body.
//!   Then it sweeps the folder of the bodies once ([`sweep`]): it
//!   removes what a put that died left beside its place, and every file whose reference has no
//!   row or a row marked removed, such as the file of a process that died between its move and
//!   its commit. The sweep reads no body, and it passes over every link below the folder of the bodies,
//!   which may itself stand behind one. What it cannot remove waits on the list. Where it cannot
//!   see everything, a folder of the bodies that it cannot list, an entry or a row that it cannot
//!   read, or where it fails, the sweep is owed: the close leaves the store marked as not stopped
//!   cleanly, so that the next opening sweeps again.

use hive_core::body::BodyRef;
use rusqlite::{Connection, OptionalExtension as _, params};

use crate::blobs::{Files, Held};
use crate::contract::{BlobError, Passed, StoreError};

/// The row of a reference that a put gave: made at the first put of the body, and marked present
/// again where the body was removed and is put again.
pub const PUT: &str = "INSERT INTO bodies (reference, size) VALUES (?1, ?2) ON CONFLICT (reference) DO UPDATE SET removed = 0";

/// Whether the body of a reference was removed, where the store gave the reference.
pub const REMOVED: &str = "SELECT removed FROM bodies WHERE reference = ?1";

/// The mark of a removal.
pub const REMOVE: &str = "UPDATE bodies SET removed = 1 WHERE reference = ?1";

/// Whether the store holds the body of a reference and its file was synced: the row is there, not
/// marked removed, and no mark says that its sync is owed.
pub const KEPT: &str = "SELECT EXISTS (SELECT 1 FROM bodies WHERE reference = ?1 AND removed = 0) AND NOT EXISTS (SELECT 1 FROM bodies_owed WHERE reference = ?1)";

/// The mark of a body whose sync is owed.
pub const OWE: &str = "INSERT OR IGNORE INTO bodies_owed (reference) VALUES (?1)";

/// The end of the mark of a body whose sync was owed.
pub const UNMARK: &str = "DELETE FROM bodies_owed WHERE reference = ?1";

/// Writes a body that passed, and then its row, with a mark where its sync is owed, and gives its
/// reference. It runs inside the transaction of a group, and the body waits for the end of the group
/// ([`settle`]).
pub(super) fn put(
    connection: &Connection,
    files: &mut Files,
    body: &Passed,
) -> Result<BodyRef, BlobError> {
    let put = files.put(body, &|body| {
        connection
            .query_row(KEPT, [body.as_str()], |row| row.get(0))
            .map_err(stored)
    })?;
    let reference = put.reference;
    let size = i64::try_from(body.body().len()).unwrap_or(i64::MAX);
    files.defer(reference.clone());
    connection
        .execute(PUT, params![reference.as_str(), size])
        .map_err(stored)?;
    if put.owed {
        connection
            .execute(OWE, [reference.as_str()])
            .map_err(stored)?;
    }
    Ok(reference)
}

/// Takes the marks of the bodies that were synced since. It runs inside the transaction of a group
/// that changes a row anyway. A mark that stays is no damage: the next opening after an unclean stop
/// reads one body more.
pub(super) fn unmark(connection: &Connection, files: &Files) {
    for body in files.unsynced().synced() {
        let _ = connection.execute(UNMARK, [body.as_str()]);
    }
}

/// Holds each body whose sync was owed at an unclean stop to its hash. One that holds is synced and
/// loses its mark. One that does not hold loses its row as well, so that its reference is unknown and
/// a put writes the body again, and the sweep after this removes its file. It runs inside a transaction of
/// the opening.
///
/// One whose file cannot be opened, since another program holds it, or does not read, keeps its mark and
/// waits for its sync as the body of a put does: the opening says no failure, and the store is synced through
/// nothing, not through what stood before the opening either, before a pass of the syncer synced that body
/// (`Syncer::opens_behind`). Where a sync fails, no further body is synced, each keeps its mark, the sweep is
/// owed, so that the next opening asks again, and the store has a sync that failed from its opening on
/// (`owed`, # A sync that fails). Where the home went, each body keeps its row and its mark and the sweep is
/// owed, so that the next opening of that home asks again.
///
/// It reads what the system says, which may be its memory and not the disk. So where the disk lost a write
/// and the daemon starts again without a start of the machine, a body holds here that a later loss of power
/// takes. And a folder that is there counts as one whose name is on the disk where no body waits, also one
/// that a put made whose job was dropped before the stop: a later put in it syncs its own name alone.
pub(super) fn hold(connection: &Connection, files: &mut Files) -> rusqlite::Result<()> {
    for text in owed(connection)? {
        let held = match BodyRef::try_from(text.clone()) {
            Ok(body) => files.held(&body),
            Err(_) => Ok(Held::Lost),
        };
        match held {
            Ok(Held::Synced) => {}
            Ok(Held::Waits) => continue,
            Ok(Held::Lost) => {
                connection.execute(
                    "DELETE FROM bodies WHERE reference = ?1 AND removed = 0",
                    [&text],
                )?;
            }
            Err(_) => {
                files.owe_sweep();
                continue;
            }
        }
        connection.execute(UNMARK, [&text])?;
    }
    Ok(())
}

/// The references of the bodies that wait for their sync.
pub(super) fn owed(connection: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut owed = connection.prepare("SELECT reference FROM bodies_owed")?;
    let owed = owed.query_map([], |row| row.get(0))?;
    owed.collect()
}

/// The body of a reference: unknown where the store gave no such reference, removed where its row
/// says so, and otherwise the file, held to its hash. A row without its file is an error of the
/// store, never an unknown reference.
pub(super) fn get(
    connection: &Connection,
    files: &Files,
    body: &BodyRef,
) -> Result<Vec<u8>, BlobError> {
    match removed(connection, body)? {
        None => Err(BlobError::Unknown),
        Some(true) => Err(BlobError::Removed),
        Some(false) => files.get(body).map_err(|error| match error {
            BlobError::Unknown => BlobError::Store(StoreError::new(format!(
                "the file of the body {} is missing under {}, and the store did not remove it",
                body.as_str(),
                files.root().display()
            ))),
            other => other,
        }),
    }
}

/// Removes a body: marks its row, and removes its file once the mark is committed. It runs inside
/// the transaction of a group, and the body waits for the end of the group ([`settle`]). It gives
/// whether there was a body to remove, and `false` for a reference that the store did not give or
/// whose body it removed before, whose file it removes again where the file stayed. A file that
/// the system does not let go waits on the list of the blob store, and the removal is done all the
/// same: its mark says so to every reader.
pub(super) fn remove(
    connection: &Connection,
    files: &mut Files,
    body: &BodyRef,
) -> Result<bool, BlobError> {
    let Some(before) = removed(connection, body)? else {
        return Ok(false);
    };
    if !before {
        connection
            .execute(REMOVE, [body.as_str()])
            .map_err(stored)?;
    }
    files.defer(body.clone());
    Ok(!before)
}

/// Settles the bodies that wait, once no transaction is open: the file of each whose row is gone
/// or marked removed goes, and each whose row holds it present stays and leaves the list. A file
/// that the system does not let go, and a row that cannot be read, stay on the list, and so does
/// a part of a put that the system did not let go before. The file of a body of a group whose
/// commit failed stays whatever its row says now, since the next opening may find the row that
/// the commit wrote ([`Files::leave_to_the_sweep`]). It gives whether nothing waits now.
pub(super) fn settle(connection: &Connection, files: &mut Files) -> bool {
    let mut waiting = files.take_pending();
    waiting.sort_by(|one, other| one.as_str().cmp(other.as_str()));
    waiting.dedup();
    for body in waiting {
        let present = match removed(connection, &body) {
            Ok(Some(false)) => true,
            Ok(None | Some(true)) => false,
            Err(_) => {
                files.defer(body);
                continue;
            }
        };
        if !present && !files.left_to_the_sweep(&body) && files.remove(&body).is_err() {
            files.defer(body);
        }
    }
    files.remove_parts();
    files.nothing_waits()
}

/// Sweeps the folder of the bodies after an unclean stop: what a put that died left beside a
/// place, and every file whose reference has no row or a row marked removed, go. A file goes only
/// where the sweep knows that its body is not held, so a file whose row cannot be read stays, as
/// it does in [`settle`], and the sweep is owed. It gives how many files went. What the system
/// does not let go waits on the list of the blob store.
pub(super) fn sweep(connection: &Connection, files: &mut Files) -> Result<u64, BlobError> {
    point!(Swept);
    let mut present = connection.prepare(REMOVED).map_err(stored)?;
    files.sweep(|body| {
        present
            .query_row([body.as_str()], |row| row.get::<_, bool>(0))
            .optional()
            .map(|removed| removed == Some(false))
            .map_err(stored)
    })
}

/// Whether the row of a reference says that its body was removed, and `None` where there is no
/// row.
fn removed(connection: &Connection, body: &BodyRef) -> Result<Option<bool>, BlobError> {
    connection
        .query_row(REMOVED, [body.as_str()], |row| row.get::<_, bool>(0))
        .optional()
        .map_err(stored)
}

/// An error of SQLite as an error of the blob store.
fn stored(error: rusqlite::Error) -> BlobError {
    BlobError::Store(StoreError::new(error))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use hive_core::body::BodyRef;
    use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use sha2::{Digest as _, Sha256};

    use super::super::local::Roots;
    use super::super::{Opened, SqliteStore};
    use crate::blobs::{FOLDER, clean};
    use crate::contract::{BlobError, Blobs};

    /// The draw that makes the id of a store of these tests.
    fn made() -> Draw {
        draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(4))
            .expect("a seeded source never fails")
    }

    /// Opens the store of a home, or fails the test.
    fn opened(home: &Home) -> Opened {
        opened_at(home.folder())
    }

    /// [`opened`], of the home at a path.
    fn opened_at(home: &Path) -> Opened {
        let pause = crate::sqlite::moving::Pause::none();
        SqliteStore::open(home, made(), &Roots::default(), pause)
            .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.display()))
    }

    /// The reference of a body, as the store makes it.
    fn reference_of(body: &[u8]) -> BodyRef {
        let digest: String = Sha256::digest(body)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        BodyRef::try_from(format!("sha256:{digest}")).expect("a reference of the scheme sha256")
    }

    /// The file of a reference in the blob store of a home.
    fn file_of(home: &Home, body: &BodyRef) -> PathBuf {
        file_at(home.folder(), body)
    }

    /// [`file_of`], of the home at a path.
    fn file_at(home: &Path, body: &BodyRef) -> PathBuf {
        let digest = body
            .as_str()
            .strip_prefix("sha256:")
            .expect("a reference of the scheme sha256");
        home.join(FOLDER)
            .join("sha256")
            .join(&digest[..2])
            .join(&digest[2..])
    }

    /// Writes a file of the test.
    fn write(file: &Path, bytes: &[u8]) {
        std::fs::write(file, bytes)
            .unwrap_or_else(|error| panic!("{} is written: {error}", file.display()));
    }

    /// A removed body gives `BlobError::Removed` and never `Unknown`, so its reference stays known,
    /// and its file is gone once the removal is committed: at once outside a group, and at the
    /// commit inside one, where a job that was dropped keeps the body. A second removal finds no
    /// body, a put of the same body makes it present again, and all of it lasts across a close.
    #[test]
    fn a_removed_body_is_removed_and_its_reference_stays() {
        let home = Home::new("body-removed").expect("a home of the kit");
        let mut store = opened(&home).store;
        let body = store
            .put(clean::passed(b"a transcript"))
            .expect("a body is put");
        assert!(
            file_of(&home, &body).exists(),
            "a put writes the file of its body"
        );
        assert!(
            store.remove_body(&body).expect("a removal"),
            "the first removal finds the body"
        );
        assert!(
            !file_of(&home, &body).exists(),
            "a removal outside a group removes the file at once"
        );
        assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Removed)));
        assert!(
            !store.remove_body(&body).expect("a removal"),
            "a second removal finds no body"
        );
        let never = reference_of(b"a body that the store never took");
        assert!(
            !store.remove_body(&never).expect("a removal"),
            "a reference that the store never gave has no body to remove"
        );
        assert!(matches!(
            Blobs::get(&store, &never),
            Err(BlobError::Unknown)
        ));

        let dropped = store
            .put(clean::passed(b"a body that a dropped job removes"))
            .expect("a body is put");
        let kept = store
            .put(clean::passed(b"a body that a kept job removes"))
            .expect("a body is put");
        store
            .begin_group(crate::sqlite::Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        assert!(store.remove_body(&dropped).expect("a removal"));
        store.drop_job().expect("the job is dropped");
        store.mark_job().expect("a job begins");
        assert!(store.remove_body(&kept).expect("a removal"));
        assert!(
            file_of(&home, &kept).exists(),
            "inside a group, the file stays until the group commits"
        );
        store.keep_job().expect("the job is kept");
        store.commit_group().expect("the group commits");
        assert!(
            !file_of(&home, &kept).exists(),
            "the commit of the group removes the file of its removal"
        );
        assert!(matches!(Blobs::get(&store, &kept), Err(BlobError::Removed)));
        assert_eq!(
            Blobs::get(&store, &dropped).expect("the body that the dropped job removed"),
            b"a body that a dropped job removes",
            "a job that was dropped took its removal back, and the body with its file stays"
        );

        assert_eq!(
            store
                .put(clean::passed(b"a transcript"))
                .expect("a body is put again"),
            body
        );
        assert_eq!(
            Blobs::get(&store, &body).expect("a body put again"),
            b"a transcript"
        );
        store.close().expect("the store closes");
        let store = opened(&home).store;
        assert_eq!(
            Blobs::get(&store, &body).expect("a body put again, after a close"),
            b"a transcript"
        );
        assert!(
            matches!(Blobs::get(&store, &kept), Err(BlobError::Removed)),
            "a removal lasts across a close"
        );
    }

    /// A file whose bytes are not those of its reference, or that is gone while its row says that
    /// the body is there, is an error of the store, which names the reference: never a body, and
    /// never an unknown reference.
    #[test]
    fn a_damaged_body_is_an_error_and_never_a_body() {
        let home = Home::new("body-damaged").expect("a home of the kit");
        let mut store = opened(&home).store;
        let body = store
            .put(clean::passed(b"a body as it passed"))
            .expect("a body is put");
        let file = file_of(&home, &body);
        for (damage, bytes) in [
            ("other bytes", b"a body as it was changed".as_slice()),
            ("half of the bytes", b"a body as".as_slice()),
            ("no bytes", b"".as_slice()),
        ] {
            write(&file, bytes);
            match Blobs::get(&store, &body) {
                Err(BlobError::Store(error)) => assert!(
                    error.to_string().contains(body.as_str())
                        && error.to_string().contains("damaged"),
                    "a body with {damage} gives an error that does not name its reference and the damage: {error}"
                ),
                other => panic!(
                    "a body with {damage} gives {other:?}, where it is an error of the store"
                ),
            }
        }
        std::fs::remove_file(&file).expect("the file is removed");
        match Blobs::get(&store, &body) {
            Err(BlobError::Store(error)) => assert!(
                error.to_string().contains(body.as_str()) && error.to_string().contains("missing"),
                "a body without its file gives an error that does not name its reference and the missing file: {error}"
            ),
            other => {
                panic!("a body without its file gives {other:?}, where it is an error of the store")
            }
        }
    }

    /// The opening after an unclean stop removes what a put that died left beside a place, of a
    /// body that is there and of one that never got its name, and the file of a body whose
    /// removal was committed while its file stayed. The bodies that are there stay.
    #[test]
    fn the_part_files_of_a_put_that_died_are_removed_at_the_opening() {
        let home = Home::new("body-part").expect("a home of the kit");
        let mut store = opened(&home).store;
        let kept = store.put(clean::passed(b"a body")).expect("a body is put");
        let removed = store
            .put(clean::passed(b"a removed body"))
            .expect("a body is put");
        assert!(store.remove_body(&removed).expect("a removal"));
        let beside = file_of(&home, &kept).with_extension("7-0.part");
        write(&beside, b"a bo");
        let never = file_of(&home, &reference_of(b"a body that never got its name"));
        let lone = never.with_extension("7-1.part");
        std::fs::create_dir_all(lone.parent().expect("a folder")).expect("the folder of a body");
        write(&lone, b"a body that never");
        write(&file_of(&home, &removed), b"a removed body");
        // No close: the stop is unclean, as the end of a process that died is.
        drop(store);
        let opened = opened(&home);
        assert!(
            opened.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        for (file, what) in [
            (&beside, "the part beside a body that is there"),
            (&lone, "the part of a body that never got its name"),
            (&file_of(&home, &removed), "the file of a removed body"),
        ] {
            assert!(
                !file.exists(),
                "the opening left {what}: {}",
                file.display()
            );
        }
        assert_eq!(
            Blobs::get(&opened.store, &kept).expect("the body that is there"),
            b"a body"
        );
        assert!(matches!(
            Blobs::get(&opened.store, &removed),
            Err(BlobError::Removed)
        ));
    }

    /// D18.1: the sweep after an unclean stop removes a file only where it knows that its body is
    /// not held. A row whose mark cannot be read, here a text where the mark goes, keeps its file,
    /// since its body may be held, and the body reads as an error of the store.
    #[test]
    fn a_row_whose_mark_cannot_be_read_keeps_its_file_through_a_sweep() {
        let home = Home::new("body-unread").expect("a home of the kit");
        let store = opened(&home).store;
        let body = reference_of(b"a body whose row cannot be read");
        let file = file_of(&home, &body);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder of a body");
        write(&file, b"a body whose row cannot be read");
        // The table of the store is strict and lets no other type in, so the test puts a table of
        // the same name in its place that does.
        store
            .connection
            .execute_batch(
                "DROP TABLE bodies; CREATE TABLE bodies (reference TEXT PRIMARY KEY, size INTEGER NOT NULL, removed NOT NULL DEFAULT 0);",
            )
            .expect("the table is put in place");
        store
            .connection
            .execute(
                "INSERT INTO bodies (reference, size, removed) VALUES (?1, 31, 'unknown')",
                [body.as_str()],
            )
            .expect("the row is written");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let opened = opened(&home);
        assert!(
            opened.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        assert!(
            file.exists(),
            "the sweep removed the file of a body whose row it could not read: {}",
            file.display()
        );
        assert!(
            matches!(Blobs::get(&opened.store, &body), Err(BlobError::Store(_))),
            "the row of the body cannot be read"
        );
        opened.store.close_read().expect("the store closes");
        assert!(
            opened_again_is_swept(&home),
            "the close after a sweep that could not read a row wrote the store clean"
        );
    }

    /// Opens the store of a home and closes it, and gives whether the opening swept the bodies.
    fn opened_again_is_swept(home: &Home) -> bool {
        use crate::sqlite::points::{Point, visits};
        let sweeps = visits(Point::Swept);
        let again = opened(home);
        let swept = again.checked.is_some() && visits(Point::Swept) == sweeps + 1;
        again.store.close_read().expect("the store closes");
        swept
    }

    /// D18.2 on every system: a sweep that fails as a whole, here because a file stands where the
    /// folder of the scheme goes, is owed. The opening succeeds, its close leaves the store marked
    /// as not stopped cleanly, and the next opening sweeps again, until a sweep sees everything.
    /// A name among the folders of the bodies that is no folder holds no body: the sweep passes
    /// over it and owes nothing.
    #[test]
    fn a_sweep_that_fails_is_owed_until_a_sweep_sees_everything() {
        let home = Home::new("body-sweep-fails").expect("a home of the kit");
        let store = opened(&home).store;
        let scheme = home.folder().join(FOLDER).join("sha256");
        std::fs::create_dir_all(home.folder().join(FOLDER)).expect("the folder of the bodies");
        write(&scheme, b"a file where the folder of the scheme goes");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let failed = opened(&home);
        assert!(
            failed.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        failed.store.close_read().expect("the store closes");
        assert!(
            opened_again_is_swept(&home),
            "the close after a sweep that failed wrote the store clean"
        );

        std::fs::remove_file(&scheme).expect("the person removes the file");
        let lone = scheme.join("zz");
        std::fs::create_dir_all(&scheme).expect("the folder of the scheme");
        write(&lone, b"a file where a folder of bodies goes");
        assert!(
            opened_again_is_swept(&home),
            "the close after a sweep that failed wrote the store clean"
        );
        assert!(
            !opened_again_is_swept(&home),
            "a sweep that saw everything but a name that is no folder is owed"
        );
        assert!(lone.exists(), "the sweep removed a name that is no folder");
    }

    /// Takes from a folder of a test the right to list it, and gives the guard that gives it back
    /// when the test ends, however it ends, so that its home can be removed. On Linux and macOS
    /// the mode of the folder takes it. On Windows a rule of the folder denies everyone the
    /// listing, `icacls <folder> /deny *S-1-1-0:(RD)`, and the guard removes the rules that deny
    /// everyone, `/remove:d`. Either is changed on the folder alone.
    fn unlisted(folder: &Path) -> Listed<'_> {
        // The guard comes first, so that a change that is made and then fails is given back too.
        let listed = Listed(folder);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o000))
                .expect("the folder can no longer be listed");
        }
        #[cfg(windows)]
        {
            let denied = icacls(folder, &["/deny", &format!("{EVERYONE}:(RD)")]);
            assert!(
                denied.as_ref().is_ok_and(|done| done.status.success()),
                "the listing of {} is denied: {denied:?}",
                folder.display()
            );
        }
        listed
    }

    /// The guard of [`unlisted`].
    struct Listed<'folder>(&'folder Path);

    impl Drop for Listed<'_> {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(self.0, std::fs::Permissions::from_mode(0o700));
            }
            #[cfg(windows)]
            let _ = icacls(self.0, &["/remove:d", EVERYONE]);
        }
    }

    /// The well-known identifier of everyone, as `icacls` takes it.
    #[cfg(windows)]
    const EVERYONE: &str = "*S-1-1-0";

    /// Runs `icacls` on a folder with the words of a change to its rules.
    #[cfg(windows)]
    fn icacls(folder: &Path, change: &[&str]) -> std::io::Result<std::process::Output> {
        // Each path is written again from its parts, with the separator of the system alone.
        let folder: PathBuf = folder.components().collect();
        std::process::Command::new("icacls")
            .arg(&folder)
            .args(change)
            .output()
    }

    /// D18.2 and D21.2: a folder of the bodies that cannot be listed holds a file with no row. The
    /// opening after an unclean stop leaves it, and its close leaves the store marked as not
    /// stopped cleanly. Once the folder can be listed, the next opening removes the file, and the
    /// close after it is clean. The superuser of Linux and macOS lists a folder whatever its mode,
    /// and on Windows an administrator who holds the right of backup, as on a hosted runner, lists
    /// it past the rule that denies everyone the listing. Where the folder can still be listed after
    /// the denial, the test cannot hold, and it says so.
    #[test]
    fn a_folder_of_the_bodies_that_cannot_be_listed_owes_the_sweep() {
        let home = Home::new("body-unlisted").expect("a home of the kit");
        let store = opened(&home).store;
        let orphan = file_of(&home, &reference_of(b"a body whose row is not there"));
        let folder = orphan.parent().expect("a folder").to_path_buf();
        std::fs::create_dir_all(&folder).expect("the folder of a body");
        write(&orphan, b"a body whose row is not there");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let listed = unlisted(&folder);
        if std::fs::read_dir(&folder).is_ok() {
            eprintln!(
                "{} can still be listed after its listing was denied: the test runs as an account \
                 that lists a folder past its rules, so it cannot hold here",
                folder.display()
            );
            return;
        }
        let first = opened(&home);
        assert!(
            first.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        first.store.close_read().expect("the store closes");
        drop(listed);
        assert!(
            orphan.exists(),
            "the sweep reached a file in a folder that cannot be listed"
        );
        assert!(
            opened_again_is_swept(&home),
            "the close after a sweep that could not list a folder wrote the store clean"
        );
        assert!(
            !orphan.exists(),
            "the sweep left the file once its folder can be listed"
        );
        assert!(
            !opened_again_is_swept(&home),
            "the close after a sweep that saw everything left the store to be swept"
        );
    }

    /// Makes a link to a folder: a link of the system on Linux and macOS, and on Windows a
    /// junction, whatever the node allows, so that every Windows node tests the same link, one that
    /// needs no right. It holds that what it made on Windows is a junction.
    fn linked(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).expect("a link is made");
        #[cfg(windows)]
        {
            // `mklink` reads a `/` as the start of a switch, so each path is written again from
            // its parts, with the separator of the system alone.
            let link: PathBuf = link.components().collect();
            let target: PathBuf = target.components().collect();
            let made = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(&link)
                .arg(&target)
                .output()
                .expect("cmd runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
            /// The tag of a junction, `IO_REPARSE_TAG_MOUNT_POINT`, as `fsutil` writes it.
            const JUNCTION: &str = "0xa0000003";
            let tag = std::process::Command::new("fsutil")
                .arg("reparsepoint")
                .arg("query")
                .arg(&link)
                .output()
                .expect("fsutil runs");
            assert!(
                String::from_utf8_lossy(&tag.stdout).contains(JUNCTION),
                "{} is a junction: {tag:?}",
                link.display()
            );
        }
    }

    /// D20: a link among the folders of the bodies, here to a folder outside the store that holds
    /// a file with the name of a body that no row holds, is no folder of the store. The sweep after
    /// an unclean stop lists nothing through it and removes nothing through it, and owes nothing
    /// for it, so the store closes clean.
    #[test]
    fn the_sweep_goes_through_no_link_among_the_folders_of_the_bodies() {
        let outside = Home::new("body-link-outside").expect("a home of the kit");
        let home = Home::new("body-link").expect("a home of the kit");
        let store = opened(&home).store;
        let body = reference_of(b"a body that no row holds, behind a link");
        let place = file_of(&home, &body);
        let digits = place.parent().expect("a folder");
        std::fs::create_dir_all(digits.parent().expect("a folder"))
            .expect("the folder of the scheme");
        let target = outside.folder().join("digits");
        std::fs::create_dir_all(&target).expect("a folder outside the store");
        let behind = target.join(place.file_name().expect("a name"));
        write(&behind, b"a body that no row holds, behind a link");
        linked(&target, digits);
        assert!(place.exists(), "the file is reached through the link");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let swept = opened(&home);
        assert!(
            swept.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        assert!(
            behind.exists(),
            "the sweep removed a file through a link: {}",
            behind.display()
        );
        swept.store.close_read().expect("the store closes");
        assert!(
            !opened_again_is_swept(&home),
            "a link among the folders of the bodies left the store to be swept"
        );
        assert!(behind.exists(), "the file behind the link stays");
    }

    /// D21.1: a link at the folder of the scheme, `blobs/sha256`, here to a folder outside the
    /// store that holds a file with the name of a body that no row holds, under a folder of two
    /// digits, is no folder of the store. The sweep after an unclean stop lists nothing through it
    /// and removes nothing through it, and owes nothing for it, so the store closes clean.
    #[test]
    fn the_sweep_goes_through_no_link_at_the_folder_of_the_scheme() {
        let outside = Home::new("body-scheme-outside").expect("a home of the kit");
        let home = Home::new("body-scheme").expect("a home of the kit");
        let store = opened(&home).store;
        let place = file_of(
            &home,
            &reference_of(b"a body that no row holds, behind a link"),
        );
        let digits = place.parent().expect("a folder");
        let scheme = digits.parent().expect("a folder");
        std::fs::create_dir_all(home.folder().join(FOLDER)).expect("the folder of the bodies");
        let target = outside.folder().join("sha256");
        let behind = target
            .join(digits.file_name().expect("a name"))
            .join(place.file_name().expect("a name"));
        std::fs::create_dir_all(behind.parent().expect("a folder"))
            .expect("a folder outside the store");
        write(&behind, b"a body that no row holds, behind a link");
        linked(&target, scheme);
        assert!(place.exists(), "the file is reached through the link");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let swept = opened(&home);
        assert!(
            swept.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        assert!(
            behind.exists(),
            "the sweep removed a file through a link at the folder of the scheme: {}",
            behind.display()
        );
        swept.store.close_read().expect("the store closes");
        assert!(
            !opened_again_is_swept(&home),
            "a link at the folder of the scheme left the store to be swept"
        );
        assert!(behind.exists(), "the file behind the link stays");
    }

    /// D21.1: a link among the bodies, under the name of a body that no row holds, is no body of
    /// the store: a link to a folder outside the store on every system, and on Linux and macOS a
    /// link to a file outside it as well. The sweep after an unclean stop removes neither the link
    /// nor what it leads to, and owes nothing for it, so the store closes clean.
    #[test]
    fn the_sweep_passes_over_a_link_among_the_bodies() {
        let outside = Home::new("body-named-outside").expect("a home of the kit");
        let home = Home::new("body-named").expect("a home of the kit");
        let store = opened(&home).store;
        let place = file_of(&home, &reference_of(b"a body that is a link to a folder"));
        std::fs::create_dir_all(place.parent().expect("a folder")).expect("a folder of the bodies");
        let target = outside.folder().join("folder");
        std::fs::create_dir_all(&target).expect("a folder outside the store");
        let inside = target.join("a file");
        write(&inside, b"a file outside the store");
        linked(&target, &place);
        #[cfg(unix)]
        let links = [(place, inside), linked_to_a_file(&home, &outside)];
        #[cfg(not(unix))]
        let links = [(place, inside)];
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let swept = opened(&home);
        assert!(
            swept.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        swept.store.close_read().expect("the store closes");
        for (link, behind) in &links {
            assert!(
                std::fs::symlink_metadata(link).is_ok_and(|found| found.file_type().is_symlink()),
                "the sweep removed a link among the bodies: {}",
                link.display()
            );
            assert!(
                behind.exists(),
                "the sweep removed a file behind a link: {}",
                behind.display()
            );
        }
        assert!(
            !opened_again_is_swept(&home),
            "a link among the bodies left the store to be swept"
        );
    }

    /// Makes a link among the bodies of a home, under the name of a body that no row holds, to a
    /// file outside the store, and gives the link and the file. Windows has no such test, since a
    /// link to a file there needs a right that a person may not hold.
    #[cfg(unix)]
    fn linked_to_a_file(home: &Home, outside: &Home) -> (PathBuf, PathBuf) {
        let place = file_of(home, &reference_of(b"a body that is a link to a file"));
        std::fs::create_dir_all(place.parent().expect("a folder")).expect("a folder of the bodies");
        let file = outside.folder().join("file");
        write(&file, b"a body that is a link to a file");
        std::os::unix::fs::symlink(&file, &place).expect("a link is made");
        (place, file)
    }

    /// D21.1: the folder of the bodies itself may stand behind a link, as a home on another drive
    /// does. A put writes behind it, and the sweep after an unclean stop removes a file there that
    /// no row holds, keeps the body that one holds, and owes nothing.
    #[test]
    fn the_folder_of_the_bodies_may_stand_behind_a_link() {
        let outside = Home::new("body-root-outside").expect("a home of the kit");
        let home = Home::new("body-root").expect("a home of the kit");
        let real = outside.folder().join("blobs");
        std::fs::create_dir_all(&real).expect("a folder outside the home");
        linked(&real, &home.folder().join(FOLDER));
        let mut store = opened(&home).store;
        let kept = store
            .put(clean::passed(b"a body behind a link"))
            .expect("a body is put");
        assert!(
            real.join("sha256").is_dir(),
            "the put wrote behind the link"
        );
        let orphan = file_of(&home, &reference_of(b"a body that no row holds"));
        std::fs::create_dir_all(orphan.parent().expect("a folder")).expect("a folder");
        write(&orphan, b"a body that no row holds");
        // No close: the stop is unclean, so the next opening sweeps.
        drop(store);
        let swept = opened(&home);
        assert!(
            swept.checked.is_some(),
            "the opening after an unclean stop checks the file"
        );
        assert!(
            !orphan.exists(),
            "the sweep left a file that no row holds behind the link of the folder of the bodies"
        );
        assert_eq!(
            Blobs::get(&swept.store, &kept).expect("the body that a row holds"),
            b"a body behind a link"
        );
        swept.store.close_read().expect("the store closes");
        assert!(
            !opened_again_is_swept(&home),
            "the folder of the bodies behind a link left the store to be swept"
        );
    }

    /// A put whose file is not written writes no row, so its reference is unknown, and never a
    /// reference without its body: the row comes after the file.
    #[test]
    fn a_put_that_fails_leaves_no_reference() {
        let home = Home::new("body-failed").expect("a home of the kit");
        let mut store = opened(&home).store;
        std::fs::create_dir_all(home.folder().join(FOLDER)).expect("the folder of the bodies");
        write(
            &home.folder().join(FOLDER).join("sha256"),
            b"a file where the folder of the bodies goes",
        );
        let failed = store.put(clean::passed(b"a body"));
        assert!(
            matches!(failed, Err(BlobError::Store(_))),
            "a put without the folder of its file gives {failed:?}"
        );
        let got = Blobs::get(&store, &reference_of(b"a body"));
        assert!(
            matches!(got, Err(BlobError::Unknown)),
            "a put that failed gave no reference, so its body is unknown, and the store gives {got:?}"
        );
    }

    /// The files below a folder, and none where it is not there.
    fn files_below(folder: &Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(files_below(&path));
            } else {
                files.push(path);
            }
        }
        files
    }

    /// How a home goes under its open store. Windows refuses each but the last.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Goes {
        Deleted,
        MovedAway,
        /// Moved away, and another home stands at its path.
        Replaced,
        /// A link above it, a junction on Windows, leads to a folder with another home.
        LedElsewhere,
    }

    impl Goes {
        const ALL: &[Self] = if cfg!(windows) {
            &[Self::LedElsewhere]
        } else {
            &[
                Self::Deleted,
                Self::MovedAway,
                Self::Replaced,
                Self::LedElsewhere,
            ]
        };

        /// Whether another home is at the path then.
        fn another(self) -> bool {
            matches!(self, Self::Replaced | Self::LedElsewhere)
        }
    }

    /// Two homes in a folder of the kit, `one/home` and `two/home`, and `at`, a link to `one`.
    struct Homes(Home);

    impl Homes {
        fn new(name: &str) -> Self {
            let homes = Self(Home::new(name).expect("a home of the kit"));
            for folder in ["one", "two"] {
                std::fs::create_dir(homes.at(folder)).expect("a folder");
            }
            linked(&homes.at("one"), &homes.at("at"));
            homes
        }

        fn at(&self, place: &str) -> PathBuf {
            place
                .split('/')
                .fold(self.0.folder().to_owned(), |path, name| path.join(name))
        }

        /// What takes the home at `at/home` away.
        fn goes(&self, how: Goes) -> impl FnOnce() + Send + use<> {
            let [at, one, two] = ["at", "one", "two"].map(|place| self.at(place));
            let away = self.at("away");
            move || {
                let home = one.join("home");
                match how {
                    Goes::Deleted => std::fs::remove_dir_all(&home).expect("the home is deleted"),
                    Goes::MovedAway | Goes::Replaced => {
                        std::fs::rename(&home, &away).expect("the home moves away");
                    }
                    Goes::LedElsewhere => leads(&at, &two),
                }
                if how == Goes::Replaced {
                    std::fs::rename(two.join("home"), &home).expect("another takes its place");
                }
            }
        }

        /// The home is at its path again, where it was not deleted.
        fn comes_back(&self, how: Goes) {
            let home = self.at("one/home");
            if how == Goes::LedElsewhere {
                return leads(&self.at("at"), &self.at("one"));
            }
            if how == Goes::Replaced {
                std::fs::rename(&home, self.at("two/home")).expect("the other home goes");
            }
            std::fs::rename(self.at("away"), home).expect("the home comes back");
        }
    }

    /// Leads a link, on Windows a junction, to another folder.
    fn leads(link: &Path, target: &Path) {
        let removed = if cfg!(windows) {
            std::fs::remove_dir(link)
        } else {
            std::fs::remove_file(link)
        };
        removed.expect("the link is removed");
        linked(target, link);
    }

    /// Where a home went under its store, no body is written, made or removed at its path. It goes before a body
    /// is put, or once the put looked at it and wrote the body beside its place, which is in the other home then
    /// where there is one. The other home holds a body that the store has too: the store removes its own, which is
    /// done at once by its mark, and the file goes once the home is back. So does what the put left beside.
    #[test]
    fn no_body_is_written_or_removed_in_a_home_that_went() {
        use std::sync::Mutex;

        use crate::sqlite::unsynced::{OfABody, on_the_bodies};

        for (how, while_put) in Goes::ALL
            .iter()
            .flat_map(|how| [(*how, false), (*how, true)])
        {
            let case = format!("{how:?}, while a body is put: {while_put}");
            let homes = Homes::new("body-went");
            let home = homes.at("at/home");
            let mut store = opened_at(&home).store;
            let of_both = store.put(clean::passed(b"a body of both"));
            let of_both = of_both.expect("a body is put");
            let mut its_store = opened_at(&homes.at("two/home")).store;
            let same = its_store.put(clean::passed(b"a body of both"));
            assert_eq!(same.expect("a body is put"), of_both);
            its_store.close().expect("the other store closes");

            let goes = homes.goes(how);
            if while_put {
                let goes = Mutex::new(Some(goes));
                let _steps = on_the_bodies(&homes.0, move |step, beside| {
                    if step == OfABody::Written
                        && let Some(goes) = goes.lock().expect("no test panics here").take()
                    {
                        goes();
                        if how.another() {
                            let folder = beside.parent().expect("the folder of the body");
                            std::fs::create_dir_all(folder)?;
                            write(beside, b"a new body");
                        }
                    }
                    Ok(())
                });
                let put = store.put(clean::passed(b"a new body"));
                assert!(matches!(put, Err(BlobError::Store(_))), "{case}: {put:?}");
            } else {
                goes();
                let put = store.put(clean::passed(b"a new body"));
                assert!(matches!(put, Err(BlobError::Store(_))), "{case}: {put:?}");
            }
            assert_eq!(
                store.blobs.nothing_waits(),
                !while_put,
                "{case}: what it left"
            );
            let removed = store.remove_body(&of_both);
            assert!(matches!(removed, Ok(true)), "{case}: {removed:?}");
            let read = Blobs::get(&store, &of_both);
            assert!(matches!(read, Err(BlobError::Removed)), "{case}: {read:?}");
            store.close().expect("the store closes");
            if how.another() {
                let its_own = [file_at(&home, &of_both)];
                assert_eq!(files_below(&home.join(FOLDER)), its_own, "{case}");
            } else {
                assert!(!home.exists(), "{case}: nothing is made at the path");
            }

            if how != Goes::Deleted {
                homes.comes_back(how);
                let again = opened_at(&home);
                assert!(again.checked.is_some(), "{case}: the sweep is owed");
                let left = files_below(&home.join(FOLDER));
                assert_eq!(
                    left,
                    Vec::<PathBuf>::new(),
                    "{case}: the sweep removes both"
                );
            }
        }
    }

    /// The home goes while its store opens after an unclean stop, once the database is open: before the bodies
    /// whose sync was owed are held to their hash, or before the sweep. Each body of another home that is at the
    /// path then stays, and no later put writes there. The home that went loses no body either: its next opening
    /// finds each whole, and sweeps again.
    #[test]
    fn an_opening_whose_home_goes_takes_no_body_of_another_and_loses_none() {
        use crate::sqlite::points::{Point, once_at};

        let points = [Point::Reread, Point::Swept];
        for (how, point) in (Goes::ALL.iter()).flat_map(|how| points.map(|point| (*how, point))) {
            let case = format!("{how:?} at the point {}", point.name());
            let homes = Homes::new("body-opening");
            let home = homes.at("at/home");
            let mut store = opened_at(&home).store;
            let owed = store.put(clean::passed(b"a body whose sync was owed"));
            let owed = owed.expect("a body is put");
            (store.connection.execute(super::OWE, [owed.as_str()])).expect("its mark is written");
            // No close: the stop is unclean, so the next opening asks after the body and sweeps.
            drop(store);
            let mut its_store = opened_at(&homes.at("two/home")).store;
            let mut its_own = [b"one".as_slice(), b"two", b"three"].map(|body| {
                let put = its_store.put(clean::passed(body));
                file_at(&home, &put.expect("a body is put"))
            });
            its_own.sort();
            its_store.close().expect("the other store closes");

            once_at(point, homes.goes(how));
            let mut store = opened_at(&home).store;
            let put = store.put(clean::passed(b"a new body"));
            assert!(matches!(put, Err(BlobError::Store(_))), "{case}: {put:?}");
            // Nobody reads the log of a home that went, so that alone would leave the mark of the stop.
            store.damaged.is_as_after_a_clean_stop();
            store.close().expect("the store closes");
            if how.another() {
                let mut stand = files_below(&home.join(FOLDER));
                stand.sort();
                assert_eq!(stand, its_own, "{case}: the bodies of the other home");
            } else {
                assert!(!home.exists(), "{case}: nothing is made at the path");
            }

            if how != Goes::Deleted {
                homes.comes_back(how);
                let again = opened_at(&home);
                assert!(again.checked.is_some(), "{case}: the sweep is owed");
                let read = Blobs::get(&again.store, &owed);
                let read = read.unwrap_or_else(|why| panic!("{case}: the body is lost: {why:?}"));
                assert_eq!(read, b"a body whose sync was owed", "{case}");
            }
        }
    }

    /// D14, the reviewer's case: a job puts a body and then fails. Its group keeps nothing, so no
    /// file of the body is left, its reference is unknown, and the clean opening after the close
    /// finds nothing to sweep.
    #[test]
    fn a_put_of_a_job_that_fails_leaves_no_file() {
        use core::num::NonZeroUsize;
        use std::sync::mpsc::channel;

        use crate::contract::StoreError;
        use crate::log::writer::Log;
        use crate::sqlite::points::{Point, visits};

        let home = Home::new("body-job-fails").expect("a home of the kit");
        let store = opened(&home).store;
        let (log, running) =
            Log::start(store, NonZeroUsize::new(4).expect("four")).expect("the writer starts");
        let (sender, answers) = channel();
        log.run(
            move |store: &mut SqliteStore| {
                Blobs::put(store, clean::passed(b"a body of a job that fails"))
                    .map_err(|error| StoreError::new(error.to_string()))?;
                Err::<(), _>(StoreError::new("the job fails after its put"))
            },
            move |answer| {
                let _ = sender.send(answer.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        let answer = answers
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the job is answered within the wait");
        assert!(answer.is_err(), "the job is answered with its error");
        let store = running.stop().expect("the writer stops");
        let body = reference_of(b"a body of a job that fails");
        assert!(
            !file_of(&home, &body).exists(),
            "the put of a job that failed left its file"
        );
        assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Unknown)));
        store.close_read().expect("the store closes");
        let sweeps = visits(Point::Swept);
        let again = opened(&home);
        assert!(again.checked.is_none(), "the close was clean");
        assert_eq!(
            visits(Point::Swept),
            sweeps,
            "a clean opening sweeps nothing"
        );
        assert!(!file_of(&home, &body).exists());
    }

    /// The second review's finding 1, which is the first's finding 3: a job's append ends in
    /// `SQLITE_FULL`, SQLite rolls the group back, and the job goes on to remove one body and put
    /// another. Both are refused, the removed body and its file stay, and the other is unknown.
    #[test]
    fn a_job_after_an_append_that_filled_the_file_neither_removes_nor_puts() {
        use core::num::NonZeroUsize;
        use std::sync::mpsc::channel;

        use crate::contract::Writer;
        use crate::log::writer::Log;

        let home = Home::new("body-full-append").expect("a home of the kit");
        let mut store = opened(&home).store;
        let target = store
            .put(clean::passed(b"a body that the job removes"))
            .expect("a body is put");
        let pages: i64 = store
            .connection
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .expect("the pages are counted");
        let _: i64 = store
            .connection
            .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |row| {
                row.get(0)
            })
            .expect("the file grows by no page");
        let (log, running) =
            Log::start(store, NonZeroUsize::new(4).expect("four")).expect("the writer starts");
        let (sender, answers) = channel();
        let removed = target.clone();
        log.run(
            move |store: &mut SqliteStore| {
                let pad = "a".repeat(64 * 1024);
                let text = format!(
                    r#"{{"id":"019af81b-6c00-7707-8707-070707070701","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"hook","run":"019af81b-6c00-7707-8707-070707070701","kind":"run.ended","version":1,"data":{{"outcome":"closed","pad":"{pad}"}}}}"#
                );
                let appended = Writer::append(store, vec![text]);
                let rolled_back = store.connection.is_autocommit();
                let removal = store.remove_body(&removed).map(drop);
                let put =
                    Blobs::put(store, clean::passed(b"a body put after the rollback")).map(drop);
                Ok((appended.is_err(), rolled_back, removal, put))
            },
            move |answer| {
                let _ = sender.send(answer.map_err(|error| error.to_string()));
            },
        )
        .expect("the job is queued");
        let answer = answers
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the job is answered within the wait");
        let store = running.stop().expect("the writer stops");
        assert!(
            answer.is_err(),
            "the job of a group that is gone is answered with an error"
        );
        assert!(
            file_of(&home, &target).exists(),
            "the removal removed the file"
        );
        assert_eq!(
            Blobs::get(&store, &target).expect("the body is still there"),
            b"a body that the job removes"
        );
        let later = reference_of(b"a body put after the rollback");
        assert!(!file_of(&home, &later).exists(), "the put wrote its file");
        assert!(matches!(
            Blobs::get(&store, &later),
            Err(BlobError::Unknown)
        ));
    }

    /// A file held open by this process as another program holds it: on Windows it shares reading
    /// alone, so that the system refuses to remove the file.
    #[cfg(windows)]
    fn held(file: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// `FILE_SHARE_READ`: others may read the file, and neither write, move nor remove it.
        const SHARE_READ: u32 = 1;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ)
            .open(file)
            .unwrap_or_else(|error| panic!("{} is held: {error}", file.display()))
    }

    /// D15 on Windows, the reviewer's first case: outside a group, a removal of a body whose file
    /// another program holds is done, and its body reads as removed. The file waits, through the
    /// close, which leaves the store marked as not stopped cleanly, and the opening after the
    /// holder let go removes it.
    #[cfg(windows)]
    #[test]
    fn a_removal_outside_a_group_of_a_held_file_is_done_and_the_file_goes_later() {
        let home = Home::new("body-held-alone").expect("a home of the kit");
        let mut store = opened(&home).store;
        let body = store
            .put(clean::passed(b"a body that another program holds"))
            .expect("a body is put");
        let file = file_of(&home, &body);
        let holder = held(&file);
        assert!(
            store.remove_body(&body).expect("the removal is done"),
            "the removal finds the body"
        );
        assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Removed)));
        assert!(file.exists(), "the system keeps the file while it is held");
        store.close_read().expect("the store closes");
        drop(holder);
        let again = opened(&home);
        assert!(
            again.checked.is_some(),
            "a close with a file that waits leaves the store to be swept"
        );
        assert!(
            !file.exists(),
            "the opening after the holder let go left the file"
        );
        assert!(matches!(
            Blobs::get(&again.store, &body),
            Err(BlobError::Removed)
        ));
    }

    /// D15 on Windows, the reviewer's second case: inside a group, the file of a removal is held
    /// through the commit and the close. The removal is done, and the opening after the holder let
    /// go removes the file.
    #[cfg(windows)]
    #[test]
    fn a_removal_in_a_group_of_a_file_held_through_the_close_goes_later() {
        let home = Home::new("body-held-group").expect("a home of the kit");
        let mut store = opened(&home).store;
        let body = store
            .put(clean::passed(b"a body held at the commit"))
            .expect("a body is put");
        let file = file_of(&home, &body);
        store
            .begin_group(crate::sqlite::Durability::Synced)
            .expect("a group begins");
        store.mark_job().expect("a job begins");
        assert!(store.remove_body(&body).expect("the removal is done"));
        store.keep_job().expect("the job is kept");
        let holder = held(&file);
        store.commit_group().expect("the group commits");
        assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Removed)));
        store.close_read().expect("the store closes");
        drop(holder);
        let again = opened(&home);
        assert!(again.checked.is_some(), "the next opening sweeps");
        assert!(
            !file.exists(),
            "the opening after the holder let go left the file"
        );
    }

    /// D15 on every system: a removal whose file cannot be removed for another cause than a held
    /// file, here a folder that stands under the name of the body, is done all the same, and its
    /// file waits as a held one does. Each close then leaves the store marked as not stopped
    /// cleanly, and each opening sweeps and tries again, until the cause is gone: the store never
    /// forgets the file, and it does not stop for it. Once it is gone, a close with nothing waiting
    /// is clean, and the next opening does not sweep.
    #[test]
    fn a_removal_that_fails_for_another_cause_is_tried_at_every_opening_until_it_goes() {
        use crate::sqlite::points::{Point, visits};

        let home = Home::new("body-folder").expect("a home of the kit");
        let mut store = opened(&home).store;
        let body = store
            .put(clean::passed(b"a body whose name a folder takes"))
            .expect("a body is put");
        let file = file_of(&home, &body);
        std::fs::remove_file(&file).expect("the file is removed by hand");
        std::fs::create_dir_all(file.join("inside")).expect("a folder takes the name");
        assert!(
            store.remove_body(&body).expect("the removal is done"),
            "the removal finds the body"
        );
        assert!(matches!(Blobs::get(&store, &body), Err(BlobError::Removed)));
        store.close_read().expect("the store closes");

        for round in 0..2 {
            let sweeps = visits(Point::Swept);
            let again = opened(&home);
            assert!(
                again.checked.is_some() && visits(Point::Swept) == sweeps + 1,
                "the opening {round} after a close with a file that waits does not sweep"
            );
            assert!(file.exists(), "the folder under the name of the body stays");
            again.store.close_read().expect("the store closes");
        }

        std::fs::remove_dir_all(&file).expect("the person removes the folder");
        let sweeps = visits(Point::Swept);
        let swept = opened(&home);
        assert_eq!(visits(Point::Swept), sweeps + 1);
        swept.store.close_read().expect("the store closes");
        let sweeps = visits(Point::Swept);
        let clean = opened(&home);
        assert!(
            clean.checked.is_none() && visits(Point::Swept) == sweeps,
            "a close with nothing waiting is clean, and the opening after it sweeps nothing"
        );
        assert!(matches!(
            Blobs::get(&clean.store, &body),
            Err(BlobError::Removed)
        ));
    }
}
