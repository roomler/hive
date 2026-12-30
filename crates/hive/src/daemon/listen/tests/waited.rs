//! What the drain does for the folders of the sessions (`Drain::waited`).

use std::collections::BTreeSet;
use std::sync::atomic::AtomicUsize;

use hive_core::event::Source;
use hive_core::event::workspace::Folder;
use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES, SessionId};
use hive_core::place::Spelling;
use hive_registry::file::{Disk as FilesOnDisk, Files};
use hive_store::ingest::Home;
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::{Disk, Resolve};
use serde_json::json;

use super::*;
use crate::daemon::defined::Watching;
use crate::daemon::hub::Checkouts;
use crate::daemon::listen::person_of;
use crate::daemon::picture::tests::{BROKEN, Case, Does};
use crate::daemon::picture::{
    AGAIN, LATELY, Looked, NotRead, Reported, Search, Searches, Unread, every_reason,
};
use crate::daemon::router::{NoPolicies, Policies};
use crate::daemon::served::{Handing, Through};
use crate::daemon::spool::Note;
use crate::daemon::stamp::{SEED_BYTES, Stamp};
use crate::daemon::waits::{BOUNDS, Bounds, Input, Kept, Kind, Said, Waits};

/// The checkouts of a node that has none. Those of the daemon are looked for on the disk of the machine, on which no folder of
/// a case is.
struct NoCheckout;

impl Checkouts for NoCheckout {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }
}

/// The checkouts of a node that has none, and what its files say, each once it is known.
struct Known {
    checkouts: AtomicBool,
    policies: AtomicBool,
}

fn or_not(is_known: &AtomicBool, at: &str) -> Result<(), Unread> {
    let is_known = is_known.load(Ordering::SeqCst);
    is_known
        .then_some(())
        .ok_or_else(|| Unread::waits(at.into(), false))
}

impl Checkouts for Known {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        _: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let known = or_not(&self.checkouts, folder.folder().as_str());
        known.map(|()| None).map_err(|unread| unread.not)
    }

    fn is_known(&self, folder: &Reported, _: Option<Timestamp>) -> Result<(), Unread> {
        or_not(&self.checkouts, folder.folder().as_str())
    }

    fn known_policies(&self) -> Result<Arc<dyn Policies>, NotRead> {
        let known = or_not(&self.policies, "/work");
        known.map(|()| self.policies()).map_err(|unread| unread.not)
    }
}

/// Has the daemon ask for checkouts that are known or not from the start. The policies are.
fn asks_for_checkouts(started: &Started, are_known: bool) -> Arc<Known> {
    let checkouts = Arc::new(Known {
        checkouts: AtomicBool::new(are_known),
        policies: AtomicBool::new(true),
    });
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.watch_checkouts(Arc::clone(&checkouts) as _);
    checkouts
}

fn session() -> SessionId {
    "019af463-8f9b-7007-8203-040506070809"
        .parse()
        .expect("an id")
}

/// Has the daemon go by the disk of `case`, and the sessions that wait in `waits`. It gives those as the hub holds them.
fn goes_by(started: &Started, case: &Case, waits: Waits) -> Arc<Mutex<Waits>> {
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    hub.go_by(&case.picture, waits);
    hub.watch_checkouts(Arc::new(NoCheckout));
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
/// read that folder yet, nor looked for its checkouts, so the line is left, and it is taken once a reader did both.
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
    let not = hands().expect_err("a job asked the disk itself for the checkouts");
    assert!(not.is_taken_later(), "{not}");
    assert_eq!(picture.look_all_over(&folder, WAIT), Looked::Now);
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
        // One that has no project is filed by no checkout, so it waits for none.
        if !has_its_folder {
            asks_for_checkouts(&started, false);
        }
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

/// The checkouts as the picture knows of their search, which asks for the folder alone and finds none.
struct BySearch(Picture);

impl Searches for BySearch {
    fn search(&self, of: &Search, files: &dyn Files, _: &dyn Resolve) {
        let _ = files.canonical(Path::new(of.folder().as_str()));
    }
}

impl Checkouts for BySearch {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let known = self.is_known(folder, since);
        known.map(|()| None).map_err(|unread| unread.not)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        let search = Search::of_a_session(folder);
        self.0.searched(&search, since).map(drop)
    }
}

