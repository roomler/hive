//! The bodies of the store in the job of a part (`served.rs`, A part that writes), over a store on the
//! disk behind its writer.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use hive_core::body::BodyRef;
use hive_core::strategy::examples;
use hive_core::time::Timestamp;
use hive_store::blobs::clean::passed;
use hive_store::contract::{BlobError, Blobs, StoreError};
use hive_store::log::writer::Log;
use hive_store::sqlite::SqliteStore;

use super::super::super::{Hub, NotWritten};
use super::{Bench, texts};
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::served::Writing;

/// Runs a job on the writer as a part does, and gives what the job gave.
fn as_a_part<T: Send + 'static>(
    hub: &mut Hub<SqliteStore>,
    job: impl FnOnce(&mut dyn Writing) -> Result<T, StoreError> + Send + 'static,
) -> Result<T, NotWritten> {
    let gave = Arc::new(Mutex::new(None));
    let given = Arc::clone(&gave);
    let waiting = hub
        .write(Box::new(move |writing| {
            *given.lock().expect("no job panics") = Some(job(writing)?);
            Ok(())
        }))
        .expect("the writer takes the job");
    hub.written(waiting.kept_now())?;
    let gave = gave.lock().expect("no job panics").take();
    Ok(gave.expect("a job that is kept gave something"))
}

/// The bodies of the store in a job.
fn bodies(writing: &mut dyn Writing) -> Result<&mut dyn Blobs, StoreError> {
    let none = || StoreError::new("the job was given no bodies");
    writing.bodies().ok_or_else(none)
}

/// Puts a body.
fn puts(writing: &mut dyn Writing, body: &[u8]) -> Result<BodyRef, StoreError> {
    bodies(writing)?.put(passed(body)).map_err(StoreError::new)
}

/// The body of a reference, as the job of a part reads it.
fn read(hub: &mut Hub<SqliteStore>, body: BodyRef) -> Result<Vec<u8>, BlobError> {
    as_a_part(hub, move |writing| Ok(bodies(writing)?.get(&body))).expect("the job runs")
}

/// The files below a folder.
fn files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let entries = entries.map(|entry| entry.expect("an entry").path());
    entries
        .flat_map(|path| match path.is_dir() {
            true => files(&path),
            false => vec![path],
        })
        .collect()
}

/// A body that the job of a part puts is read by the next one, and one whose job fails behind it is
/// gone with its file, as nothing of that job is in the log.
#[test]
fn a_part_writes_a_body_and_one_whose_job_fails_goes_with_it() {
    let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let mut bench = Bench::new("bodies-of-a-part", at);
    let mut hub = bench.hub(false);
    let running = (hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS)))
        .expect("the writer of the store starts");
    let blobs = bench.home.folder().join("blobs");

    let kept = as_a_part(&mut hub, move |writing| puts(writing, b"a body")).expect("it is kept");
    let there = read(&mut hub, kept.clone()).expect("the body is there");
    assert_eq!(there, b"a body");
    assert_eq!(files(&blobs).len(), 1);

    let event = examples().into_iter().next().expect("an example");
    let event = serde_json::to_string(&event).expect("an event is JSON");
    let lost = Arc::new(Mutex::new(None));
    let put = Arc::clone(&lost);
    let failed = as_a_part(&mut hub, move |writing| -> Result<(), StoreError> {
        *put.lock().expect("no job panics") = Some(puts(writing, b"another body")?);
        writing.writer().append(vec![event])?;
        Err(StoreError::new("the job fails"))
    });
    assert!(matches!(failed, Err(NotWritten::Store(_))), "{failed:?}");
    let lost = lost.lock().expect("no job panics").take();
    let lost = lost.expect("the body was put");
    let gone = read(&mut hub, lost);
    assert!(matches!(gone, Err(BlobError::Unknown)), "{gone:?}");
    assert_eq!(files(&blobs).len(), 1, "the file of the body went");
    assert_eq!(texts(&hub), Vec::<String>::new(), "no event stands");
    assert!(read(&mut hub, kept).is_ok(), "the body before it stays");
    drop(hub);
    running.stop().expect("the writer stops");
}
