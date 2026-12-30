//! What the drain does for the folders of the sessions (`Drain::waited`).

use hive_core::event::Source;
use hive_core::event::workspace::Folder;
use hive_core::id::{NodeId, PersonId, SessionId};
use hive_registry::file::Disk as FilesOnDisk;
use hive_store::ingest::Home;
use hive_store::ingest::places::Disk;
use serde_json::json;

use super::*;
use crate::daemon::defined::Watching;
use crate::daemon::listen::person_of;
use crate::daemon::picture::tests::{BROKEN, Case, Does};
use crate::daemon::picture::{AGAIN, LATELY, Looked, Reported};
use crate::daemon::served::{Handing, Through};
use crate::daemon::spool::Note;
use crate::daemon::stamp::{SEED_BYTES, Stamp};
use crate::daemon::waits::{BOUNDS, Bounds, Input, Kept, Kind, Said, Waits};

fn session() -> SessionId {
    "019af463-8f9b-7007-8203-040506070809"
        .parse()
        .expect("an id")
}

/// Has the daemon go by the disk of `case`, and the sessions that wait in `waits`. It gives those as the hub holds them.
fn goes_by(started: &Started, case: &Case, waits: Waits) -> Arc<Mutex<Waits>> {
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.go_by(&case.picture, waits);
    hub.waits().expect("the hub has them")
}

/// An input of [`session`], which runs in `folder`.
fn one_of(folder: &str) -> Input {
    Input {
        stamp: Stamp {
            at: "2026-03-01T09:00:00.000Z".parse().expect("a time"),
            seed: [7; SEED_BYTES],
        },
        said: Said::of(Kind::Hook, folder.to_owned()),
        note: Note::default(),
        body: b"{}".to_vec(),
    }
}

/// The writer asks no disk, so what it goes by has to be read again also while no session waits: whoever asks after a pass of
/// the drain has the folder read anew.
#[test]
fn a_folder_is_read_anew_after_each_pass_of_the_drain() {
    let (now, before, then) = ("/work/now", "/work/shop", "/srv/till");
    let home = TestHome::new("drain-reads-anew").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([before, then]);
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines, [""; 0]);
    goes_by(&started, &case, waits);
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
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        hub().go_by(&case.picture, waits);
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

/// An input that waits stands in a file of its own, which has to be on the disk before the file goes in which it stood before.
/// Where the system does not say so, its take is an error, and the drain hands its hook again. That is said once. The others are
/// taken.
#[test]
fn a_hook_that_waits_leaves_the_spool_once_it_is_on_the_disk() {
    let home = TestHome::new("drain-waits-synced").expect("a home of the test");
    let started = started(&home);
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let kept = waits.keep((HARNESS, session()), &one_of("/work/shop"));
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    let case = Case::with(["/work/shop"]);
    goes_by(&started, &case, waits);
    let files = home.folder().join("spool").join(HARNESS).join("waits");
    let file = files.join(format!("{}.log", session()));
    let aside = home.folder().join("aside");
    std::fs::rename(&file, &aside).expect("nobody holds it");
    std::fs::create_dir(&file).expect("a folder in its place");
    let (diagnostics, said) = Diagnostics::new();
    let takes = || {
        let stamps = [one_of("/work/shop").stamp, stamp_at(7), stamp_at(8)];
        let refused = io::Error::from(io::ErrorKind::InvalidData);
        let mut taken = [Ok(()), Ok(()), Err(refused)];
        once_held(&started.hub, &stamps, &mut taken, &diagnostics);
        taken.map(|taken| taken.map_err(|why| why.kind()))
    };
    let refused = Err(io::ErrorKind::InvalidData);
    let stays = Err(io::ErrorKind::ResourceBusy);
    for is_first in [true, false] {
        assert_eq!(takes(), [stays, Ok(()), refused], "once_held in listen.rs");
        let said = said.taken();
        let is_said = said.contains(&file.display().to_string());
        assert_eq!(is_said, is_first, "Waits::sync in waits.rs: {said}");
    }
    std::fs::remove_dir(&file).expect("it is removed");
    std::fs::rename(&aside, &file).expect("it is back");
    assert_eq!(takes(), [Ok(()), Ok(()), refused]);
}