/// The daemon read a folder while its link led to a drive. The drive goes, and a session begins there. What the folder said last
/// stands, as for a drive that hangs, and of its checkouts nobody knows, so the session waits. It waits for a day at most, and has
/// no project then: what the folder said last is from before it.
#[test]
fn a_session_in_a_folder_that_went_since_it_was_read_waits_for_a_day_at_most() {
    const HOUR: Duration = Duration::from_hours(1);
    const WHERE: &str = "Drain::waited in listen.rs, and what is placed in through.rs";
    let (link, kept) = ("/work/now", "/Volumes/Kept/shop");
    for does in [
        Does::GivesUp(io::ErrorKind::NotFound),
        Does::Errs(BROKEN[0]),
    ] {
        let home = TestHome::new("drain-went").expect("a home of the test");
        let started = started(&home);
        let case = Case::with([kept]);
        case.disk.leads(link, kept);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        case.picture
            .searches_by(Arc::new(BySearch(case.picture.clone())));
        (started.hub.lock().unwrap_or_else(PoisonError::into_inner))
            .watch_checkouts(Arc::new(BySearch(case.picture.clone())));
        let folder = Reported::by_a_hook(Folder::new(link).expect("a folder"));
        case.picture.look_all_over(&folder, WAIT);
        case.is_at_rest();
        let lies = || {
            let known = case.picture.reported(&folder).expect("it was read");
            known.given.resolved.expect("it leads there")
        };
        assert_eq!(lies().as_str(), kept, "the premise");

        case.disk.turns(kept, Some(does));
        case.passes_by(AGAIN);
        case.picture.look_all_over(&folder, WAIT);
        case.is_at_rest();
        assert_eq!(lies().as_str(), kept, "the premise: it stands");
        let hook = hook_of_one(1, link, "SessionStart", &json!({"source": "startup"}));
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        case.is_at_rest();
        let clock = SimulatedClock::new(locked(&waits).waiting()[0].since);
        let (mut drain, said) = drain_saying(&home, &started);
        drain.clock = Arc::new(clock.clone());
        for (long, is_over) in [(AGAIN, false), (23 * HOUR, false), (HOUR, true)] {
            case.passes_by(long);
            let millis = u64::try_from(long.as_millis()).expect("a small number");
            clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
            for _ in 0..3 {
                drain.pass().expect("a pass of the drain");
                case.is_at_rest();
            }
            let is_begun = !kinds_of(&started).is_empty();
            let waits_on = !locked(&waits).waiting().is_empty();
            assert_eq!(
                (is_begun, waits_on),
                (is_over, !is_over),
                "{does:?} {long:?}: {WHERE}"
            );
        }
        let events = events_of(&started);
        let is_named = events.iter().any(|event| event.to_string().contains(kept));
        assert!(
            !is_named,
            "it is filed by what stood there before: {does:?}: {WHERE}"
        );
        let said = said.taken();
        assert!(said.contains("without a project"), "{said}: {WHERE}");
        case.follows_for_the_search(link);
    }
}

/// The checkouts of a node of which nobody knows, each folder for its reason, until that is taken away.
struct Refuses(Mutex<BTreeMap<String, Unread>>);

impl Refuses {
    fn of<'a>(reasons: impl IntoIterator<Item = (&'a str, Unread)>) -> Self {
        let reasons = reasons.into_iter();
        let reasons = reasons.map(|(folder, unread)| (folder.to_owned(), unread));
        Self(Mutex::new(reasons.collect()))
    }
}

impl Checkouts for Refuses {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let known = self.is_known(folder, since);
        known.map(|()| None).map_err(|unread| unread.not)
    }

    fn is_known(&self, folder: &Reported, _: Option<Timestamp>) -> Result<(), Unread> {
        let unread = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let unread = unread.get(folder.folder().as_str()).cloned();
        unread.map_or(Ok(()), Err)
    }
}

