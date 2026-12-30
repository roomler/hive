//! What a loss of power, a sync that fails and an unclean stop leave of a body whose sync was owed.
//!
//! The steps of a put, of its commit and of the syncs after it are taken one by one, with what the
//! disk holds at each: the database file and its journal at their last sync, and as they stand, since
//! the system may write either without a sync; and the files of the bodies, each with whether it was
//! synced ([`Bodies`]). Each is opened as the daemon opens a store, with a file that was not synced
//! gone, cut or empty.

use core::time::Duration;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_core::body::BodyRef;
use hive_testkit::runner::home::Home;

use super::{Body, MOST, MOST_BYTES, MOST_OPEN, Owed};
use crate::blobs::clean;
use crate::contract::{BlobError, Blobs, Reader as _, Store as _, Writer as _};
use crate::sqlite::moving::{MOVE_TRIES, Pause};
use crate::sqlite::unsynced::{
    Bodies, Disk, Loss, OfABody, bodies_left, ended, file_of, journal_of, layer, on_the_bodies,
    one_at_a_time, open, opened, reference_of, stopped,
};
use crate::sqlite::{Durability, FILE, Level, SqliteStore, Syncs};

/// A body that the store holds with its sync before the test puts another.
const BEFORE: &[u8] = b"a body whose sync came before the loss";

/// Far past what a pass of the syncer takes.
const WAIT: Duration = Duration::from_secs(30);

/// The body of the tests, longer than a sector of a disk.
fn words() -> Vec<u8> {
    b"What the command does, and what it touches. ".repeat(40)
}

/// Runs a group of one job, which puts the bodies and appends the end of the run `n`, and commits it.
fn put(store: &mut SqliteStore, durability: Durability, n: u32, bodies: &[&[u8]]) -> Vec<BodyRef> {
    store.begin_group(durability).expect("a group begins");
    store.mark_job().expect("a job begins");
    let put = bodies.iter().map(|body| store.put(clean::passed(body)));
    let put = put.collect::<Result<_, _>>().expect("the bodies are put");
    store
        .append(vec![ended(n).1])
        .expect("the event is appended");
    store.keep_job().expect("the job is kept");
    store.commit_group().expect("the group commits");
    put
}

/// Has the syncer run a pass, as the writer does once its queue is empty, and waits for it.
fn pass(store: &mut SqliteStore) {
    let syncs = store.syncer.syncs();
    let passes = syncs.passes();
    store.syncer.behind(true);
    syncs.passed(passes + 1, WAIT);
}

/// The references of the marks of a store.
fn marks(store: &SqliteStore) -> Vec<String> {
    let mut marks = store
        .connection
        .prepare("SELECT reference FROM bodies_owed ORDER BY reference")
        .expect("the marks are asked for");
    let marks = marks.query_map([], |row| row.get(0));
    let marks = marks.expect("the marks are read").collect::<Result<_, _>>();
    marks.expect("each mark reads")
}

/// What the disk and the system hold of a store at a step.
struct Step {
    name: String,
    /// The database file and its journal, at their last sync and as they stand.
    files: [[Vec<u8>; 2]; 2],
    bodies: Vec<(PathBuf, Vec<u8>, bool)>,
    /// Whether the store says that it is synced through the commit of the body.
    through: bool,
}

/// Takes the steps of a store.
struct Steps {
    disk: Arc<Disk>,
    bodies: Arc<Bodies>,
    syncs: Syncs,
    /// The commit of the body.
    commit: u64,
    taken: Mutex<Vec<Step>>,
}

impl Steps {
    fn take(&self, name: &str) {
        let step = Step {
            name: name.to_owned(),
            files: [self.disk.left(None), self.disk.now()],
            bodies: self.bodies.files(),
            through: self.syncs.synced_through() >= self.commit,
        };
        let mut taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        taken.push(step);
    }
}

/// The steps of the put of [`words`] in a job of `durability`, of its commit and of the syncs after it.
fn steps(durability: Durability) -> Vec<Step> {
    let home = Home::new("owed-steps").expect("a home of the kit");
    let mut store = opened(&home);
    let bodies = Bodies::of(&home);
    let model = Arc::clone(&bodies);
    let before = on_the_bodies(&home, move |step, path| {
        model.told(step, path);
        Ok(())
    });
    store.put(clean::passed(BEFORE)).expect("a body is put");
    drop(before);
    let disk = Disk::of(&home);
    let _kept = layer::keep(Arc::clone(&disk));
    let syncs = store.syncer.syncs();
    let steps = Arc::new(Steps {
        disk: Arc::clone(&disk),
        bodies: Arc::clone(&bodies),
        commit: syncs.committed() + 1,
        syncs,
        taken: Mutex::default(),
    });
    let at = Arc::clone(&steps);
    let _told = on_the_bodies(&home, move |step, path| {
        at.take(&format!("{step:?}"));
        bodies.told(step, path);
        Ok(())
    });
    let (at, journal) = (Arc::clone(&steps), journal_of(&home));
    let journal = std::fs::canonicalize(journal).expect("the journal is there");
    store.syncer.seam(move || {
        at.take("the bodies are synced");
        disk.synced(&journal);
        at.take("the journal is synced");
        Ok(())
    });
    let body = put(&mut store, durability, 1, &[&words()]);
    assert_eq!(body, [reference_of(&words())]);
    steps.take("committed");
    if durability == Durability::Written {
        pass(&mut store);
    }
    steps.take("the store says that it is synced");
    store.close().expect("the store closes");
    let mut taken = steps.taken.lock().unwrap_or_else(PoisonError::into_inner);
    core::mem::take(&mut *taken)
}

/// Opens what a loss of power left at a step, and holds it: the body before is whole, and the one of the
/// test is whole or unknown, whole where the store said that it was synced through its commit; a body
/// that reads has its record, and one that is unknown has no file and is put again. It gives whether
/// the record stands, and whether the body does.
fn holds(after: &Home, step: &Step, why: &str) -> (bool, bool) {
    let mut store = open(after).store;
    assert_eq!(marks(&store), [""; 0], "{why}: the opening leaves no mark");
    let before = Blobs::get(&store, &reference_of(BEFORE));
    assert_eq!(before.expect("the body before"), BEFORE, "{why}");
    let recorded = store.reader().get(ended(1).0).expect("a read").is_some();
    let words = words();
    let body = reference_of(&words);
    let read = match Blobs::get(&store, &body) {
        Ok(read) => read == words,
        Err(BlobError::Unknown) => false,
        other => panic!("{why}: the body reads as {other:?}"),
    };
    assert!(
        (read && recorded) || !step.through,
        "{why}: the store said that it was synced, and the record stands: {recorded}, and the body: {read}"
    );
    assert!(recorded || !read, "{why}: a body without its record");
    assert_eq!(file_of(after, &body).exists(), read, "{why}: its file");
    if !read {
        put(&mut store, Durability::Written, 2, &[&words]);
        assert_eq!(Blobs::get(&store, &body).expect("it is put again"), words);
    }
    store.close().expect("the store closes");
    (recorded, read)
}