/// The folder answered, and by the time that what waited is handed on nobody knows any more. The store takes back what the job
/// wrote, and nothing else notes that the hook was taken: it is in the log once the folder answers again.
#[test]
fn what_waited_does_not_go_on_where_nobody_knows_any_more() {
    let away = "/work/shop";
    let home = TestHome::new("drain-unknown-again").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hook = serde_json::json!({
        "hook_event_name": "SessionStart",
        "session_id": "7b1c2d3e-0000-4000-8000-000000000001",
        "source": "startup",
        "cwd": away,
    });
    let hook = hook.to_string();
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    case.is_at_rest();
    let is_begun = || {
        let mut events = events_of(&started).into_iter();
        events.any(|event| event["kind"] == "run.started")
    };
    let session = locked(&waits).waiting()[0].session;
    let step = locked(&waits).next(session, 9, u64::MAX);
    for input in step.expect("it reads") {
        let of = (HARNESS, session);
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let served = hub.serve_waiting(of, &input, None, &InOrder::new(false));
        let_go(hub);
        let Served::Waits(waiting) = served else {
            panic!("the job is handed on");
        };
        let kept = waiting.kept_now();
        let answer = with_the_log_followed(&started.hub, kept, Hub::answer_kept);
        assert_eq!(answer.status, 500, "the module doc of hub/waiting.rs");
    }
    assert!(!is_begun(), "the module doc of hub/waiting.rs");

    let drain = drain_of(&home, &started);
    case.disk.turns(away, None);
    case.passes_by(AGAIN);
    for _ in 0..3 {
        drain.pass().expect("a pass of the drain");
        case.is_at_rest();
    }
    assert!(!locked(&waits).holds(session));
    assert!(is_begun(), "nothing noted that it was taken");
}

/// The folder of a session is a link to a drive. Where nothing is there, the drive may be out: the session waits for a day, and is
/// filed without a project then. So it is where the drive gives an error of the device. A drive that gives no answer is waited for as long as it takes, and that nothing is there for a
/// moment as it comes back ends no wait.
#[test]
fn a_session_whose_folder_is_nowhere_has_no_project_after_a_day() {
    const HOUR: Duration = Duration::from_hours(1);
    let (link, kept) = ("/work/now", "/Volumes/Kept/shop");
    let nothing = Some(Does::GivesUp(io::ErrorKind::NotFound));
    let no_answer = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    let broken = Some(Does::Errs(BROKEN[0]));
    // What the drive does, how long, and whether the session is filed behind that.
    let out = [
        (nothing, AGAIN, false),
        (nothing, 23 * HOUR, false),
        (nothing, HOUR, true),
    ];
    let errs = [
        (broken, AGAIN, false),
        (broken, 23 * HOUR, false),
        (broken, HOUR, true),
    ];
    let away = [
        (no_answer, 72 * HOUR, false),
        (nothing, AGAIN, false),
        (None, AGAIN, true),
    ];
    let long_away = [
        (no_answer, 72 * HOUR, false),
        (nothing, AGAIN, false),
        (nothing, AGAIN, false),
        (nothing, AGAIN, true),
    ];
    let cases = [
        ("out", &out[..], false),
        ("broken", &errs[..], false),
        ("away", &away[..], true),
        ("long-away", &long_away[..], false),
    ];
    for (name, steps, has_its_folder) in cases {
        let home = TestHome::new(&format!("drain-{name}")).expect("a home of the test");
        let started = started(&home);
        let case = Case::with([link]);
        case.disk.leads(link, kept);
        case.disk.turns(kept, steps[0].0);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        let hook = serde_json::json!({
            "hook_event_name": "SessionStart",
            "session_id": "7b1c2d3e-0000-4000-8000-000000000001",
            "source": "startup",
            "cwd": link,
        });
        let hook = hook.to_string();
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        case.is_at_rest();
        let clock = SimulatedClock::new(locked(&waits).waiting()[0].since);
        let (diagnostics, said) = Diagnostics::new();
        let mut drain =
            Arc::into_inner(drain_of(&home, &started)).expect("the drain is of nobody else");
        drain.clock = Arc::new(clock.clone());
        drain.diagnostics = diagnostics;
        let is_begun = || {
            let mut events = events_of(&started).into_iter();
            events.any(|event| event["kind"] == "run.started")
        };
        for (n, (does, long, is_filed)) in steps.iter().enumerate() {
            case.disk.turns(kept, *does);
            case.passes_by(*long);
            let millis = u64::try_from(long.as_millis()).expect("a small number");
            clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
            for _ in 0..3 {
                drain.pass().expect("a pass of the drain");
                case.is_at_rest();
            }
            assert_eq!(
                is_begun(),
                *is_filed,
                "{name} {n}: Drain::is_over in listen.rs"
            );
        }
        assert_eq!(locked(&waits).waiting(), [], "{name}");
        let events = events_of(&started);
        let is_named = events.iter().any(|event| event.to_string().contains(kept));
        assert_eq!(is_named, has_its_folder, "{name}");
        let said = said.taken();
        let is_without = said.contains("without a project");
        let told = (said.lines().count(), is_without);
        assert_eq!(told, (1, !has_its_folder), "{name}: {said}");
        case.follows_for_the_search(link);
    }
}