/// A folder around that of the session, which declares a project.
struct Around(ProjectId);

impl Declarations for Around {
    fn declared(&self, _: NodeId, folder: &Spelling) -> Option<ProjectId> {
        Path::new(folder.text()).ends_with("work").then_some(self.0)
    }
}

/// The projects of the runs of the log.
fn projects_of(started: &Started) -> Vec<String> {
    let events = events_of(started).into_iter();
    let runs = events.filter(|event| event["kind"] == "run.started");
    runs.map(|run| {
        run["data"]["project"]
            .as_str()
            .expect("a project")
            .to_owned()
    })
    .collect()
}

/// Whatever the reasons are for which nobody knows where a session belongs, one after another, its wait has an end, and that goes by
/// the reason of now. Where a drive gives no answer that is the answer, however long it takes, since the project of a session never
/// changes. Each other reason ends with a day, and the session has no project then: that of a folder around it may be another one than
/// its own.
#[test]
fn each_reason_to_wait_has_an_end() {
    const HOUR: Duration = Duration::from_hours(1);
    const WHERE: &str =
        "Unread::ends in picture.rs, Drain::is_over in listen.rs, and declared_below in hub.rs";
    let reasons = every_reason(Path::new("/work/shop"));
    assert_eq!(
        reasons.len(),
        32,
        "each kind and none, silent and not, unheard and not"
    );
    let around = ProjectId::new(Timestamp::MIN, [0x44; RANDOM_BYTES]);
    let folders: Vec<String> = (0..reasons.len()).map(|n| format!("/work/{n}")).collect();
    let mut silent = BTreeSet::new();
    for (folder, (_, gives_no_answer)) in folders.iter().zip(&reasons) {
        silent.extend(gives_no_answer.then_some(folder.clone()));
    }
    // Each session waits for all of them, one after another, and in the end for its own. The steps between them are as long as each
    // number below 32, so over the 32 sessions each reason comes right behind each other one. The last step is `by`: it leads from
    // each of silent or not, and unheard or not, to each of them.
    for by in [1, 2, 3, 4] {
        let home = TestHome::new("drain-reasons").expect("a home of the test");
        let started = started(&home);
        let case = Case::with(folders.iter().map(String::as_str));
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        let of_all = |unread: &dyn Fn(usize) -> Unread| {
            let folders = folders.iter().enumerate();
            Refuses::of(folders.map(|(n, folder)| (folder.as_str(), unread(n))))
        };
        let of_step = |left: usize| {
            let on = by + left * (left + 1) / 2;
            of_all(&|n| reasons[(n + on) % reasons.len()].0.clone())
        };
        let checkouts = Arc::new(of_step(reasons.len() - 1));
        let turns = |next: Refuses| {
            let next = next.0.into_inner().expect("of nobody else");
            *(checkouts.0.lock()).unwrap_or_else(PoisonError::into_inner) = next;
        };
        {
            let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.watch_checkouts(Arc::clone(&checkouts) as _);
            hub.declare(Arc::new(Around(around)));
        }
        for (n, folder) in folders.iter().enumerate() {
            let hook = hook_of_one(n, folder, "SessionStart", &json!({"source": "startup"}));
            let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
            assert_eq!(status, 200);
        }
        let clock = SimulatedClock::new(locked(&waits).waiting()[0].since);
        let (mut drain, _said) = drain_saying(&home, &started);
        drain.clock = Arc::new(clock.clone());
        let waits_on = |long: Duration| {
            case.passes_by(long);
            let millis = u64::try_from(long.as_millis()).expect("a small number");
            clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
            for _ in 0..2 {
                drain.pass().expect("a pass of the drain");
                case.is_at_rest();
            }
            let waiting = locked(&waits).waiting().into_iter();
            let of = waiting.map(|one| one.folder.as_str().to_owned());
            of.collect::<BTreeSet<_>>()
        };
        let all: BTreeSet<_> = folders.iter().cloned().collect();
        for left in (0..reasons.len() - 1).rev() {
            turns(of_step(left));
            assert_eq!(waits_on(HOUR / 2), all, "{by}, {left}: {WHERE}");
        }
        turns(of_all(&|n| reasons[n].0.clone()));
        assert_eq!(waits_on(8 * HOUR), all, "{by}: {WHERE}");
        assert_eq!(waits_on(HOUR), silent, "{by}: {WHERE}");
        let of_around = || {
            let projects = projects_of(&started).into_iter();
            let (of_it, others): (Vec<_>, Vec<_>) =
                projects.partition(|project| *project == around.to_string());
            (of_it.len(), others.len())
        };
        let over = all.len() - silent.len();
        assert_eq!(
            of_around(),
            (0, over),
            "{by}: the folder around it may not be its own: {WHERE}"
        );
        assert_eq!(waits_on(72 * HOUR), silent, "{by}: {WHERE}");
        turns(Refuses::of([]));
        assert_eq!(waits_on(AGAIN), BTreeSet::new(), "{by}: {WHERE}");
        assert_eq!(
            of_around(),
            (silent.len(), over),
            "{by}: it is known that no checkout is between: {WHERE}"
        );
        let begins = kinds_of(&started);
        assert_eq!(begins, vec!["session.started"; all.len()], "{by}: {WHERE}");
    }
}

