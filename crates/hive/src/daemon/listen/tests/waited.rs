//! What the drain does for the folders by which the writer goes (`Drain::pass`).

use hive_core::event::Source;
use hive_core::event::workspace::Folder;
use hive_core::id::{NodeId, PersonId};
use hive_registry::file::Disk as FilesOnDisk;
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk;
use serde_json::json;

use super::*;
use crate::daemon::defined::Watching;
use crate::daemon::listen::person_of;
use crate::daemon::picture::tests::Case;
use crate::daemon::picture::{Looked, Reported};
use crate::daemon::served::{Handing, Through};

/// A job that asks no disk goes by what was read last, so that has to be read again: whoever asks after a pass of the drain has
/// the folder read anew.
#[test]
fn a_folder_is_read_anew_after_each_pass_of_the_drain() {
    let (now, before, then) = ("/work/now", "/work/shop", "/srv/till");
    let home = TestHome::new("drain-reads-anew").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([before, then]);
    let hub = || started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub().go_by(&case.picture);
    let drain = drain_of(&home, &started);

    let folder = Reported::by_a_hook(Folder::new(now).expect("a folder"));
    let lies = || {
        case.is_at_rest();
        let known = case.picture.reported(&folder).ok()?;
        Some(known.given.resolved?.as_str().to_owned())
    };
    case.disk.leads(now, before);
    case.picture.look_at(&folder, WAIT);
    assert_eq!(lies().as_deref(), Some(before));
    case.disk.leads(now, then);
    assert_eq!(lies().as_deref(), Some(before));
    assert_eq!(lies().as_deref(), Some(before), "it was read just now");
    drain.pass().expect("a pass of the drain");
    assert_eq!(lies().as_deref(), Some(before), "nobody waits for the disk");
    assert_eq!(lies().as_deref(), Some(then), "it was read since");
}

/// The person keeps their folder as a repository, with the home of the daemon in it, which is reached through a link. The picture of
/// a start takes the word of the registry for whose that repository is, and knows the home by both of its paths.
#[test]
fn the_picture_of_a_start_knows_the_person_and_each_path_of_the_home() {
    let files = TestHome::new("start-person").expect("a folder of the test");
    let above = files.folder().canonicalize().expect("it is there");
    let (person, home) = (above.join("ada"), above.join("ada").join("kept"));
    for folder in [person.join(".git"), home.clone()] {
        std::fs::create_dir_all(folder).expect("a folder of the test");
    }
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let ids = Home {
        node: NodeId::new(at, [0x11; RANDOM_BYTES]),
        person: PersonId::new(at, [0x12; RANDOM_BYTES]),
        unfiled: ProjectId::new(at, [0x13; RANDOM_BYTES]),
    };
    let watching = Watching::load(
        &home,
        ids,
        Arc::new(SimulatedClock::new(at)),
        Arc::new(FilesOnDisk),
        Arc::new(Disk),
        Some(person.clone()),
    );
    let is_kept_by_them = |watching| {
        let keeper = person_of(&home, watching).whose.keeper(&FilesOnDisk, &home);
        keeper.expect("it is known").as_ref() == Some(&person)
    };
    assert!(is_kept_by_them(None), "the premise");
    assert!(!is_kept_by_them(Some(&watching)));
    assert!(person_of(&home, None).homes.iter().eq([&home]));
    #[cfg(unix)]
    {
        let link = above.join("link");
        std::os::unix::fs::symlink(&home, &link).expect("a link of the test");
        assert_eq!(person_of(&link, None).homes, [link, home]);
    }
}