/// The clock of the machine was ahead as the disk said first that nothing is at the folder of a session, and is set right behind that.
/// The session waits for a day all the same, and not until the clock comes to where it was.
#[test]
fn a_session_waits_for_a_day_though_the_clock_was_ahead_at_first() {
    const HOUR: Duration = Duration::from_hours(1);
    let (away, kept) = ("/work/now", "/Volumes/Kept/shop");
    let home = TestHome::new("drain-clock-ahead").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk.leads(away, kept);
    let nothing = Some(Does::GivesUp(io::ErrorKind::NotFound));
    case.disk.turns(kept, nothing);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hook = hook_of_one(1, away, "SessionStart", &json!({"source": "startup"}));
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    case.is_at_rest();
    let came = locked(&waits).waiting()[0].since;
    let after = |hours: u32| {
        let millis = u64::try_from((hours * HOUR).as_millis()).expect("a small number");
        let time = hive_core::time::Duration::from_millis(millis).expect("a time");
        came.checked_add(time).expect("a time")
    };
    let clock = SimulatedClock::new(after(400));
    let (mut drain, _) = drain_saying(&home, &started);
    drain.clock = Arc::new(clock.clone());
    let waits_on = |now: u32| {
        clock.set(after(now));
        for _ in 0..3 {
            case.passes_by(AGAIN);
            drain.pass().expect("a pass of the drain");
            case.is_at_rest();
        }
        !locked(&waits).waiting().is_empty()
    };
    let hours = [400, 1, 23, 24];
    assert_eq!(
        hours.map(waits_on),
        [true, true, true, false],
        "Drain::is_over in crates/hive/src/daemon/listen.rs"
    );
    case.follows_for_the_search(away);
}

/// The daemon stops where the log holds a part of what waited of a session, and the folder gives no answer to the next one. The rest goes
/// to the log all the same: nothing of a session waits whose run is there.
#[test]
fn what_waits_behind_a_part_in_the_log_goes_there_though_the_folder_is_away() {
    const WHERE: &str = "Drain::waited in crates/hive/src/daemon/listen.rs";
    let away = "/work/shop";
    let gone = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    let home = TestHome::new("drain-in-part").expect("a home of the test");
    let begins = || {
        let started = started(&home);
        let case = Case::with([away]);
        case.disk.turns(away, gone);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        (started, case, waits)
    };
    let posts = |(started, case, _): &(Started, Case, _), n: usize| {
        for hook in hooks_of_one(n, away, 3) {
            let (status, _) = asked(started, "POST", "/hooks/claude-code", hook.as_bytes());
            assert_eq!(status, 200);
            case.is_at_rest();
        }
    };
    let ended = |started: &Started| {
        let kinds = kinds_of(started).into_iter();
        kinds.filter(|kind| kind == "session.ended").count()
    };
    let first = begins();
    posts(&first, 1);
    let (started, case, waits) = &first;
    // The folder answers, and the daemon hands on the first three of them.
    answers_again(case, away);
    let one = locked(waits).waiting().remove(0);
    let inputs = locked(waits).next(one.session, 3, u64::MAX);
    let step = InOrder::new(false);
    for input in inputs.expect("they read") {
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let served = hub.serve_waiting((HARNESS, one.session), &input, None, &step);
        let_go(hub);
        let Served::Waits(waiting) = served else {
            panic!("what waited is a job of the hub");
        };
        let answer = with_the_log_followed(&started.hub, waiting.kept_now(), Hub::answer_kept);
        assert_eq!(answer.status, 200);
        let went = locked(waits).went(one.session, &[input.stamp]);
        assert_eq!(went.expect("it is let go"), None);
    }
    let held = kinds_of(started).len();
    assert_eq!((held > 0, ended(started)), (true, 0), "the premise");
    let (started, ..) = first;
    stop(started).expect("it stops");

    let next = begins();
    // One that comes in this daemon alone waits on.
    posts(&next, 2);
    let (started, _, waits) = &next;
    assert_eq!(kinds_of(started).len(), held, "the premise");
    let (drain, said) = drain_saying(&home, started);
    drain.pass().expect("a pass of the drain");
    assert_eq!(ended(started), 1, "{WHERE}");
    let waiting: Vec<_> = (locked(waits).waiting().iter())
        .map(|one| one.session)
        .collect();
    assert_eq!(waiting.len(), 1, "{waiting:?}: {WHERE}");
    assert_ne!(waiting[0], one.session, "{WHERE}");
    let said = said.taken();
    assert!(
        said.contains(&format!("held a part of session {}", one.session)),
        "{said}: {WHERE}"
    );
}

/// The daemon stops as a pass of the drain hands on what waited. Nothing more goes to the log, and it waits for the next daemon.
#[test]
fn what_waits_is_not_handed_on_in_a_daemon_that_stops() {
    let home = TestHome::new("drain-stops").expect("a home of the test");
    let started = started(&home);
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let kept = waits.keep((HARNESS, session()), &one_of("/work/shop"));
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    let case = Case::with(["/work/shop"]);
    let waits = goes_by(&started, &case, waits);
    let folder = Reported::by_a_hook(Folder::new("/work/shop").expect("a folder"));
    assert_eq!(case.picture.look_at(&folder, WAIT), Looked::Now);
    let drain = drain_of(&home, &started);
    drain.stopping.stop();
    drain.waited();
    let waiting = locked(&waits).waiting();
    let inputs: Vec<_> = waiting.iter().map(|one| one.inputs).collect();
    assert_eq!(inputs, [1], "Drain::goes_on in listen.rs");
}