/// The names of steps, each run of one name once.
fn names(steps: &[Step]) -> Vec<&str> {
    let mut names: Vec<_> = steps.iter().map(|step| step.name.as_str()).collect();
    names.dedup();
    names
}

/// Names of steps without those of the syncs of folders, which Windows does not have.
fn of_this_system(names: &[&'static str]) -> Vec<&'static str> {
    let of_this = |name: &&str| cfg!(unix) || *name != "Names";
    names.iter().copied().filter(of_this).collect()
}

/// A loss of power at each step of a put, before the move of its file and after it, between the sync of
/// the body and that of the journal, and after both: a record that it leaves has its body, or the body
/// is unknown, whatever is left of the file and whatever the system wrote of the journal. In a job that
/// asks only that what it wrote be written, the body is synced after the commit and before the journal,
/// and in one that asks for a sync before the commit.
#[test]
fn a_loss_of_power_at_each_step_of_a_put_leaves_the_body_whole_or_unknown() {
    let _one = one_at_a_time();
    let written = steps(Durability::Written);
    let expected = [
        "Written",
        "Moved { synced: false }",
        "committed",
        "Syncs",
        "Names",
        "the bodies are synced",
        "the journal is synced",
        "the store says that it is synced",
    ];
    assert_eq!(names(&written), of_this_system(&expected));
    let synced = steps(Durability::Synced);
    let expected = [
        "Written",
        "Moved { synced: true }",
        "Names",
        "committed",
        "the store says that it is synced",
    ];
    assert_eq!(names(&synced), of_this_system(&expected));
    // The losses that leave the record alone: of what the system wrote of the journal before the body
    // was synced, with every file but a whole one.
    let mut alone = 0;
    for (asks, steps) in [("written", &written), ("synced", &synced)] {
        for step in steps {
            let lasts = step.bodies.iter().all(|(_, _, lasts)| *lasts);
            let losses = if lasts { &Loss::ALL[..1] } else { &Loss::ALL };
            for (files, journal) in step.files.iter().zip(["as synced", "as it stands"]) {
                for loss in losses {
                    let after = Home::new("owed-lost").expect("a home of the kit");
                    let names = [FILE.to_owned(), format!("{FILE}-wal")];
                    for (name, bytes) in names.iter().zip(files) {
                        std::fs::write(after.folder().join(name), bytes).expect("it is written");
                    }
                    bodies_left(&step.bodies, &after, || *loss);
                    let why = format!("a job {asks}, {}, {journal}, {loss:?}", step.name);
                    if holds(&after, step, &why) == (true, false) {
                        assert_eq!((asks, journal), ("written", "as it stands"), "{why}");
                        alone += 1;
                    }
                }
            }
        }
    }
    let between = ["committed", "Syncs", "Names"];
    let between = written
        .iter()
        .filter(|step| between.contains(&step.name.as_str()));
    assert_eq!(alone, between.count() * (Loss::ALL.len() - 1));
}

/// A sync of a body that fails is a sync of the store that failed, by the syncer or by the writer
/// before a commit that syncs: the store says why, is synced through nothing more, and syncs each
/// later body as it puts it. The body waits for the next opening, which holds it to its hash.
#[test]
fn a_sync_of_a_body_that_fails_is_a_sync_of_the_store_that_failed() {
    for by_the_syncer in [true, false] {
        let home = Home::new("owed-fails").expect("a home of the kit");
        let mut store = open(&home).store;
        let told = on_the_bodies(&home, |step, _| match step {
            OfABody::Syncs => Err(std::io::Error::other("the test fails it")),
            _ => Ok(()),
        });
        let words = words();
        let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
        let syncs = store.syncer.syncs();
        assert_eq!(syncs.failure(), None, "the job waited for no sync");
        if by_the_syncer {
            pass(&mut store);
        } else {
            put(&mut store, Durability::Synced, 2, &[]);
        }
        let failure = syncs.failure().expect("a sync failed");
        let file = file_of(&home, &body).display().to_string();
        assert!(
            failure.contains("the test fails it") && failure.contains(&file),
            "{failure}"
        );
        assert_eq!(syncs.synced_through(), 0);
        let later = put(&mut store, Durability::Written, 3, &[b"a later body"]);
        assert_eq!((store.level, store.blobs.bodies_synced()), (Level::Full, 1));
        assert_eq!(syncs.synced_through(), 0);
        // The system may hold the bytes of the first one and write them no more, so a put writes them.
        put(&mut store, Durability::Synced, 4, &[&words]);
        assert_eq!(store.blobs.bodies_synced(), 2);
        assert_eq!(marks(&store), [body.as_str()]);
        store.close_read().expect("the store closes");
        drop(told);
        let again = open(&home);
        assert!(again.checked.is_some(), "the close left the store marked");
        assert_eq!(marks(&again.store), [""; 0]);
        assert_eq!(Blobs::get(&again.store, &body).expect("it held"), words);
        let later = Blobs::get(&again.store, &later[0]).expect("the later one");
        assert_eq!(later, b"a later body");
        again.store.close().expect("the store closes");
    }
}

/// Runs a group of a job that asks for a sync and puts `body`, whose put fails, and of another job, and
/// commits it.
fn put_that_fails(store: &mut SqliteStore, n: u32, body: &[u8]) {
    store.begin_group(Durability::Synced).expect("a group");
    store.mark_job().expect("a job begins");
    let put = store.put(clean::passed(body));
    assert!(put.is_err(), "the job has the error: {put:?}");
    store.drop_job().expect("the job is dropped");
    store.mark_job().expect("a job begins");
    let event = ended(n).1;
    store.append(vec![event]).expect("the event is appended");
    store.keep_job().expect("the job is kept");
    store.commit_group().expect("the group commits");
}

/// Holds that a store whose sync of a body failed says so, is synced through no more, and leaves the mark
/// of `body` for the next opening, also at the close.
fn has_failed(home: &Home, store: SqliteStore, body: &BodyRef) {
    let syncs = store.syncer.syncs();
    let failure = syncs.failure().expect("the store says the failure");
    assert!(failure.contains("said once"), "{failure}");
    assert_eq!(syncs.synced_through(), 0);
    assert_eq!(marks(&store), [body.as_str()]);
    store.close_read().expect("the store closes");
    let again = open(home);
    assert!(again.checked.is_some(), "the close left the store marked");
    again.store.close().expect("the store closes");
}

/// A sync that the system fails says so once, as Linux does with a write that is lost: the next one of the
/// same file passes and the bytes are not on the disk. So a body that is owed stays owed where a put of a
/// job that asks for a sync met the failure, and after a loss of power the opening finds that it does not
/// hold.
#[test]
fn a_sync_that_failed_in_a_put_is_not_made_good_by_one_that_passes() {
    let _one = one_at_a_time();
    let home = Home::new("owed-once").expect("a home of the kit");
    let mut store = open(&home).store;
    let words = words();
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    let said = AtomicBool::new(false);
    let _told = on_the_bodies(&home, move |step, _| match step {
        OfABody::Syncs if !said.swap(true, Ordering::SeqCst) => {
            Err(std::io::Error::other("said once"))
        }
        _ => Ok(()),
    });
    put_that_fails(&mut store, 2, &words);
    let after = Home::new("owed-once-lost").expect("a home of the kit");
    stopped(&home, &after);
    has_failed(&home, store, &body);
    std::fs::write(file_of(&after, &body), vec![0; words.len()]).expect("the lost write");
    let mut left = open(&after).store;
    let read = Blobs::get(&left, &body);
    assert!(matches!(read, Err(BlobError::Unknown)), "{read:?}");
    put(&mut left, Durability::Synced, 3, &[&words]);
    assert_eq!(Blobs::get(&left, &body).expect("it is put again"), words);
    left.close().expect("the store closes");
}

/// So it is with a folder that the put of another body failed to sync and that an owed body needs too.
#[cfg(unix)]
#[test]
fn a_folder_whose_sync_failed_in_a_put_is_not_made_good_by_one_that_passes() {
    let _one = one_at_a_time();
    let home = Home::new("owed-once-folder").expect("a home of the kit");
    let mut store = open(&home).store;
    let body = put(&mut store, Durability::Written, 1, &[b"it is owed"]).remove(0);
    let above = file_of(&home, &body);
    let above = above.ancestors().nth(2).expect("a folder").to_owned();
    let folder = above.display().to_string();
    let said = AtomicBool::new(false);
    let _told = on_the_bodies(&home, move |step, path| {
        if step == OfABody::Names && path == above && !said.swap(true, Ordering::SeqCst) {
            return Err(std::io::Error::other("said once"));
        }
        Ok(())
    });
    put_that_fails(&mut store, 2, b"another body");
    let failure = store.syncer.syncs().failure().expect("it is said");
    assert!(failure.contains(&folder), "{failure}");
    has_failed(&home, store, &body);
}

/// Waits, on the thread of a step, until another thread did something.
fn until(what: impl Fn() -> bool) {
    while !what() {
        std::thread::yield_now();
    }
}

/// Whether this is the thread of the syncer.
fn of_the_syncer() -> bool {
    std::thread::current().name() == Some("hive-store-syncer")
}

/// The system says the loss of a write to one sync alone. Where that is a sync of the syncer beside a put of
/// the same body, the sync of the put passes, and its job has the error all the same.
#[test]
fn a_put_whose_sync_passes_beside_one_that_fails_has_the_error() {
    let _one = one_at_a_time();
    let home = Home::new("owed-beside").expect("a home of the kit");
    let mut store = open(&home).store;
    let words = words();
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    let syncs = store.syncer.syncs();
    let put_is_in = AtomicBool::new(false);
    let _told = on_the_bodies(&home, move |step, _| match (step, of_the_syncer()) {
        (OfABody::Held, false) => {
            put_is_in.store(true, Ordering::SeqCst);
            until(|| syncs.failure().is_some());
            Ok(())
        }
        (OfABody::Syncs, true) => {
            until(|| put_is_in.load(Ordering::SeqCst));
            Err(std::io::Error::other("said once"))
        }
        _ => Ok(()),
    });
    store.syncer.behind(true);
    put_that_fails(&mut store, 2, &words);
    has_failed(&home, store, &body);
}

/// A sync that failed is noted before another sync of a body begins. So one that asks the system right after
/// it, and is told nothing, takes no body off the list.
#[test]
fn a_sync_that_fails_is_noted_before_another_begins() {
    let home = Home::new("owed-noted").expect("a home of the kit");
    let file = home.folder().join("a body");
    std::fs::write(&file, b"a body").expect("a file");
    let owed = Arc::new(Owed::new(Pause::none()));
    owed.owes(Body { file, ..body(1, 1) });
    let steps: Arc<[AtomicBool; 3]> = Arc::default();
    let (at, of) = (Arc::clone(&steps), Arc::clone(&owed));
    let _told = on_the_bodies(&home, move |step, _| {
        let [failed, came, passed] = &*at;
        let first = std::thread::current().name() == Some("first");
        match step {
            OfABody::Syncs if first => return Err(std::io::Error::other("said once")),
            OfABody::Failed => {
                failed.store(true, Ordering::SeqCst);
                until(|| came.load(Ordering::SeqCst));
                // The other sync waits, unless nothing holds it back.
                let free = of.one.try_lock().is_ok();
                until(|| !free || passed.load(Ordering::SeqCst));
            }
            _ => {}
        }
        Ok(())
    });
    let [failed, came, passed] = &*steps;
    let first = Arc::clone(&owed);
    let first = std::thread::Builder::new()
        .name("first".to_owned())
        .spawn(move || first.sync(&|sync| sync()))
        .expect("a thread starts");
    until(|| failed.load(Ordering::SeqCst));
    let second = owed.sync(&|sync| {
        came.store(true, Ordering::SeqCst);
        sync()
    });
    passed.store(true, Ordering::SeqCst);
    assert!(first.join().expect("no panic").is_err());
    let why = second.expect_err("one failed beside it").to_string();
    assert!(why.contains("said once"), "{why}");
    assert!(!owed.nothing_waits() && owed.synced().is_empty());
}

/// A folder whose sync failed in a put is the store's failure also where no body is owed: a later body in it
/// would be said to be synced, and the name of the folder may be lost.
#[cfg(unix)]
#[test]
fn a_sync_that_failed_in_a_put_is_said_where_no_body_is_owed() {
    let home = Home::new("owed-none").expect("a home of the kit");
    let mut store = open(&home).store;
    let said = AtomicBool::new(false);
    let _told = on_the_bodies(&home, move |step, _| match step {
        OfABody::Names if !said.swap(true, Ordering::SeqCst) => {
            Err(std::io::Error::other("said once"))
        }
        _ => Ok(()),
    });
    put_that_fails(&mut store, 1, b"a body");
    let syncs = store.syncer.syncs();
    let failure = syncs.failure().expect("the store says the failure");
    assert!(failure.contains("said once"), "{failure}");
    assert_eq!(syncs.synced_through(), 0);
    store.close().expect("the store closes");
}

/// A put that asks for a sync and cannot open the file of a body that is there asked the system for no sync:
/// its job has the error, and the store has no sync that failed.
#[test]
fn a_put_that_cannot_open_a_file_for_its_sync_is_no_failure_of_the_store() {
    let _one = one_at_a_time();
    let home = Home::new("owed-refused-put").expect("a home of the kit");
    let mut store = open(&home).store;
    store.blobs.unsynced().closes();
    let words = words();
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    let refused = AtomicBool::new(false);
    let _told = on_the_bodies(&home, move |step, _| match step {
        OfABody::Opens if !refused.swap(true, Ordering::SeqCst) => {
            Err(std::io::Error::other("another program holds it"))
        }
        _ => Ok(()),
    });
    put_that_fails(&mut store, 2, &words);
    let syncs = store.syncer.syncs();
    assert_eq!((syncs.failure(), syncs.synced_through()), (None, 2));
    assert_eq!(marks(&store), [""; 0], "the commit synced it");
    assert_eq!(Blobs::get(&store, &body).expect("the body"), words);
    store.close().expect("the store closes");
}

/// Lets a step that waits go on, also where the test fails, whose store waits for the syncer at its drop.
struct GoesOn(Arc<AtomicBool>);

impl Drop for GoesOn {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// What a kill leaves of a store whose last job owes the sync of its bodies.
fn left_by_a_kill(bodies: &[&[u8]]) -> (Home, Vec<BodyRef>) {
    let home = Home::new("owed-killed").expect("a home of the kit");
    let mut store = open(&home).store;
    let bodies = put(&mut store, Durability::Written, 1, bodies);
    let after = Home::new("owed-killed-after").expect("a home of the kit");
    stopped(&home, &after);
    store.close().expect("the store closes");
    (after, bodies)
}

/// References as [`marks`] gives them.
fn in_order(bodies: &[BodyRef]) -> Vec<&str> {
    let mut texts: Vec<_> = bodies.iter().map(BodyRef::as_str).collect();
    texts.sort_unstable();
    texts
}

/// A sync that fails at the opening, of the file of a body or of a folder, is a sync of the store that
/// failed: the store says it from the start, no further body is synced and none loses its mark. A put in the
/// life after it writes its body again and does not take it for synced, so a loss of power leaves that body
/// whole and the other one unknown.
#[test]
fn a_sync_that_fails_at_the_opening_is_a_sync_of_the_store_that_failed() {
    let _one = one_at_a_time();
    let steps = [OfABody::Syncs, OfABody::Names];
    for fails in steps.into_iter().take(if cfg!(unix) { 2 } else { 1 }) {
        for durability in [Durability::Written, Durability::Synced] {
            let why = format!("{fails:?}, {durability:?}");
            let (words, other) = (words(), b"another body");
            let (home, bodies) = left_by_a_kill(&[&words, other]);
            let model = Bodies::of(&home);
            let asked = Arc::new(Mutex::new(Vec::new()));
            let (told, at) = (Arc::clone(&asked), Arc::clone(&model));
            let on = on_the_bodies(&home, move |step, path| {
                if step == fails {
                    let mut asked = told.lock().expect("no panic");
                    asked.push(path.to_owned());
                    if asked.len() == 1 {
                        return Err(std::io::Error::other("said once"));
                    }
                }
                at.told(step, path);
                Ok(())
            });
            let mut store = open(&home).store;
            let syncs = store.syncer.syncs();
            let failure = syncs.failure().expect("the store says the failure");
            let asked = asked.lock().expect("no panic").clone();
            assert_eq!(asked.len(), 1, "{why}: no further one is asked");
            let path = asked[0].display().to_string();
            assert!(
                failure.contains("said once") && failure.contains(&path),
                "{why}: {failure}"
            );
            assert_eq!(marks(&store), in_order(&bodies), "{why}");

            put(&mut store, durability, 2, &[&words]);
            assert_eq!(store.blobs.bodies_synced(), 1, "{why}: written again");
            assert_eq!((store.level, syncs.synced_through()), (Level::Full, 0));
            assert_eq!(marks(&store), in_order(&bodies), "{why}");
            let after = Home::new("owed-opening-lost").expect("a home of the kit");
            stopped(&home, &after);
            bodies_left(&model.files(), &after, || Loss::Zeros);
            store.close_read().expect("the store closes");
            drop(on);
            let again = open(&home);
            assert!(again.checked.is_some(), "{why}: the store was marked");
            again.store.close().expect("the store closes");

            let mut left = open(&after).store;
            assert_eq!(Blobs::get(&left, &bodies[0]).expect("the body"), words);
            let read = Blobs::get(&left, &bodies[1]);
            assert!(matches!(read, Err(BlobError::Unknown)), "{why}: {read:?}");
            put(&mut left, Durability::Synced, 3, &[other]);
            assert_eq!(Blobs::get(&left, &bodies[1]).expect("again"), other);
            left.close().expect("the store closes");
        }
    }
}

/// A body whose file the opening cannot open, to read it or for its sync, is owed from the opening on. The
/// opening says no failure, and the store is synced through nothing before the pass that synced the body: the
/// file of a hook in the spool, which the daemon removes once the store is synced, stays until then, and a
/// job that asks for a sync and wrote nothing waits. A pass that is refused as well is a sync that failed, and
/// the file of the hook stays.
#[test]
fn a_body_that_the_opening_cannot_open_is_owed_and_nothing_is_synced_before_it() {
    let _one = one_at_a_time();
    for refused in [OfABody::Held, OfABody::Opens] {
        for lets_go in [true, false] {
            let why = format!("{refused:?}, lets go: {lets_go}");
            let (home, bodies) = left_by_a_kill(&[b"it is held", b"another body"]);
            let file = file_of(&home, &bodies[0]);
            let path = file.display().to_string();
            let goes_on = Arc::new(AtomicBool::new(false));
            let gate = Arc::clone(&goes_on);
            let on = on_the_bodies(&home, move |step, path| {
                if step != refused || path != file {
                    return Ok(());
                }
                if of_the_syncer() {
                    until(|| gate.load(Ordering::SeqCst));
                    if lets_go {
                        return Ok(());
                    }
                }
                Err(std::io::Error::other("another program holds it"))
            });
            let mut store = open(&home).store;
            let goes_on = GoesOn(goes_on);
            let syncs = store.syncer.syncs();
            assert_eq!(syncs.failure(), None, "{why}: the opening says none");
            assert_eq!(marks(&store), [bodies[0].as_str()], "{why}");

            let hook = home.folder().join("the file of a hook in the spool");
            std::fs::write(&hook, b"a hook").expect("a file");
            let (removed, goes) = std::sync::mpsc::channel();
            let of = hook.clone();
            syncs.once_synced(move || {
                std::fs::remove_file(of).expect("it is there");
                let _ = removed.send(());
            });
            store.begin_group(Durability::Synced).expect("a group");
            store.commit_group().expect("the group commits");
            let (answer, answered) = std::sync::mpsc::channel();
            let waits = syncs.once_covered(syncs.committed(), move || {
                let _ = answer.send(());
            });
            assert!(waits, "{why}: a job that wrote nothing waits");
            put(&mut store, Durability::Written, 2, &[]);
            assert!(hook.exists() && syncs.synced_through() == 0, "{why}");

            drop(goes_on);
            assert_eq!(goes.recv_timeout(WAIT).is_ok(), lets_go, "{why}");
            assert_eq!(hook.exists(), !lets_go, "{why}");
            if lets_go {
                store.syncer.behind(true);
                answered.recv_timeout(WAIT).expect("the job is answered");
                assert_eq!(syncs.failure(), None, "{why}");
                put(&mut store, Durability::Written, 3, &[]);
                assert_eq!((store.level, marks(&store).len()), (Level::Normal, 0));
            } else {
                assert!(answered.recv_timeout(WAIT).is_err(), "{why}");
                let failure = syncs.failure().expect("the pass failed");
                assert!(failure.contains(&path), "{why}: {failure}");
                assert_eq!(syncs.synced_through(), 0, "{why}");
                assert_eq!(marks(&store), [bodies[0].as_str()], "{why}");
            }
            store.close_read().expect("the store closes");
            drop(on);
            let again = open(&home);
            assert_eq!(again.checked.is_none(), lets_go, "{why}");
            assert_eq!(marks(&again.store), [""; 0], "{why}");
            let read = Blobs::get(&again.store, &bodies[0]);
            assert_eq!(read.expect("the body"), b"it is held", "{why}");
            again.store.close().expect("the store closes");
        }
    }
}

/// A body that the opening could not read is held to its hash before its sync. Where the loss of power took it,
/// the pass says so, and the next opening finds it unknown.
#[test]
fn a_body_that_the_opening_could_not_read_is_held_to_its_hash_by_the_pass() {
    let _one = one_at_a_time();
    let (home, bodies) = left_by_a_kill(&[b"it is lost"]);
    std::fs::write(file_of(&home, &bodies[0]), [0; 10]).expect("the lost write");
    let on = on_the_bodies(&home, move |step, _| match step {
        OfABody::Held if !of_the_syncer() => Err(std::io::Error::other("another program holds it")),
        _ => Ok(()),
    });
    let store = open(&home).store;
    let syncs = store.syncer.syncs();
    syncs.passed(1, WAIT);
    let failure = syncs.failure().expect("the pass failed");
    assert!(failure.contains("another body"), "{failure}");
    assert_eq!(marks(&store), [bodies[0].as_str()]);
    store.close().expect("the store closes");
    drop(on);
    let again = open(&home).store;
    let read = Blobs::get(&again, &bodies[0]);
    assert!(matches!(read, Err(BlobError::Unknown)), "{read:?}");
    again.close().expect("the store closes");
}

/// The opening takes the mark of a body that holds only once the body is synced: a loss of power right after
/// the opening finds it whole.
#[test]
fn a_body_that_holds_at_the_opening_is_synced_before_its_mark_goes() {
    let _one = one_at_a_time();
    let home = Home::new("owed-again-lost").expect("a home of the kit");
    let mut store = open(&home).store;
    let body = put(&mut store, Durability::Written, 1, &[&words()]).remove(0);
    let after = Home::new("owed-again-lost-after").expect("a home of the kit");
    stopped(&home, &after);
    store.close().expect("the store closes");
    let bodies = Bodies::of(&after);
    let model = Arc::clone(&bodies);
    let told = on_the_bodies(&after, move |step, path| {
        model.told(step, path);
        Ok(())
    });
    let opened = open(&after).store;
    assert_eq!(marks(&opened), [""; 0]);
    assert!(bodies.lasts(&file_of(&after, &body)));
    opened.close().expect("the store closes");
    drop(told);
}

/// The opening keeps the row of a body that was removed while its sync was owed, so its reference says that
/// it was removed. A put of it takes no file for the body by its name alone.
#[test]
fn a_removed_body_stays_removed_and_its_file_is_taken_for_none() {
    let _one = one_at_a_time();
    let home = Home::new("owed-removed").expect("a home of the kit");
    let mut store = open(&home).store;
    let words = words();
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    // The mark stands beside the removal, since no body is synced any more.
    store.syncer.fail("the test fails it".to_owned());
    store.begin_group(Durability::Synced).expect("a group");
    store.mark_job().expect("a job begins");
    store.remove_body(&body).expect("it is removed");
    store.keep_job().expect("the job is kept");
    store.commit_group().expect("the group commits");
    assert_eq!(marks(&store), [body.as_str()]);
    assert!(!file_of(&home, &body).exists());
    let after = Home::new("owed-removed-after").expect("a home of the kit");
    stopped(&home, &after);
    let mut opened = open(&after).store;
    let read = Blobs::get(&opened, &body);
    assert!(matches!(read, Err(BlobError::Removed)), "{read:?}");
    assert_eq!(marks(&opened), [""; 0]);
    // A file that the system did not let go, of which the disk lost a part.
    let file = file_of(&after, &body);
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder");
    std::fs::write(&file, &words[..600]).expect("a part of the body");
    put(&mut opened, Durability::Written, 2, &[&words]);
    assert_eq!(Blobs::get(&opened, &body).expect("it is put again"), words);
    opened.close().expect("the store closes");
    store.close().expect("the store closes");
}

/// The opening after an unclean stop reads the bodies whose sync was owed and no other, and a clean stop
/// leaves none.
#[test]
fn an_opening_after_an_unclean_stop_reads_only_the_bodies_whose_sync_was_owed() {
    let home = Home::new("owed-opening").expect("a home of the kit");
    let mut store = open(&home).store;
    put(
        &mut store,
        Durability::Synced,
        1,
        &[b"synced as it was put"],
    );
    let behind = put(&mut store, Durability::Written, 2, &[b"synced behind"]);
    assert_eq!(marks(&store), [behind[0].as_str()]);
    pass(&mut store);
    let owed = put(&mut store, Durability::Written, 3, &[b"owed", b"owed too"]);
    let mut waits = owed
        .iter()
        .map(|body| body.as_str().to_owned())
        .collect::<Vec<_>>();
    waits.sort();
    assert_eq!(
        marks(&store),
        waits,
        "the mark of a synced body goes with a later group"
    );

    let read_at = |home: &Home| {
        let read = Arc::new(Mutex::new(Vec::new()));
        let reads = Arc::clone(&read);
        let _told = on_the_bodies(home, move |step, path| {
            if step == OfABody::Held {
                reads.lock().expect("no panic").push(path.to_owned());
            }
            Ok(())
        });
        let opened = open(home);
        let mut read = read.lock().expect("no panic").clone();
        read.sort();
        (opened, read)
    };
    let after = Home::new("owed-opening-unclean").expect("a home of the kit");
    stopped(&home, &after);
    let (opened, read) = read_at(&after);
    let mut files: Vec<_> = owed.iter().map(|body| file_of(&after, body)).collect();
    files.sort();
    assert_eq!(read, files);
    assert_eq!(marks(&opened.store), [""; 0]);
    opened.store.close().expect("the store closes");

    store.close().expect("the store closes");
    let (opened, read) = read_at(&home);
    assert!(read.is_empty() && opened.checked.is_none(), "{read:?}");
    assert_eq!(marks(&opened.store), [""; 0]);
    opened.store.close().expect("the store closes");
}

/// A put of a body whose file is there takes the name for the body only where the store holds it with its
/// sync. While its sync is owed, and where the store has no row of it, the file is held to its hash, and
/// one that is not the body is written again.
#[test]
fn a_put_over_a_file_of_an_unsynced_body_holds_it_to_its_hash() {
    let home = Home::new("owed-over").expect("a home of the kit");
    let mut store = open(&home).store;
    let steps = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::clone(&steps);
    let _told = on_the_bodies(&home, move |step, _| {
        if step != OfABody::Names {
            told.lock().expect("no panic").push(step);
        }
        Ok(())
    });
    let taken = || core::mem::take(&mut *steps.lock().expect("no panic"));
    let words = words();
    let file = file_of(&home, &reference_of(&words));
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("the folder is made");
    std::fs::write(&file, &words[..600]).expect("a part of the body");
    let again = [
        OfABody::Held,
        OfABody::Written,
        OfABody::Moved { synced: false },
    ];
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    assert_eq!(taken(), again, "over a part of it");
    std::fs::write(&file, vec![0; words.len()]).expect("zeros of its length");
    put(&mut store, Durability::Written, 2, &[&words]);
    assert_eq!(taken(), again, "over zeros, while its sync is owed");
    put(&mut store, Durability::Written, 3, &[&words, &words]);
    assert_eq!(
        taken(),
        [OfABody::Held; 2],
        "over the body, while its sync is owed"
    );
    pass(&mut store);
    assert_eq!(taken(), [OfABody::Syncs], "it waited once");
    put(&mut store, Durability::Written, 4, &[]);
    put(&mut store, Durability::Written, 5, &[&words]);
    assert_eq!(taken(), [], "the store holds it with its sync");
    assert_eq!(Blobs::get(&store, &body).expect("the body"), words);
    assert_eq!(taken(), [], "a read is no step of a put");

    // A job that asks for a sync has it for a body that is there and owed.
    let other = b"a body that is owed and then asked for";
    put(&mut store, Durability::Written, 6, &[other]);
    let _ = taken();
    put(&mut store, Durability::Synced, 7, &[other]);
    assert_eq!(taken(), [OfABody::Held, OfABody::Syncs, OfABody::Syncs]);
    store.close().expect("the store closes");
}

/// Holds a file open as a scanner of endpoint protection holds a new one: on Windows it shares the reading
/// alone, so the system refuses to open the file to write, and to move another over it.
fn held(file: &Path) -> std::io::Result<File> {
    let mut open = File::options();
    open.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        /// `FILE_SHARE_READ`.
        const SHARE_READ: u32 = 1;
        open.share_mode(SHARE_READ);
    }
    open.open(file)
}

/// The file that a put wrote stays open until its sync, so no program takes it away from the sync: on Windows
/// one that shares no writing is refused. It is closed once it is synced, before a put replaces it, before it
/// is removed, and once a sync of the store failed.
#[test]
fn the_file_of_an_owed_body_stays_open_until_its_sync() {
    let _one = one_at_a_time();
    let home = Home::new("owed-open").expect("a home of the kit");
    let mut store = open(&home).store;
    let words = words();
    let open_now = |store: &SqliteStore, body: &BodyRef, open: usize| {
        assert_eq!(store.blobs.unsynced().open(), open);
        let other = held(&file_of(&home, body));
        assert_eq!(other.is_err(), cfg!(windows) && open > 0, "{other:?}");
    };
    let body = put(&mut store, Durability::Written, 1, &[&words]).remove(0);
    open_now(&store, &body, 1);
    put(&mut store, Durability::Written, 2, &[&words]);
    open_now(&store, &body, 1);
    pass(&mut store);
    open_now(&store, &body, 0);
    put(&mut store, Durability::Written, 3, &[]);

    // A put that replaces the file of one that waits owes the sync of its own.
    let other = b"a body that is replaced while it is owed";
    let body = put(&mut store, Durability::Written, 4, &[other]).remove(0);
    std::fs::write(file_of(&home, &body), b"another").expect("it is damaged");
    let before = store.blobs.unsynced().open_of(&body).expect("it is open");
    put(&mut store, Durability::Written, 5, &[other]);
    let now = store.blobs.unsynced().open_of(&body).expect("it is open");
    assert!(!Arc::ptr_eq(&before, &now));
    let length = |file: &File| file.metadata().expect("its length").len();
    assert_eq!((length(&before), length(&now)), (7, other.len() as u64));
    drop((before, now));
    open_now(&store, &body, 1);

    pass(&mut store);

    // The file of a put whose job did not last is removed at the end of its group.
    store.begin_group(Durability::Written).expect("a group");
    store.mark_job().expect("a job begins");
    let body = store.put(clean::passed(b"of a job that is dropped"));
    let file = file_of(&home, &body.expect("the body is put"));
    store.drop_job().expect("the job is dropped");
    assert_eq!((store.blobs.unsynced().open(), file.exists()), (1, true));
    store.commit_group().expect("the group commits");
    assert_eq!((store.blobs.unsynced().open(), file.exists()), (0, false));

    let body = put(&mut store, Durability::Written, 6, &[b"it waits for good"]).remove(0);
    open_now(&store, &body, 1);
    store.syncer.fail("the test fails it".to_owned());
    put(&mut store, Durability::Written, 7, &[]);
    open_now(&store, &body, 0);
    store.close().expect("the store closes");
}

/// The sync of a body whose file stayed open opens nothing, whatever is on the name. A sync that fails
/// closes the file of every body, and no later one stays open.
#[test]
fn a_body_whose_file_stayed_open_is_synced_without_an_opening() {
    let home = Home::new("owed-opens-none").expect("a home of the kit");
    let there = |n: u8| Body {
        file: home.folder().to_owned(),
        open: Some(Arc::new(
            File::create(home.folder().join(n.to_string())).expect("a file"),
        )),
        ..body(n, 1)
    };
    let owed = Owed::new(Pause::none());
    owed.owes(there(1));
    owed.sync(&|sync| sync()).expect("it is synced");
    assert!(owed.nothing_waits());
    owed.owes(there(1));
    owed.owes(there(2));
    assert_eq!(owed.open(), 2);
    let fails = owed.sync(&|_| Err(std::io::Error::other("the test fails it")));
    assert_eq!((fails.is_err(), owed.open()), (true, 0));
    owed.owes(there(3));
    assert_eq!(owed.open(), 0);
}

/// A sync finds a body only once its file is on its name: the sync of one that was owed before would find
/// no file, and the mark would go.
#[test]
fn a_body_is_owed_once_its_file_is_on_its_name() {
    let home = Home::new("owed-after-the-move").expect("a home of the kit");
    let mut store = open(&home).store;
    let owed = Arc::clone(store.blobs.unsynced());
    let waits = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::clone(&waits);
    let _told = on_the_bodies(&home, move |step, _| {
        let waits = !owed.nothing_waits();
        told.lock().expect("no panic").push((step, waits));
        Ok(())
    });
    put(&mut store, Durability::Written, 1, &[b"a body"]);
    let moved = OfABody::Moved { synced: false };
    let steps = waits.lock().expect("no panic").clone();
    assert_eq!(steps, [(OfABody::Written, false), (moved, false)]);
    assert!(!store.blobs.unsynced().nothing_waits());
    store.close().expect("the store closes");
}

/// A body that is put again while it is owed waits with every folder above it: the put before may have made
/// them, and it waits no more.
#[test]
fn a_body_that_is_put_again_lasts_once_it_is_synced() {
    let home = Home::new("owed-again-names").expect("a home of the kit");
    let mut store = open(&home).store;
    let bodies = Bodies::of(&home);
    let model = Arc::clone(&bodies);
    let _told = on_the_bodies(&home, move |step, path| {
        model.told(step, path);
        Ok(())
    });
    let body = put(&mut store, Durability::Written, 1, &[b"put twice"]).remove(0);
    put(&mut store, Durability::Written, 2, &[b"put twice"]);
    assert!(!bodies.lasts(&file_of(&home, &body)), "the premise");
    pass(&mut store);
    assert!(bodies.lasts(&file_of(&home, &body)));
    store.close().expect("the store closes");
}

/// The sync of a body whose file is closed opens it again, and waits for a program that holds it as a move
/// does. Where that one does not let go, the sync failed.
#[test]
fn a_body_that_another_program_holds_is_synced_once_it_lets_go() {
    let home = Home::new("owed-held").expect("a home of the kit");
    let file = home.folder().join("a body");
    std::fs::write(&file, b"a body").expect("a file");
    for lets_go in [true, false] {
        let holder = Arc::new(Mutex::new(Some(held(&file).expect("it is held"))));
        let (letting, calls) = (Arc::clone(&holder), Arc::new(AtomicU32::new(0)));
        let counted = Arc::clone(&calls);
        let pause = Pause::new(move |_| {
            if counted.fetch_add(1, Ordering::SeqCst) == 1 && lets_go {
                *letting.lock().expect("no panic") = None;
            }
        });
        let owed = Owed::new(pause);
        owed.owes(Body {
            reference: reference_of(b"a body"),
            file: file.clone(),
            open: None,
            unread: false,
            bytes: 6,
            folders: Vec::new(),
        });
        let synced = owed.sync(&|sync| sync());
        let calls = calls.load(Ordering::SeqCst);
        if cfg!(windows) && !lets_go {
            let why = synced.expect_err("it is held").to_string();
            assert!(why.contains(&file.display().to_string()), "{why}");
            assert_eq!((calls, owed.failed()), (MOVE_TRIES - 1, true));
        } else {
            synced.expect("it is synced");
            assert_eq!(calls, if cfg!(windows) { 2 } else { 0 });
            assert!(owed.settled());
        }
    }
}

/// Another process may write the file of a body while a put writes its own, and hold it so that Windows
/// refuses the move. That file is none of this put, so it is held to its hash and its sync is owed.
#[test]
fn a_file_that_takes_the_name_during_a_put_is_held_to_its_hash() {
    let words = words();
    for there in [&words[..], b"another"] {
        let home = Home::new("owed-there").expect("a home of the kit");
        let mut store = open(&home).store;
        let file = file_of(&home, &reference_of(&words));
        let holder = Arc::new(Mutex::new(None));
        let steps = Arc::new(Mutex::new(Vec::new()));
        let (holds, told, text) = (Arc::clone(&holder), Arc::clone(&steps), there.to_vec());
        let on = on_the_bodies(&home, move |step, _| {
            told.lock().expect("no panic").push(step);
            if step == OfABody::Written {
                std::fs::write(&file, &text)?;
                *holds.lock().expect("no panic") = Some(held(&file)?);
            }
            Ok(())
        });
        store.begin_group(Durability::Written).expect("a group");
        store.mark_job().expect("a job begins");
        let put = store.put(clean::passed(&words));
        let taken = core::mem::take(&mut *steps.lock().expect("no panic"));
        *holder.lock().expect("no panic") = None;
        drop(on);
        store.keep_job().expect("the job is kept");
        store.commit_group().expect("the group commits");
        if !cfg!(windows) {
            assert_eq!(taken, [OfABody::Written, OfABody::Moved { synced: false }]);
        } else {
            assert_eq!(taken, [OfABody::Written, OfABody::Held]);
        }
        if cfg!(windows) && there != words {
            let why = put.expect_err("it is another one").to_string();
            assert!(why.contains("another body"), "{why}");
            assert_eq!(marks(&store), [""; 0]);
        } else {
            let body = put.expect("the body is put");
            assert_eq!(marks(&store), [body.as_str()]);
            pass(&mut store);
            assert_eq!(Blobs::get(&store, &body).expect("the body"), words);
        }
        store.close().expect("the store closes");
    }
}

/// A job may owe the syncs of so many bodies, of which fewer stay open, and syncs the next one itself. A pass
/// of the syncer makes room.
#[test]
fn past_the_bound_a_put_syncs_its_body_itself() {
    let home = Home::new("owed-bound").expect("a home of the kit");
    let mut store = open(&home).store;
    let bodies: Vec<_> = (0..=MOST)
        .map(|n| format!("the body {n}").into_bytes())
        .collect();
    let bodies: Vec<_> = bodies.iter().map(Vec::as_slice).collect();
    put(&mut store, Durability::Written, 1, &bodies);
    assert_eq!(store.blobs.bodies_synced(), 1);
    assert_eq!(marks(&store).len(), MOST);
    assert_eq!(store.blobs.unsynced().open(), MOST_OPEN);
    pass(&mut store);
    assert_eq!(store.blobs.unsynced().open(), 0);
    put(&mut store, Durability::Written, 2, &[b"one more"]);
    assert_eq!(store.blobs.bodies_synced(), 1);
    assert_eq!(marks(&store), [reference_of(b"one more").as_str()]);
    store.close().expect("the store closes");
}

/// While a body is owed, the folder that its put made may not be on the disk under its name. So a put in
/// that folder which syncs its body itself syncs the names of every folder above it as well.
#[cfg(unix)]
#[test]
fn a_put_beside_an_owed_body_syncs_the_name_of_the_folder_that_the_other_made() {
    let home = Home::new("owed-folder").expect("a home of the kit");
    let names = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::clone(&names);
    let _told = on_the_bodies(&home, move |step, path| {
        if step == OfABody::Names {
            told.lock().expect("no panic").push(path.to_owned());
        }
        Ok(())
    });
    let folder_of = |body: &[u8]| {
        let file = file_of(&home, &reference_of(body));
        file.parent().expect("a folder").to_owned()
    };
    let first = b"the first body in its folder".to_vec();
    let mut others = (0..).map(|n| format!("another body {n}").into_bytes());
    let second = others.find(|body| folder_of(body) == folder_of(&first));
    let second = second.expect("one of the same first byte");
    let mut store = open(&home).store;
    store
        .put(clean::passed(b"one before"))
        .expect("a body is put");
    store
        .begin_group(Durability::Written)
        .expect("a group begins");
    store.put(clean::passed(&first)).expect("a body is put");
    names.lock().expect("no panic").clear();
    store.blobs.later(false);
    store.put(clean::passed(&second)).expect("a body is put");
    let named = names.lock().expect("no panic").clone();
    let folder = folder_of(&first);
    let above = folder.parent().expect("a folder").to_owned();
    assert!(
        named.contains(&folder) && named.contains(&above),
        "{named:?}"
    );
    store.commit_group().expect("the group commits");
    store.close().expect("the store closes");
}

/// A body of a list that holds no file.
fn body(n: u8, bytes: u64) -> Body {
    Body {
        reference: reference_of(&[n]),
        file: PathBuf::from("no such folder").join(n.to_string()),
        open: None,
        unread: false,
        bytes,
        folders: Vec::new(),
    }
}

/// What may be owed is bounded in bytes as well.
#[test]
fn the_bytes_that_are_owed_are_bounded() {
    let owed = Owed::new(Pause::none());
    assert!(owed.has_room(MOST_BYTES) && !owed.has_room(MOST_BYTES + 1));
    owed.owes(body(1, MOST_BYTES - 10));
    assert!(owed.has_room(10) && !owed.has_room(11));
    owed.owes(body(1, MOST_BYTES - 10));
    assert!(owed.has_room(10), "a body that is put again is one body");
}

/// A body that is put again while a sync of it runs waits for the next one, and its mark with it. A file
/// that is gone owes nothing. A sync that fails leaves every body on the list, and so does each one after
/// it, which gives the words of the first failure.
#[test]
fn a_body_that_is_put_again_during_its_sync_waits_for_the_next_one() {
    let home = Home::new("owed-again").expect("a home of the kit");
    let there = |n: u8| {
        let file = home.folder().join(n.to_string());
        std::fs::write(&file, [n]).expect("a file");
        Body { file, ..body(n, 1) }
    };
    let owed = Owed::new(Pause::none());
    owed.owes(there(1));
    owed.owes(there(2));
    owed.owes(body(3, 1));
    for says in [Some("the first failure"), Some("the second failure"), None] {
        let synced = owed.sync(&|sync| match says {
            Some(says) => Err(std::io::Error::other(says)),
            None => sync(),
        });
        let why = synced.expect_err("one failed").to_string();
        assert!(why.contains("the first failure"), "{says:?}: {why}");
        assert!(!why.contains("the second failure"), "{says:?}: {why}");
        assert!(!owed.nothing_waits() && owed.synced().is_empty());
    }

    let owed = Owed::new(Pause::none());
    owed.owes(there(1));
    owed.owes(there(2));
    owed.owes(body(3, 1));
    owed.sync(&|sync| {
        owed.owes(there(2));
        sync()
    })
    .expect("a file that is gone is synced");
    assert!(!owed.nothing_waits());
    let synced = [body(1, 1).reference, body(3, 1).reference];
    assert_eq!(owed.synced(), synced);
    owed.sync(&|sync| sync()).expect("it is synced");
    assert!(owed.nothing_waits());
    assert_eq!(owed.synced(), [body(2, 1).reference]);
    assert!(owed.synced().is_empty(), "each is given once");
    owed.owes(there(1));
    owed.owes(there(2));
    owed.sync(&|sync| sync()).expect("it is synced");
    owed.owes(there(2));
    let marks = "a body that waits again keeps its mark";
    assert_eq!(owed.synced(), [body(1, 1).reference], "{marks}");
    owed.sync(&|sync| sync()).expect("it is synced");
    assert_eq!(owed.synced(), [body(2, 1).reference]);
}