/// What a disk may do with the folder of a session, one after another: nothing is where its link leads, it is broken, the system gives
/// it up, or it says nothing at all. The wait goes by what the disk does now, and not by what it said before: a drive that gives no
/// answer is waited for as long as it does, and each other word ends the wait a day behind the first hook. It is so whether the
/// folder was read before or not. One that was read before its drive fell silent, with no other word between, is known, and its session
/// waits for nothing.
#[test]
fn a_wait_goes_by_what_the_disk_says_now() {
    const HOUR: Duration = Duration::from_hours(1);
    const WHERE: &str =
        "Unread::ends in picture.rs, Lasts::takes and State::is_unheard in picture/";
    let (link, kept) = ("/work/now", "/Volumes/Kept/shop");
    let gone = Does::GivesUp(io::ErrorKind::NotFound);
    let all = [
        (gone, true),
        (Does::Errs(BROKEN[0]), true),
        (Does::GivesUp(io::ErrorKind::TimedOut), false),
        (Does::Hangs, false),
    ];
    let both = all.map(|first| all.map(|then| (first, then)));
    let both = both.as_flattened().iter();
    let mixes = both.flat_map(|(first, then)| [true, false].map(|before| (*first, *then, before)));
    for ((first, is_told), (then, ends), was_read) in mixes {
        let told = format!("{first:?}, then {then:?}, read before: {was_read}: {WHERE}");
        let home = TestHome::new("drain-mixes").expect("a home of the test");
        let started = started(&home);
        let case = Case::with([kept]);
        case.disk.leads(link, kept);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        let by_search = || Arc::new(BySearch(case.picture.clone()));
        case.picture.searches_by(by_search());
        (started.hub.lock().unwrap_or_else(PoisonError::into_inner)).watch_checkouts(by_search());
        let folder = Reported::by_a_hook(Folder::new(link).expect("a folder"));
        if was_read {
            case.picture.look_all_over(&folder, WAIT);
            case.is_at_rest();
        }
        case.disk.turns(kept, Some(first));
        case.passes_by(AGAIN);
        case.picture.look_all_over(&folder, WAIT);
        case.has_told();
        let hook = hook_of_one(1, link, "SessionStart", &json!({"source": "startup"}));
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        let is_known = was_read && !is_told;
        assert_eq!(locked(&waits).waiting().is_empty(), is_known, "{told}");
        if is_known {
            case.follows_for_the_search(link);
            continue;
        }
        let clock = SimulatedClock::new(locked(&waits).waiting()[0].since);
        let (mut drain, _said) = drain_saying(&home, &started);
        drain.clock = Arc::new(clock.clone());
        let waits_on = |long: Duration| {
            for step in [long, AGAIN, AGAIN, AGAIN] {
                case.passes_by(step);
                let millis = u64::try_from(step.as_millis()).expect("a small number");
                clock.advance(hive_core::time::Duration::from_millis(millis).expect("a time"));
                drain.pass().expect("a pass of the drain");
                case.has_told();
            }
            !locked(&waits).waiting().is_empty()
        };
        assert!(waits_on(AGAIN), "{told}");
        assert!(waits_on(HOUR), "{told}");
        // What hung comes back at once, on its own thread.
        let turns = |next: Does| {
            case.disk.turns(kept, Some(next));
            if !matches!(next, Does::Hangs) {
                case.is_at_rest();
            }
        };
        turns(then);
        assert!(waits_on(21 * HOUR), "{told}");
        assert_eq!(waits_on(2 * HOUR), !ends, "{told}");
        if !ends {
            assert!(waits_on(48 * HOUR), "{told}");
            turns(gone);
            assert!(
                !waits_on(AGAIN),
                "it says once more that nothing is there: {told}"
            );
        }
        assert_eq!(kinds_of(&started), ["session.started"], "{told}");
        if was_read {
            let events = events_of(&started);
            let is_named = events.iter().any(|event| event.to_string().contains(kept));
            assert!(!is_named, "by what stood there before: {told}");
        }
        case.follows_for_the_search(link);
    }
}