/// A session waits for a folder, and the drain passes at once when it answers, and not at its next tick.
#[test]
fn the_drain_passes_as_soon_as_a_folder_answers() {
    let away = "/work/shop";
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (tick, ticks) = mpsc::sync_channel(1);
    ticks_on_answer(&case.picture, &tick);
    let folder = Reported::by_a_hook(Folder::new(away).expect("a folder"));
    case.picture.look_at(&folder, WAIT);
    assert!(case.picture.reported(&folder).is_err(), "the premise");
    assert!(ticks.try_recv().is_err(), "ticks_on_answer in listen.rs");
    case.disk.turns(away, None);
    case.passes_by(AGAIN);
    case.picture.look_at(&folder, WAIT);
    let came = ticks.recv_timeout(WAIT);
    assert!(came.is_ok(), "ticks_on_answer in listen.rs");
}

/// What is kept of a session did not read at the start, as where another program held the file. A pass of the drain reads it
/// again.
#[test]
fn a_file_that_did_not_read_is_read_again_by_a_pass_of_the_drain() {
    let home = TestHome::new("drain-reads-again").expect("a home of the test");
    let started = started(&home);
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let kept = waits.keep((HARNESS, session()), &one_of("/work/shop"));
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    let folder = home.folder().join("spool").join(HARNESS).join("waits");
    let (file, aside) = (
        folder.join(format!("{}.log", session())),
        home.folder().join("aside"),
    );
    std::fs::rename(&file, &aside).expect("it is away");
    std::fs::create_dir(&file).expect("a folder in its place");
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let case = Case::with(["/work/shop"]);
    let waits = goes_by(&started, &case, waits);
    (case.disk).turns("/work/shop", Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let drain = drain_of(&home, &started);
    for is_there in [false, true] {
        if is_there {
            std::fs::remove_dir(&file).expect("it is removed");
            std::fs::rename(&aside, &file).expect("it is back");
        }
        drain.pass().expect("a pass of the drain");
        case.is_at_rest();
        let waiting = locked(&waits).waiting().len();
        assert_eq!(waiting, usize::from(is_there), "Drain::waited in listen.rs");
    }
}

/// Nothing that came of the session had room, so nothing of it is left to hand on. It ends to wait all the same once its folder
/// answers, and not before.
#[test]
fn a_session_that_lost_everything_waits_no_more_once_its_folder_answers() {
    let away = "/work/shop";
    let home = TestHome::new("drain-lost-all").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let no_room = Bounds {
        of_one: 1,
        of_all: 1,
    };
    let (mut waits, _) = Waits::open(home.folder(), no_room);
    let session = session();
    let kept = waits.keep((HARNESS, session), &one_of(away));
    assert_eq!(kept.expect("it is counted"), Kept::Lost);
    let waits = goes_by(&started, &case, waits);
    let drain = drain_of(&home, &started);
    let passes = || {
        for _ in 0..3 {
            drain.pass().expect("a pass of the drain");
            case.is_at_rest();
        }
        locked(&waits).holds(session)
    };
    assert!(passes(), "the folder gives no answer");
    case.disk.turns(away, None);
    case.passes_by(AGAIN);
    assert!(
        !passes(),
        "Drain::goes_on in crates/hive/src/daemon/listen.rs"
    );
}

/// The passes of the drain can lie further from each other than an answer counts, as behind a spool of thousands of hooks. The
/// answer that the pass before had brought is too old at each of them then. What waited goes on all the same, with the first pass
/// behind the answer of the folder.
#[test]
fn a_session_goes_on_however_long_a_pass_of_the_drain_takes() {
    let away = "/work/shop";
    let home = TestHome::new("drain-long-passes").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    let gives_up = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    case.disk.turns(away, gives_up);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hook = json!({
        "hook_event_name": "SessionStart",
        "session_id": "7b1c2d3e-0000-4000-8000-000000000001",
        "source": "startup",
        "cwd": away,
    });
    let hook = hook.to_string();
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    let drain = drain_of(&home, &started);
    let pass = || {
        case.is_at_rest();
        case.passes_by(LATELY + Duration::from_secs(5));
        drain.pass().expect("a pass of the drain");
        !locked(&waits).waiting().is_empty()
    };
    assert_eq!([(); 3].map(|()| pass()), [true; 3], "it gives no answer");
    case.disk.turns(away, None);
    // A reader may take longer than a pass waits for it.
    assert!(
        (0..200).any(|_| !pass()),
        "Drain::waited in crates/hive/src/daemon/listen.rs"
    );
}

/// The hook `name` of the session `n` in `folder`, with `more` in it.
fn hook_of_one(n: usize, folder: &str, name: &str, more: &serde_json::Value) -> String {
    let mut hook = json!({
        "hook_event_name": name, "cwd": folder,
        "session_id": format!("7b1c2d3e-0000-4000-8000-0000000000{n:02}"),
    });
    let members = more.as_object().expect("an object").clone();
    hook.as_object_mut().expect("an object").extend(members);
    hook.to_string()
}

/// The hooks of a session of so many `turns` in `folder`.
fn hooks_of_one(n: usize, folder: &str, turns: usize) -> Vec<String> {
    let of = |name: &str, more| hook_of_one(n, folder, name, &more);
    let mut hooks = vec![of("SessionStart", json!({"source": "startup"}))];
    for turn in 0..turns {
        let prompt = format!("p-{turn}");
        hooks.push(of(
            "UserPromptSubmit",
            json!({"prompt": "go on", "prompt_id": prompt}),
        ));
        hooks.push(of(
            "Stop",
            json!({"prompt_id": prompt, "stop_hook_active": false}),
        ));
    }
    hooks.push(of("SessionEnd", json!({"reason": "other"})));
    hooks
}

/// The kinds of the events of the log that begin and end a session and its turns, in their order.
fn kinds_of(started: &Started) -> Vec<String> {
    let events = events_of(started).into_iter();
    let kinds = events.map(|event| event["kind"].as_str().expect("a kind").to_owned());
    let is_of = |kind: &String| {
        let (of, what) = kind.split_once('.').expect("a kind has two parts");
        ["session", "turn"].contains(&of) && ["started", "ended"].contains(&what)
    };
    kinds.filter(is_of).collect()
}

/// A drain of the test as [`drain_of`] makes it, with what it says.
fn drain_saying(home: &TestHome, started: &Started) -> (Drain, crate::daemon::diagnostics::Queue) {
    let (diagnostics, said) = Diagnostics::new();
    let mut drain = Arc::into_inner(drain_of(home, started)).expect("of nobody else");
    drain.diagnostics = diagnostics;
    (drain, said)
}

/// Has the folder answer from now on, and asks for it until that is known.
fn answers_again(case: &Case, folder: &str) {
    case.disk.turns(folder, None);
    case.passes_by(AGAIN);
    let folder = Reported::by_a_hook(Folder::new(folder).expect("a folder"));
    for _ in 0..3 {
        if case.picture.reported(&folder).is_err() {
            case.picture.asks_again();
            case.is_at_rest();
        }
    }
}

/// The log does not take the first of what waited, and would take those behind it. None of them goes there before it does, however
/// they are handed.
#[test]
fn what_stands_behind_an_input_that_is_not_taken_is_not_taken_either() {
    let away = "/work/shop";
    let home = TestHome::new("drain-in-order").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    let gives_up = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    case.disk.turns(away, gives_up);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    for hook in hooks_of_one(1, away, 2) {
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        case.is_at_rest();
    }
    let session = locked(&waits).waiting()[0].session;
    let inputs = locked(&waits)
        .next(session, 9, u64::MAX)
        .expect("they read");
    let hands = |input: &Input, step: &InOrder| {
        let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let served = hub.serve_waiting((HARNESS, session), input, None, step);
        let_go(hub);
        let Served::Waits(waiting) = served else {
            panic!("the job is handed on");
        };
        with_the_log_followed(&started.hub, waiting.kept_now(), Hub::answer_kept).status
    };
    let step = InOrder::new(false);
    assert_eq!(hands(&inputs[0], &step), 500, "the folder gives no answer");
    answers_again(&case, away);
    for input in &inputs[1..] {
        assert_eq!(
            hands(input, &step),
            500,
            "InOrder in crates/hive/src/daemon/hub.rs"
        );
    }
    assert_eq!(kinds_of(&started), [""; 0]);
    let (drain, said) = drain_saying(&home, &started);
    drain.waited();
    assert_eq!(
        kinds_of(&started),
        [
            "session.started",
            "turn.started",
            "turn.ended",
            "turn.started",
            "turn.ended",
            "session.ended"
        ],
        "{}",
        said.taken()
    );
}

/// The keeper has room for one job alone, and the drain hands what waited all the same: each input that finds no room is handed
/// once more, and none behind it goes first.
#[test]
fn what_waited_goes_on_in_its_order_through_a_full_queue() {
    let away = "/work/shop";
    for round in 0..8 {
        let home = TestHome::new(&format!("drain-full-{round}")).expect("a home of the test");
        let adapter = Arc::new(ClaudeCode::observing());
        let started = started_reading_queued(&home, adapter, std::num::NonZeroUsize::MIN);
        let case = Case::with([away]);
        case.disk
            .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        for hook in hooks_of_one(1, away, 12) {
            let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
            assert_eq!(status, 200);
            case.is_at_rest();
        }
        assert_eq!(locked(&waits).waiting()[0].inputs, 26, "the premise");
        answers_again(&case, away);
        let (drain, said) = drain_saying(&home, &started);
        // A step may find no room for its first input, where the job before it is not over.
        for _ in 0..3 {
            drain.waited();
        }
        let mut expected = vec!["session.started"];
        expected.extend(
            [(); 12]
                .iter()
                .flat_map(|()| ["turn.started", "turn.ended"]),
        );
        expected.push("session.ended");
        assert_eq!(kinds_of(&started), expected, "{round}: {}", said.taken());
        assert_eq!(locked(&waits).waiting(), [], "{round}");
        drop(drain);
        stop(started).expect("it stops");
    }
}

/// An input that waited is refused for what it holds, as each time that it would be handed. It is set aside beside the hooks of the
/// spool that were, whole, and the person is told. What stands behind it goes on.
#[test]
fn an_input_that_is_refused_as_it_is_handed_is_set_aside() {
    let away = "/work/shop";
    let home = TestHome::new("drain-refused").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hooks = hooks_of_one(1, away, 1);
    let posts = |hook: &str| {
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        case.is_at_rest();
    };
    posts(&hooks[0]);
    let session = locked(&waits).waiting()[0].session;
    let behind = locked(&waits).behind(session).expect("one waits");
    let mut refused = [one_of(away), one_of(away)];
    refused[1].stamp.seed = [8; SEED_BYTES];
    for (one, body) in refused.iter_mut().zip(["no telemetry at all", "nor this"]) {
        one.said.kind = Kind::Telemetry("application/json".to_owned());
        one.body = body.as_bytes().to_vec();
        one.stamp.at = behind;
        one.said.order = Some(behind);
        let kept = locked(&waits).keep((HARNESS, session), one);
        assert_eq!(kept.expect("it is kept"), Kept::Waits);
    }
    hooks[1..].iter().for_each(|hook| posts(hook));
    answers_again(&case, away);
    let (drain, said) = drain_saying(&home, &started);
    drain.waited();
    let said = said.taken();
    assert_eq!(
        kinds_of(&started),
        [
            "session.started",
            "turn.started",
            "turn.ended",
            "session.ended"
        ],
        "Drain::goes_on in listen.rs: {said}"
    );
    assert_eq!(locked(&waits).waiting(), [], "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
    assert!(
        said.contains("2 inputs") && said.contains("unread"),
        "{said}"
    );
    let aside = home.folder().join("spool").join(HARNESS).join("unread");
    let files = || -> Vec<_> {
        let files = std::fs::read_dir(&aside).expect("they are set aside");
        files.map(|file| file.expect("it reads").path()).collect()
    };
    let stand = files();
    assert_eq!(stand.len(), 2, "{stand:?}");
    for one in &refused {
        let holds = |file: &PathBuf| {
            let bytes = std::fs::read(file).expect("it reads");
            bytes.windows(one.body.len()).any(|part| part == one.body)
        };
        assert!(stand.iter().any(holds), "each stands there as it came");
    }
    // The next pass of the spool leaves them where they are.
    drain.pass().expect("a pass of the drain");
    assert_eq!(files().len(), 2);
}

/// An input was set aside, and what stands behind it does not go on. That it was set aside is said all the same.
#[test]
fn what_was_set_aside_is_said_where_the_rest_waits_on() {
    let away = "/work/shop";
    let home = TestHome::new("drain-refused-first").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hook = &hooks_of_one(1, away, 1)[0];
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    case.is_at_rest();
    let of = locked(&waits).waiting().remove(0);
    let mut refused = one_of(away);
    refused.said.kind = Kind::Telemetry("application/json".to_owned());
    refused.body = b"no telemetry at all".to_vec();
    let kept = locked(&waits).keep((HARNESS, of.session), &refused);
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    let (drain, said) = drain_saying(&home, &started);
    let went = drain.goes_on(&waits, &of, EndsBy::Answered);
    assert!(went.is_err(), "the folder gives no answer");
    assert_eq!(locked(&waits).waiting()[0].inputs, 1, "the hook waits on");
    let said = said.taken();
    assert!(
        said.contains("1 inputs") && said.contains("unread"),
        "Drain::goes_on in listen.rs: {said}"
    );
}

/// The queue of the keeper has no room for an input, and may have some for the next one. That is not handed before it.
#[test]
fn nothing_is_handed_behind_an_input_that_found_no_room() {
    let inputs = [
        one_of("/work/shop"),
        one_of("/work/shop"),
        one_of("/work/shop"),
    ];
    let mut handed = 0;
    let served = until_no_room(&inputs, |_| {
        handed += 1;
        match handed {
            2 => Served::Whole(server::refuse(ErrorCode::NotFound)),
            _ => Served::Stop(server::refuse(ErrorCode::NotFound)),
        }
    });
    assert_eq!((served.len(), handed), (2, 2), "until_no_room in listen.rs");
}

/// A hook that waits already lies in the spool still, as behind a stop between the two, and the disk may not hold where it waits. It
/// stays there, whether a pass or the handing ahead of a request takes it, and holds up no hook of another session.
#[test]
fn what_the_disk_may_not_hold_where_it_waits_stays_in_the_spool() {
    let (away, here) = ("/work/shop", "/srv/till");
    let home = TestHome::new("drain-unsynced").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away, here]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let input = one_of(away);
    let kept = waits.keep((HARNESS, session()), &input);
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    goes_by(&started, &case, waits);
    let known = Reported::by_a_hook(Folder::new(here).expect("a folder"));
    case.picture.look_at(&known, WAIT);
    let folder = home.folder().join("spool").join(HARNESS).join("waits");
    let file = folder.join(format!("{}.log", session()));
    let aside = home.folder().join("aside");
    std::fs::rename(&file, &aside).expect("nobody holds it");
    std::fs::create_dir(&file).expect("a folder in its place");

    let body = String::from_utf8(input.body.clone()).expect("a text");
    spooled_at(&home, &input.stamp, &body);
    for (n, hook) in (1..).zip(&hooks_of_one(2, here, 1)) {
        spooled_at(&home, &stamp_at(n), hook);
    }
    let drain = drain_of(&home, &started);
    let spooled = || spool::waiting(home.folder()).expect("it lists").len();
    drain.pass().expect("a pass of the drain");
    assert_eq!(kinds_of(&started).len(), 4, "once_held in listen.rs");
    assert_eq!(spooled(), 1, "once_held in listen.rs");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let _entered = runtime.enter();
    let hands_ahead = || {
        let ahead = drain.ahead(&End::read(), &mut Deadline::after(WAIT));
        let ahead = ahead.expect("the spool holds one");
        assert_eq!((ahead.given.len(), ahead.cut), (1, false), "the premise");
        (ahead.settle)(vec![Ok(())]);
        spooled()
    };
    assert_eq!(hands_ahead(), 1, "Drain::ahead in listen.rs");
    std::fs::remove_dir(&file).expect("it is removed");
    std::fs::rename(&aside, &file).expect("it is back");
    assert_eq!(hands_ahead(), 0, "Drain::ahead in listen.rs");
}

/// What is kept of a session does not read now, and more of its hooks than one step takes lie in the spool. They stay there, and
/// those of another session behind them go on.
#[test]
fn a_file_that_does_not_read_holds_up_its_own_session_alone() {
    let (away, here) = ("/work/shop", "/srv/till");
    let home = TestHome::new("drain-unread-alone").expect("a home of the test");
    let begun = started(&home);
    let case = Case::with([away, here]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&begun, &case, waits);
    let first = hooks_of_one(1, away, 17);
    let (status, _) = asked(&begun, "POST", "/hooks/claude-code", first[0].as_bytes());
    assert_eq!(status, 200);
    let session = locked(&waits).waiting()[0].session;
    drop(waits);
    stop(begun).expect("it stops");

    let folder = home.folder().join("spool").join(HARNESS).join("waits");
    let (file, aside) = (
        folder.join(format!("{session}.log")),
        home.folder().join("aside"),
    );
    std::fs::rename(&file, &aside).expect("it is away");
    std::fs::create_dir(&file).expect("a folder in its place");
    let begun = started(&home);
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let waits = goes_by(&begun, &case, waits);
    let folder = Reported::by_a_hook(Folder::new(here).expect("a folder"));
    case.picture.look_at(&folder, WAIT);
    let other = hooks_of_one(2, here, 1);
    let left = first.len() - 1;
    let all = first[1..].iter().chain(&other);
    for (n, hook) in (1..).zip(all) {
        spooled_at(&home, &stamp_at(n), hook);
    }
    let drain = drain_of(&home, &begun);
    let spooled = || spool::waiting(home.folder()).expect("it lists").len();
    for _ in 0..2 {
        // Its error is that of the hooks that stay.
        let _ = drain.pass();
        case.is_at_rest();
    }
    let of_the_other = [
        "session.started",
        "turn.started",
        "turn.ended",
        "session.ended",
    ];
    assert_eq!(kinds_of(&begun), of_the_other, "Drain::kept in listen.rs");
    assert_eq!(spooled(), left, "Drain::kept in listen.rs");

    std::fs::remove_dir(&file).expect("it is removed");
    std::fs::rename(&aside, &file).expect("it is back");
    answers_again(&case, away);
    for _ in 0..4 {
        drain.pass().expect("a pass of the drain");
        case.is_at_rest();
    }
    assert_eq!(spooled(), 0);
    assert_eq!(locked(&waits).waiting(), []);
    assert_eq!(kinds_of(&begun).len(), of_the_other.len() + 2 * 17 + 2);
}

/// A folder of sessions that wait does not list, so any session may wait there. Nothing that is for the person alone is judged
/// meanwhile, as while hooks are left in the spool.
#[cfg(unix)]
#[test]
fn nobody_is_judged_while_a_folder_of_waiting_sessions_does_not_list() {
    let home = TestHome::new("drain-unlisted").expect("a home of the test");
    let started = started(&home);
    let (mut waits, _) = Waits::open(home.folder(), BOUNDS);
    let kept = waits.keep((HARNESS, session()), &one_of("/work/shop"));
    assert_eq!(kept.expect("it is kept"), Kept::Waits);
    let folder = home.folder().join("spool").join(HARNESS).join("waits");
    let aside = home.folder().join("aside");
    std::fs::rename(&folder, &aside).expect("it is away");
    std::os::unix::fs::symlink(&folder, &folder).expect("a link to itself");
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let case = Case::with(["/work/shop"]);
    case.disk
        .turns("/work/shop", Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let waits = goes_by(&started, &case, waits);
    let (drain, said) = drain_saying(&home, &started);
    let every = End::read();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let _entered = runtime.enter();
    let is_cut = || {
        let ahead = drain.ahead(&every, &mut Deadline::after(WAIT));
        ahead.is_some_and(|ahead| ahead.cut)
    };
    assert!(is_cut(), "Drain::knows_who_waits in listen.rs");
    assert!(is_cut(), "Drain::knows_who_waits in listen.rs");
    let said = said.taken();
    assert!(said.contains(&folder.display().to_string()), "{said}");
    std::fs::remove_file(&folder).expect("it is removed");
    std::fs::rename(&aside, &folder).expect("it is back");
    assert!(!is_cut(), "Drain::knows_who_waits in listen.rs");
    assert!(locked(&waits).holds(session()));
}

/// A served daemon files what waited as soon as the folder answers, and not at the next tick of its drain, which never comes here.
/// The two hooks of one firing, one with the key of the hooks and one of a shim, are taken once, also where the first of them
/// waited (`twins.rs`).
#[test]
fn a_served_daemon_files_a_session_at_once_when_its_folder_answers() {
    let away = "/work/shop";
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let bounds = super::Bounds {
        spool: NEVER,
        ..super::Bounds::DAEMON
    };
    let mut waits = None;
    let over = OverHttp::serving("waited-served", bounds, |started| {
        let (opened, _) = Waits::open(&started.home, BOUNDS);
        waits = Some(goes_by(started, &case, opened));
    });
    let waits = waits.expect("the daemon has them");
    let is_answered = |hook: &TcpStream| {
        let answer = rest_of(hook).expect("the hook is answered");
        assert!(
            answer.starts_with(b"HTTP/1.1 200"),
            "{}",
            String::from_utf8_lossy(&answer)
        );
        case.is_at_rest();
    };
    let of = |name: &str, more| hook_of_one(1, away, name, &more);
    let start = of("SessionStart", json!({"source": "startup"}));
    is_answered(&over.hook(&over.token, &start, ""));
    let made = of(
        "PostToolUse",
        json!({
            "prompt_id": "p1", "tool_name": "TaskCreate", "tool_use_id": "t1", "tool_input": {},
            "tool_response": {"task": {"id": "t1"}}, "duration_ms": 5,
        }),
    );
    is_answered(&over.hook(&over.key, &made, ""));
    assert_eq!(locked(&waits).waiting()[0].inputs, 2, "the premise");
    let created = || {
        let log = over.log().into_iter();
        log.filter(|(kind, ..)| kind == "task.created").count()
    };
    assert_eq!(created(), 0, "the premise");
    case.disk.turns(away, None);
    case.passes_by(AGAIN);
    let folder = Reported::by_a_hook(Folder::new(away).expect("a folder"));
    case.picture.look_at(&folder, WAIT);
    assert!(
        comes(|| created() == 1),
        "serve_within in listen.rs: {}",
        over.said.taken()
    );
    let stamp = format!("{STAMP}: {FIRED}.{}\r\n", "11".repeat(16));
    is_answered(&over.hook(&over.token, &made, &stamp));
    assert_eq!(created(), 1, "Hub::serve_waiting in hub.rs");
    stop_serving(over.stop, &over.served);
}

/// What the log does not take stays on the disk, and is there for the next daemon. The drain says why it goes on no further.
#[test]
fn what_the_log_does_not_take_stays_on_the_disk() {
    let away = "/work/shop";
    let home = TestHome::new("drain-not-taken").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hooks = hooks_of_one(1, away, 1);
    for hook in &hooks {
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        case.is_at_rest();
    }
    let (drain, said) = drain_saying(&home, &started);
    let of = locked(&waits).waiting().remove(0);
    let went = drain.goes_on(&waits, &of, EndsBy::Answered);
    assert!(
        went.is_err(),
        "the folder gives no answer: Drain::goes_on in listen.rs"
    );
    assert_eq!(
        locked(&waits).waiting()[0].inputs,
        hooks.len(),
        "{}",
        said.taken()
    );
    let (mut next, _) = Waits::open(home.folder(), BOUNDS);
    let inputs = next.next(of.session, 9, u64::MAX).expect("they read");
    assert_eq!(inputs.len(), hooks.len(), "Drain::goes_on in listen.rs");
    assert_eq!(kinds_of(&started), [""; 0]);
    answers_again(&case, away);
    drain.waited();
    assert_eq!(kinds_of(&started).len(), 4, "{}", said.taken());
}

mod orders;