/// The start gives the hub its picture, so no job of the writer asks the disk for the folder in a line of a transcript. Nobody
/// read that folder yet, so the line is left, and it is taken once a reader did.
#[test]
fn a_started_daemon_takes_a_transcript_once_a_reader_knows_its_folder() {
    let home = TestHome::new("start-by-a-picture").expect("a home of the test");
    let shop = home.folder().join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    let started = started(&home);
    let through = Through(Arc::clone(&started.hub));
    let named = |path: &Path| Folder::new(path.to_str().expect("a text")).expect("a folder");
    let (folder, file) = (named(&shop), named(home.folder()));
    let line = json!({
        "type": "user", "uuid": "20000000-0000-4000-8000-000000000001", "parentUuid": null,
        "sessionId": "7b1c2d3e-0000-4000-8000-000000000001", "cwd": folder.as_str(),
        "version": "2.1.0", "isSidechain": false, "timestamp": "2029-12-31T00:00:01.000Z",
        "message": {"role": "user", "content": "count the pears"},
    });
    let hands = || {
        through.hand(Handing {
            harness: "claude-code".to_owned(),
            source: Source::TranscriptImport,
            bytes: format!("{line}\n").into_bytes(),
            file: Some(file.clone()),
            resume: None,
            adding: Box::new(|_| Ok(Vec::new())),
        })
    };
    let not = hands().expect_err("a job asked the disk itself");
    assert!(not.is_taken_later(), "{not}");
    let hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let picture = hub.picture().cloned().expect("the hub has a picture");
    drop(hub);
    let folder = Reported::in_a_transcript(folder.clone(), file.clone());
    assert_eq!(picture.look_at(&folder, WAIT), Looked::Now);
    hands().expect("its folder is known");
}

/// The answer for a folder turns too old within the job that files the first transcript of a session. The store takes back what
/// the job wrote. So that transcript goes first still, and that of a worker, which came behind it, does not open the run. It is so
/// where the first one was left before, and where its folder was known since another file had asked for it.
#[test]
fn a_transcript_that_is_left_by_the_end_of_its_job_goes_first_still() {
    let (away, here) = ("/work/shop", "/srv/till");
    let line = |session: u8, folder: &str| {
        json!({
            "type": "user", "uuid": format!("20000000-0000-4000-8000-00000000000{session}"), "parentUuid": null,
            "sessionId": format!("7b1c2d3e-0000-4000-8000-00000000000{session}"), "cwd": folder,
            "version": "2.1.0", "isSidechain": false, "timestamp": "2029-12-31T00:00:01.000Z",
            "message": {"role": "user", "content": "count the pears"},
        })
    };
    // An answer, as no event is made of the prompt of a worker.
    let mut worker = line(1, here);
    worker["type"] = json!("assistant");
    worker["isSidechain"] = json!(true);
    worker["agentId"] = json!("a0000000000000001");
    worker["uuid"] = json!("30000000-0000-4000-8000-000000000001");
    worker["requestId"] = json!("req_1");
    worker["message"] = json!({
        "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-haiku-5-5",
        "content": [{"type": "text", "text": "twelve"}], "stop_reason": "end_turn",
        "usage": {"input_tokens": 2, "output_tokens": 3, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0},
    });
    let (own, other) = (line(1, away), line(2, away));
    for was_left in [true, false] {
        let home = TestHome::new("left-by-the-end").expect("a home of the test");
        let started = started(&home);
        let case = Case::with([away, here]);
        let hub = || started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        hub().go_by(&case.picture);
        let through = Through(Arc::clone(&started.hub));
        let is_taken = |line: &serde_json::Value| {
            let taken = through.hand(Handing {
                harness: "claude-code".to_owned(),
                source: Source::TranscriptImport,
                bytes: format!("{line}\n").into_bytes(),
                file: Some(Folder::new("/home/ada/transcripts").expect("a folder")),
                resume: None,
                adding: Box::new(|_| Ok(Vec::new())),
            });
            case.is_at_rest();
            taken
                .inspect_err(|not| assert!(not.is_taken_later(), "{not}"))
                .is_ok()
        };
        let before = if was_left {
            [&own, &worker].to_vec()
        } else {
            [&other].to_vec()
        };
        assert!(
            before.into_iter().all(|line| !is_taken(line)),
            "nobody read it yet"
        );
        let slow = case.is_slow_to_add_a_checkout();
        hub().watch_checkouts(Arc::clone(&slow) as _);
        assert!(!is_taken(&own), "the answer is too old: {was_left}");
        assert!(slow.was(), "the premise");
        assert!(!is_taken(&worker), "nobody knows its folder: {was_left}");
        assert!(!is_taken(&worker), "it goes behind the other: {was_left}");
        assert!((0..2).any(|_| is_taken(&own)), "{was_left}");
        assert!((0..2).any(|_| is_taken(&worker)), "{was_left}");
    }
}