/// A session that waits for a day at most loses none of its inputs for want of room, a hook and telemetry alike and whatever
/// the reason is, also where the folder answers and its checkouts are not known. One that waits for a drive that gives no
/// answer keeps its bound.
#[test]
fn a_session_loses_nothing_for_want_of_room_where_its_wait_ends_with_a_day() {
    let away = "/work/shop";
    for (unread, gives_no_answer) in every_reason(Path::new(away)) {
        let home = TestHome::new("drain-reasons-room").expect("a home of the test");
        let started = started(&home);
        let case = Case::with([away]);
        let no_room = Bounds {
            of_one: 1,
            of_all: 1,
        };
        let (waits, _) = Waits::open(home.folder(), no_room);
        let waits = goes_by(&started, &case, waits);
        (started.hub.lock().unwrap_or_else(PoisonError::into_inner))
            .watch_checkouts(Arc::new(Refuses::of([(away, unread.clone())])));
        let folder = Reported::by_a_hook(Folder::new(away.to_owned()).expect("a folder"));
        drop(case.picture.reported(&folder));
        case.is_at_rest();
        let hook = hook_of_one(1, away, "SessionStart", &json!({"source": "startup"}));
        let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200);
        let of: serde_json::Value = serde_json::from_str(&hook).expect("a hook");
        let of = of["session_id"].as_str().expect("a session");
        assert_eq!(tells(&started, &telemetry_of(of, "r-1").to_string()), 200);
        let waits = locked(&waits);
        let waiting = waits.waiting();
        assert_eq!(waiting.len(), 1, "{unread:?}: the premise");
        let lost = waits.lost(waiting[0].session);
        let what =
            "Folders::keeps_one and keeps_telemetry in crates/hive/src/daemon/hub/waiting.rs";
        assert_eq!(lost, 2 * u64::from(gives_no_answer), "{unread:?}: {what}");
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

/// The daemon stops where the log holds a part of what waited of a session, and the folder gives no answer to the next one, or it does
/// and nobody knows its checkouts. The rest goes to the log all the same: nothing of a session waits whose run is there. So it is
/// where the session went on to another folder, which gives no answer and of which the log holds nothing yet.
#[test]
fn what_waits_behind_a_part_in_the_log_goes_there_though_the_folder_is_away() {
    for (is_away, moves) in [(true, false), (false, false), (true, true), (false, true)] {
        goes_on_behind_a_part(is_away, moves);
    }
}

fn goes_on_behind_a_part(is_away: bool, moves: bool) {
    const WHERE: &str =
        "Drain::waited in crates/hive/src/daemon/listen.rs, waiting::goes_on in hub.rs";
    let (away, next_one) = ("/work/shop", "/srv/till");
    let gone = Some(Does::GivesUp(io::ErrorKind::TimedOut));
    let home = TestHome::new("drain-in-part").expect("a home of the test");
    let begins = |is_away: bool| {
        let started = started(&home);
        let case = Case::with([away, next_one]);
        if is_away {
            case.disk.turns(away, gone);
        }
        case.disk.turns(next_one, gone);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        if !is_away {
            asks_for_checkouts(&started, false);
        }
        (started, case, waits)
    };
    let posts = |(started, case, _): &(Started, Case, _), n: usize| {
        for (at, hook) in hooks_of_one(n, away, 3).into_iter().enumerate() {
            let hook = match moves && at >= 3 {
                true => hook.replace(away, next_one),
                false => hook,
            };
            let (status, _) = asked(started, "POST", "/hooks/claude-code", hook.as_bytes());
            assert_eq!(status, 200);
            case.is_at_rest();
        }
    };
    let ended = |started: &Started| {
        let kinds = kinds_of(started).into_iter();
        kinds.filter(|kind| kind == "session.ended").count()
    };
    let first = begins(true);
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

    let next = begins(is_away);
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

/// What waited is let go of its own file only once the store is synced through the job that took it: until then a loss of power
/// could take it from the log. Where that sync fails it waits on, and the next pass takes it.
#[test]
fn what_waited_leaves_its_file_only_once_the_store_is_synced() {
    const WHERE: &str = "Drain::steps in crates/hive/src/daemon/listen.rs";
    let away = "/work/shop";
    let home = TestHome::new("drain-waited-synced").expect("a home of the test");
    let mut held = None;
    let started = started_reading_kept(&home, Arc::new(ClaudeCode::observing()), |store| {
        let (log, running) = Log::start(store, QUEUE_OF_JOBS)?;
        let holding = Holding::over(log);
        held = Some(holding.clone());
        Ok((holding, running))
    });
    let holding = held.expect("the keeper of the test started");
    let case = Case::with([away]);
    case.disk
        .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let hook = &hooks_of_one(1, away, 0)[0];
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    let waits_on = || !locked(&waits).waiting().is_empty();
    assert!(waits_on(), "the premise");
    answers_again(&case, away);

    let drain = drain_of(&home, &started);
    for is_synced in [false, true] {
        let pass = {
            let drain = Arc::clone(&drain);
            thread::spawn(move || drain.pass())
        };
        assert!(
            comes(|| holding.waiting() == 1),
            "it waits for the sync: {WHERE}"
        );
        assert!(
            waits_on() && !pass.is_finished(),
            "it stays meanwhile: {WHERE}"
        );
        if is_synced {
            holding.sync();
        } else {
            holding.fail();
        }
        drop(pass.join().expect("the pass ends"));
        assert_eq!(waits_on(), !is_synced, "synced: {is_synced}: {WHERE}");
    }
    let kinds = kinds_of(&started);
    let began = kinds.iter().filter(|kind| *kind == "session.started");
    assert_eq!(began.count(), 1, "it is taken once: {kinds:?}");
    closed(started.running).expect("the store of the test closes");
}

/// The folder of a session answers, and nobody knows its checkouts. Each pass of the drain leaves it, and says nothing. Once they
/// are known the next one hands it on.
#[test]
fn what_waits_for_its_checkouts_goes_on_once_they_are_known() {
    let folder = "/work/shop";
    let home = TestHome::new("drain-waits-for-checkouts").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([folder]);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    let waits = goes_by(&started, &case, waits);
    let checkouts = asks_for_checkouts(&started, false);
    let hook = hook_of_one(1, folder, "SessionStart", &json!({"source": "startup"}));
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    let (drain, said) = drain_saying(&home, &started);
    let passes = || {
        for _ in 0..3 {
            case.is_at_rest();
            drain.pass().expect("a pass of the drain");
        }
        (kinds_of(&started).len(), said.taken())
    };
    assert_eq!(passes(), (0, String::new()), "nobody knows them");
    assert_eq!(locked(&waits).waiting().len(), 1);
    checkouts.checkouts.store(true, Ordering::SeqCst);
    let (kinds, _) = passes();
    assert!(kinds > 0, "they are known");
    assert_eq!(locked(&waits).waiting(), []);
}

/// The writer of shadow mode met files of which nobody knew. A pass of the drain asks for a pass of it once somebody does, and
/// none before.
#[test]
fn a_pass_of_the_drain_has_shadow_mode_decide_once_the_files_are_known() {
    let folder = "/work/shop";
    let home = TestHome::new("drain-wakes-shadow").expect("a home of the test");
    let started = started(&home);
    let case = Case::with([folder]);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    goes_by(&started, &case, waits);
    let checkouts = asks_for_checkouts(&started, true);
    checkouts.policies.store(false, Ordering::SeqCst);
    let hub = || started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    // The pass behind it is to decide of the session.
    let hook = hook_of_one(1, folder, "SessionStart", &json!({"source": "startup"}));
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200);
    let drain = drain_of(&home, &started);
    drain.pass().expect("a pass of the drain");
    assert!(!hub().shadow_due(), "nobody knows them yet");
    checkouts.policies.store(true, Ordering::SeqCst);
    drain.pass().expect("a pass of the drain");
    assert!(hub().shadow_due(), "they are known");
}

/// A call on the hub may run long. A pass of the drain that has nothing to hand does not wait for it.
#[test]
fn a_pass_with_nothing_to_hand_waits_for_no_call_on_the_hub() {
    let home = TestHome::new("drain-asks-no-hub").expect("a home of the test");
    let started = started(&home);
    let case = Case::with(["/work/shop"]);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    goes_by(&started, &case, waits);
    let drain = drain_of(&home, &started);
    let held = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let pass = thread::spawn(move || drain.pass().map(|passed| passed.taken));
    let is_over = comes(|| pass.is_finished());
    drop(held);
    assert!(is_over, "Drain::waited in crates/hive/src/daemon/listen.rs");
    assert!(matches!(pass.join(), Ok(Ok(0))));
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

/// A body of telemetry of one request of a session, by the names of both.
fn telemetry_of(of: &str, request: &str) -> serde_json::Value {
    let said = [
        ("event.name", "api_request"),
        ("session.id", of),
        ("request_id", request),
        ("query_source", "a side request"),
        ("model", "m-1"),
        ("input_tokens", "12"),
        ("output_tokens", "12"),
        ("cache_read_tokens", "0"),
        ("cache_creation_tokens", "0"),
        ("ttft_ms", "120"),
        ("duration_ms", "1200"),
        ("cost_usd_micros", "31"),
    ];
    let said = said.map(|(key, text)| json!({"key": key, "value": {"stringValue": text}}));
    json!({"resourceLogs": [{"scopeLogs": [{"logRecords": [
        {"timeUnixNano": "1893456000000000000", "attributes": said},
    ]}]}]})
}

/// The status of the answer to this body of telemetry.
fn tells(started: &Started, body: &str) -> u16 {
    let host = format!("127.0.0.1:{}", started.port);
    let bearer = format!("Bearer {}", started.token.as_str());
    let mut hub = started.hub.lock().unwrap_or_else(PoisonError::into_inner);
    let answer = hub.handle(&Request {
        method: "POST",
        path: "/telemetry/claude-code/v1/logs",
        query: "",
        headers: &[
            ("Host", &host),
            ("Authorization", &bearer),
            ("Content-Type", "application/json"),
        ],
        body: body.as_bytes(),
    });
    answer.status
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

/// The checkouts of a node that are known to whoever says when the session began, by the clock of now: where nobody does, an
/// answer from before the session would count as well (`Picture::searched`). It counts the questions that do not say it.
struct KnownSince(Picture, AtomicUsize);

impl KnownSince {
    fn or_not(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        let says = since.is_some_and(|since| since <= self.0.now());
        self.1.fetch_add(usize::from(!says), Ordering::SeqCst);
        or_not(&AtomicBool::new(says), folder.folder().as_str())
    }
}

impl Checkouts for KnownSince {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let known = self.or_not(folder, since);
        known.map(|()| None).map_err(|unread| unread.not)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        self.or_not(folder, since)
    }

    fn known_policies(&self) -> Result<Arc<dyn Policies>, NotRead> {
        Ok(self.policies())
    }
}

/// The clock is set back behind the stamp of a session, so the stamp is from after now and says nothing of when it began. The look
/// at its folder says it, whether its hook comes out of the spool or waited for the folder: no answer from before that counts.
#[test]
fn a_session_begins_by_the_clock_of_now_though_its_stamp_is_from_after_it() {
    const WHERE: &str =
        "Drain::hand, Drain::waited and Drain::steps in crates/hive/src/daemon/listen.rs";
    let away = "/work/shop";
    for waits_first in [false, true] {
        let home = TestHome::new("drain-set-back").expect("a home of the test");
        let started = started(&home);
        let case = Case::with([away]);
        let (waits, _) = Waits::open(home.folder(), BOUNDS);
        let waits = goes_by(&started, &case, waits);
        let checkouts = Arc::new(KnownSince(case.picture.clone(), AtomicUsize::new(0)));
        (started.hub.lock().unwrap_or_else(PoisonError::into_inner))
            .watch_checkouts(Arc::clone(&checkouts) as _);
        let drain = drain_of(&home, &started);
        assert!(stamp_at(1).at > case.picture.now(), "the premise");
        if waits_first {
            case.disk
                .turns(away, Some(Does::GivesUp(io::ErrorKind::TimedOut)));
        }
        let hook = hook_of_one(1, away, "SessionStart", &json!({"source": "startup"}));
        spooled_at(&home, &stamp_at(1), &hook);
        drain.pass().expect("a pass of the drain");
        case.is_at_rest();
        let waiting = locked(&waits).waiting().len();
        assert_eq!(waiting, usize::from(waits_first), "{WHERE}");
        if waits_first {
            answers_again(&case, away);
            drain.pass().expect("a pass of the drain");
        }
        assert_eq!(locked(&waits).waiting(), [], "{WHERE}");
        assert_eq!(kinds_of(&started), ["session.started"], "{WHERE}");
        let not_said = checkouts.1.load(Ordering::SeqCst);
        assert_eq!(not_said, 0, "waits first: {waits_first}: {WHERE}");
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
/// stays there, whether a pass or the handing ahead of a request takes it, and holds up no hook of another session. One that is
/// handed beside it, which the disk does hold where it waits, goes.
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
    let hands_ahead = |hooks: usize| -> Vec<Stamp> {
        let ahead = drain.ahead(&End::read(), &mut Deadline::after(WAIT));
        let ahead = ahead.expect("the spool holds one");
        assert_eq!(
            (ahead.given.len(), ahead.cut),
            (hooks, false),
            "the premise"
        );
        (ahead.settle)((0..hooks).map(|_| Ok(())).collect());
        let left = spool::waiting(home.folder()).expect("it lists");
        left.iter().map(|hook| hook.stamp).collect()
    };
    // The one goes and the other stays, whichever of the two was handed first.
    for beside in [
        stamp_at(9),
        Stamp {
            at: "2026-02-01T09:00:00.000Z".parse().expect("a time"),
            seed: [9; SEED_BYTES],
        },
    ] {
        spooled_at(&home, &beside, &hooks_of_one(3, away, 0)[0]);
        assert_eq!(
            hands_ahead(2),
            [input.stamp],
            "Drain::ahead in listen.rs, Handed::stamps in spool.rs"
        );
    }
    std::fs::remove_dir(&file).expect("it is removed");
    std::fs::rename(&aside, &file).expect("it is back");
    assert_eq!(hands_ahead(1), [], "Drain::ahead in listen.rs");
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
