//! What two hubs over one node write of the same sessions: one asks the disk, and the other goes by the picture. The measure is
//! the log of the first.

use hive_core::event::Source;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::*;
use crate::daemon::diagnostics::Queue;
use crate::daemon::hub::testing::{Hubbed, PORT, hub_with};
use crate::daemon::hub::{Hub, InOrder, Request, Served};
use crate::daemon::quiet::Look;
use crate::daemon::ruled::Since;
use crate::daemon::served::Handing;
use crate::daemon::stamp::{SEED_BYTES, STAMP, Stamp as OfAHook};
use crate::daemon::through::Doors;
use crate::daemon::waits::{BOUNDS, Waits};

const HARNESS: &str = "claude-code";
const OWN: &str = "7b1c2d3e-0000-4000-8000-000000000001";
const OTHER: &str = "8c1c2d3e-0000-4000-8000-000000000002";

/// A daemon over the node of a case.
struct Daemon {
    hub: Hubbed,
    case: Case,
    /// Its folder goes with it.
    _home: Home,
    /// What reads each hook before anybody takes the hub, as one does for as long as a daemon serves.
    doors: Doors,
    said: Queue,
    posted: u8,
    /// Whether its shims put a stamp on each hook.
    is_stamped: bool,
    /// How far the clock was set back between the stamp of a hook and the look at its folder.
    set_back: Duration,
}

impl Daemon {
    /// One that asks the disk, as a daemon did before there was a picture.
    fn by_the_disk(node: Node) -> Self {
        Self::new(node, true)
    }

    fn by_the_picture(node: Node) -> Self {
        Self::new(node, false)
    }

    fn new(node: Node, is_by_the_disk: bool) -> Self {
        let home = Home::new("below").expect("a home");
        let mut own = ids();
        let mut hub = hub_with(3, |parts, _| {
            own.node = parts.installation.node;
            Hub::new(parts)
        });
        let case = Case::of(node, own);
        let said = hub.hub.own_queue();
        hub.hub.resolve_on(Arc::clone(&case.node) as _);
        if is_by_the_disk {
            hub.hub.watch_checkouts(Arc::clone(&case.by_disk));
        } else {
            hub.hub.watch_checkouts(Arc::clone(&case.by_picture));
            let (waits, lines) = Waits::open(home.folder(), BOUNDS);
            assert_eq!(lines, [""; 0]);
            hub.hub.go_by(&case.picture, waits);
        }
        let doors = hub.hub.doors();
        Self {
            hub,
            case,
            _home: home,
            doors,
            said,
            posted: 0,
            is_stamped: true,
            set_back: Duration::ZERO,
        }
    }

    /// Posts a hook as its shim does: its folder is looked at before anybody takes the hub.
    fn posts(&mut self, hook: &Value) {
        self.posts_to("hooks", hook);
    }

    /// The same to `door`, that of the hooks or of the status line.
    fn posts_to(&mut self, door: &str, hook: &Value) {
        self.posted += 1;
        let set_back = u64::try_from(self.set_back.as_millis()).expect("a time");
        let set_back = hive_core::time::Duration::from_millis(set_back).expect("a time");
        let stamp = OfAHook {
            at: (self.case.later().checked_add(set_back)).expect("a time"),
            seed: [self.posted; SEED_BYTES],
        };
        let body = hook.to_string();
        let came = self.doors.looks(body.as_bytes());
        let reading = self.doors.read_posted(HARNESS, body.as_bytes()).since(came);
        let (host, stamp) = (format!("127.0.0.1:{PORT}"), stamp.text());
        let mut headers = vec![
            ("Host", host.as_str()),
            ("Authorization", self.hub.token.as_str()),
        ];
        if self.is_stamped {
            headers.push((STAMP, stamp.as_str()));
        }
        let request = Request {
            method: "POST",
            path: &format!("/{door}/{HARNESS}"),
            query: "",
            headers: &headers,
            body: body.as_bytes(),
        };
        let since = Since {
            at: self.case.clock.now(),
            most: Duration::from_secs(30),
        };
        let hub = &mut self.hub.hub;
        let answer = match hub.serve_since(&request, since, Some(&reading)) {
            Served::Waits(waiting) => hub.answer_kept(waiting.kept_now()),
            Served::Whole(answer) => answer,
            _ => panic!("{door}: it is no answer of the log: {RULES}"),
        };
        assert!(answer.status < 300, "{door}: {}: {RULES}", answer.status);
    }

    /// Hands the lines of a transcript as the importer does, and says whether they were taken.
    fn imports(&mut self, session: &str, path: &str) -> bool {
        self.imports_since(session, path, self.case.clock.now())
    }

    /// The same of a session that began at `since`.
    fn imports_since(&mut self, session: &str, path: &str, since: Timestamp) -> bool {
        let at = since.to_string();
        let line = json!({
            "type": "user", "uuid": session.replace("0000-4", "0001-4"), "parentUuid": null,
            "sessionId": session, "cwd": path, "version": "2.1.0", "isSidechain": false,
            "timestamp": at, "promptId": "p-1",
            "message": {"role": "user", "content": "count the pears"},
        });
        let handing = Handing {
            harness: HARNESS.to_owned(),
            source: Source::TranscriptImport,
            bytes: format!("{line}\n").into_bytes(),
            file: Some(folder("/home/dev/.claude/projects/a")),
            resume: None,
            adding: Box::new(|_| Ok(Vec::new())),
        };
        let reading = self.hub.hub.doors().read(&handing.bytes);
        let (waiting, _) = self.hub.hub.hand(handing, reading).expect("it is taken");
        match self.hub.hub.written(waiting.kept_now()) {
            Ok(()) => true,
            Err(not) if not.is_taken_later() => false,
            Err(not) => panic!("{not}: {RULES}"),
        }
    }

    /// Does what a pass of the drain does, and gives how many inputs that waited went to the log.
    fn passes(&mut self) -> usize {
        let leaving = self.hub.hub.leaving().expect("the hub has a picture");
        leaving.asks_again();
        let waits = self.hub.hub.waits().expect("the sessions that wait");
        let waiting = lock(&waits).waiting();
        let mut went = 0;
        for one in waiting {
            let folder = Reported::by_a_hook(one.folder.clone());
            let picture = &self.case.picture;
            if picture.reported_since(&folder, Some(one.since)).is_err() {
                picture.look_all_over(&folder, crate::daemon::picture::WITHIN);
            }
            let known = picture.reported_since(&folder, Some(one.since));
            if known.is_err() || leaving.is_known(&folder, one.since).is_err() {
                continue;
            }
            while lock(&waits).holds(one.session) {
                let step = lock(&waits)
                    .next(one.session, 2, u64::MAX)
                    .expect("it reads");
                let in_order = InOrder::new(false);
                for input in &step {
                    let of = (one.harness.as_str(), one.session);
                    let served = self.hub.hub.serve_waiting(of, input, None, &in_order);
                    let Served::Waits(waiting) = served else {
                        panic!("it is no answer of the log: {RULES}");
                    };
                    let answer = self.hub.hub.answer_kept(waiting.kept_now());
                    assert_eq!(answer.status, 200, "{RULES}");
                }
                let stamps: Vec<_> = step.iter().map(|input| input.stamp).collect();
                lock(&waits)
                    .went(one.session, &stamps)
                    .expect("it is let go");
                went += step.len();
            }
        }
        went
    }

    /// The disk answers from now on, and the drain passes until nothing waits.
    fn is_back(&mut self) {
        self.case.node.turns(None);
        is_at_rest(&self.case.picture);
        self.case.passes_by(AGAIN + Duration::from_secs(1));
        for _ in 0..5 {
            self.passes();
            is_at_rest(&self.case.picture);
            if self.waits() == 0 {
                return;
            }
        }
        panic!("{} inputs wait still: {RULES}", self.waits());
    }

    /// How many inputs wait.
    fn waits(&self) -> usize {
        let waits = self.hub.hub.waits().expect("the sessions that wait");
        let waiting = lock(&waits).waiting();
        waiting.iter().map(|one| one.inputs).sum()
    }

    /// The texts of the log, in an order that says nothing of when each came.
    fn log(&self) -> Vec<String> {
        let mut texts = self.hub.texts();
        texts.sort();
        texts
    }

    /// The project of a session of the log.
    fn project(&self, session: &str) -> Option<String> {
        let texts = self.hub.texts();
        let events = texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("an event"));
        let events: Vec<Value> = events.collect();
        let of = |kind: &str, is: &dyn Fn(&Value) -> bool| {
            let is_it = |event: &&Value| event["kind"] == kind && is(event);
            events.iter().find(is_it)
        };
        let run = of("session.started", &|event| {
            event["data"]["harness_id"] == session
        })?;
        let opened = of("run.started", &|event| event["run"] == run["run"]);
        let project = opened.expect("its run")["data"]["project"].as_str();
        Some(project.expect("an id").to_owned())
    }
}

/// The drive `/w` hangs from now on.
fn hangs() -> Turn {
    Turn {
        after: 0,
        most: None,
        folders: vec!["/w".into()],
        does: Does::Hangs,
    }
}

/// The hooks of a short session in `path`.
fn hooks(session: &str, path: &str) -> [Value; 3] {
    let of = |name: &str, more: (&str, &str)| {
        json!({
            "session_id": session,
            "transcript_path": format!("/home/dev/.claude/projects/a/{session}.jsonl"),
            "cwd": path, "hook_event_name": name, more.0: more.1,
        })
    };
    [
        of("SessionStart", ("source", "startup")),
        of("UserPromptSubmit", ("prompt", "count the pears")),
        of("SessionEnd", ("reason", "other")),
    ]
}

/// The log of a session in a checkout and of another beside it, by the disk.
fn as_ever() -> Vec<String> {
    let mut ever = Daemon::by_the_disk(shop());
    posts_both(&mut ever, |_, _| ());
    ever.log()
}

/// Posts the hooks of both sessions, one after the other, and says each time how many were posted.
fn posts_both(daemon: &mut Daemon, mut then: impl FnMut(&mut Daemon, usize)) {
    let both = hooks(OWN, TREE).into_iter().zip(hooks(OTHER, LAB));
    for (n, (own, other)) in (1..).zip(both) {
        daemon.posts(&own);
        daemon.posts(&other);
        then(daemon, n);
    }
}

/// The disk hangs at any question for a checkout, or gives up. The session there waits as a whole, or is in the log as by the
/// disk, and the one beside it is in the log at once. In the end the log is that of a disk that answered.
#[test]
fn a_session_waits_for_its_checkout_and_no_other_does() {
    let expected = as_ever();
    for does in [Does::Hangs, Does::Fails(io::ErrorKind::TimedOut)] {
        let mut waited = 0;
        for after in 0.. {
            let told = format!("{does:?} after {after} questions");
            let mut daemon = Daemon::by_the_picture(shop());
            daemon.case.node.turns(Some(Turn {
                after,
                most: None,
                folders: vec!["/w".into()],
                does,
            }));
            posts_both(&mut daemon, |daemon, n| {
                let own = daemon.waits();
                assert!(own == 0 || own == n, "{told}: {own} of {n} wait: {RULES}");
                assert!(
                    daemon.project(OTHER).is_some(),
                    "{told}: another waits: {RULES}"
                );
            });
            waited += usize::from(daemon.waits() > 0);
            let is_over = {
                let turn = lock(&daemon.case.node.turn);
                turn.as_ref().is_some_and(|turn| turn.after > 0)
            };
            daemon.is_back();
            assert_eq!(daemon.log(), expected, "{told}: {RULES}");
            if is_over {
                break;
            }
        }
        assert!(waited > 30, "{does:?}: {waited}: {RULES}");
    }
}

/// A repository is cloned, and a session begins there at once, where a moment before a look found nothing. It is filed by its
/// project, as by the disk, by the first hook as by the first line of its transcript, and also where the clock was set back since the
/// stamp of the hook.
#[test]
fn a_session_is_filed_by_a_checkout_that_was_made_a_moment_before() {
    let by_a_second = Duration::from_secs(1);
    for (is_a_transcript, set_back) in [
        (false, Duration::ZERO),
        (false, by_a_second),
        (true, Duration::ZERO),
    ] {
        let mut projects = Vec::new();
        for is_by_the_disk in [true, false] {
            let node = shop();
            node.writes("/w/new/a", "a");
            let mut daemon = Daemon::new(node, is_by_the_disk);
            // Another session began in the folder before, so all of it is known.
            daemon.posts(&hooks(OTHER, "/w/new")[0]);
            daemon.case.node.declares("/w/new", 1, None, &[]);
            daemon.case.later();
            daemon.set_back = set_back;
            if is_a_transcript {
                for _ in 0..5 {
                    if daemon.imports(OWN, "/w/new") {
                        break;
                    }
                    is_at_rest(&daemon.case.picture);
                }
            } else {
                daemon.posts(&hooks(OWN, "/w/new")[0]);
            }
            let both = [OTHER, OWN].map(|session| daemon.project(session));
            assert_ne!(
                both[0], both[1],
                "{is_a_transcript}, {is_by_the_disk}, {set_back:?}: {RULES}"
            );
            projects.push(both);
        }
        let told = format!("{is_a_transcript}, {set_back:?}: {RULES}");
        assert_eq!(projects[0], projects[1], "{told}");
        assert_eq!(projects[0][1], Some(id(1).to_string()), "{told}");
    }
}

/// The folder itself was not there a moment before, as before a clone. A session in a transcript is placed by its text where
/// nothing is, and keeps that for good, so what was read before it began says nothing of it.
#[test]
fn a_session_of_a_transcript_is_filed_by_a_folder_that_was_made_a_moment_before() {
    let takes = |daemon: &mut Daemon, session: &str| {
        for _ in 0..5 {
            if daemon.imports(session, "/w/new") {
                return;
            }
            is_at_rest(&daemon.case.picture);
        }
        panic!("it is never taken: {RULES}");
    };
    let mut projects = Vec::new();
    for is_by_the_disk in [true, false] {
        let mut daemon = Daemon::new(shop(), is_by_the_disk);
        takes(&mut daemon, OTHER);
        daemon.case.node.declares("/w/new", 1, None, &[]);
        daemon.case.later();
        takes(&mut daemon, OWN);
        projects.push([OTHER, OWN].map(|session| daemon.project(session)));
    }
    assert_eq!(projects[0], projects[1], "{RULES}");
    assert_eq!(projects[0][1], Some(id(1).to_string()), "{RULES}");
    assert_ne!(projects[0][0], projects[0][1], "{RULES}");
}

/// The importer comes to a transcript that rests once in more than a minute, and what is known of its checkouts is too old
/// after one. So each pass of the drain in between has them read, and the next look files it.
#[test]
fn a_transcript_that_rests_is_filed_by_the_next_look() {
    let mut daemon = Daemon::by_the_picture(shop());
    let since = daemon.case.clock.now();
    assert!(
        !daemon.imports_since(OWN, TREE, since),
        "nobody read it yet: {RULES}"
    );
    for _ in 0..3 {
        is_at_rest(&daemon.case.picture);
        daemon.case.passes_by(LATELY / 2);
        daemon.passes();
    }
    is_at_rest(&daemon.case.picture);
    assert!(daemon.imports_since(OWN, TREE, since), "{RULES}");
    assert_eq!(daemon.project(OWN), Some(id(2).to_string()), "{RULES}");
}

/// The importer waits a moment for the disk after a look that left a transcript. It hears of the checkouts too, which are looked for
/// only once the folder is known, also where another session met them before this one began. So the look that follows takes it.
#[test]
fn a_transcript_is_taken_as_soon_as_its_checkouts_are_known() {
    for is_met_before in [false, true] {
        let mut daemon = Daemon::by_the_picture(shop());
        while is_met_before && !daemon.imports(OTHER, TREE) {
            is_at_rest(&daemon.case.picture);
        }
        let since = daemon.case.later();
        let told = format!("{is_met_before}: {RULES}");
        assert!(!daemon.imports_since(OWN, TREE, since), "{told}");
        daemon.hub.hub.looked(Look {
            harness: HARNESS.to_owned(),
            grown: Default::default(),
            found: Default::default(),
            left: Default::default(),
            began: since,
            ended: since,
            whole: true,
            is_cut: false,
            records: Default::default(),
        });
        let leaving = daemon.hub.hub.leaving().expect("the hub has a picture");
        assert!(leaving.takes_soon(Duration::from_secs(30)), "{told}");
        assert!(daemon.imports_since(OWN, TREE, since), "{told}");
    }
}

/// The checkouts by the picture, where each reading ends between the ask for its answer and the look at what may still come of it.
struct InBetween {
    by: Arc<dyn Checkouts>,
    picture: Picture,
}

impl Checkouts for InBetween {
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        self.by.below(folder)
    }

    fn policies(&self) -> Arc<dyn Policies> {
        self.by.policies()
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        self.by.known_below(folder, since)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        self.by.is_known(folder, since).map_err(|unread| {
            is_at_rest(&self.picture);
            // Nothing is read any more, so the picture says of it that no answer may come.
            Unread::waits(unread.not.at, false)
        })
    }
}

/// A reading of the checkouts ends just as the importer looks at what may still come. It does not give up for that: it asks once
/// more, and takes the transcript at once.
#[test]
fn an_answer_that_comes_while_the_importer_asks_is_not_missed() {
    let mut daemon = Daemon::by_the_picture(shop());
    let in_between = InBetween {
        by: Arc::clone(&daemon.case.by_picture),
        picture: daemon.case.picture.clone(),
    };
    daemon.hub.hub.watch_checkouts(Arc::new(in_between));
    let since = daemon.case.later();
    assert!(!daemon.imports_since(OWN, TREE, since), "{RULES}");
    let leaving = daemon.hub.hub.leaving().expect("the hub has a picture");
    assert!(leaving.takes_soon(Duration::from_secs(30)), "{RULES}");
    assert!(daemon.imports_since(OWN, TREE, since), "{RULES}");
}

/// The drive of a folder hangs as a session begins there. What was read before another one says nothing of its checkout, which may
/// have been made in between, so it waits. It is so too where no stamp says when its session began, and where that says a time from
/// after now, since the clock was set back.
#[test]
fn a_session_on_a_drive_that_hangs_is_not_filed_by_what_another_one_met() {
    let mut projects = Vec::new();
    let (none, by_a_second) = (Duration::ZERO, Duration::from_secs(1));
    for (is_by_the_disk, is_stamped, set_back) in [
        (true, true, none),
        (false, true, none),
        (false, false, none),
        (false, true, by_a_second),
    ] {
        let node = shop();
        node.writes("/w/new/a", "a");
        let mut daemon = Daemon::new(node, is_by_the_disk);
        daemon.is_stamped = is_stamped;
        daemon.posts(&hooks(OTHER, "/w/new")[0]);
        daemon.set_back = set_back;
        daemon.case.node.declares("/w/new", 1, None, &[]);
        if !is_by_the_disk {
            daemon.case.node.turns(Some(hangs()));
            daemon.posts(&hooks(OWN, "/w/new")[0]);
            assert_eq!((daemon.waits(), daemon.project(OWN)), (1, None), "{RULES}");
            daemon.is_back();
        } else {
            daemon.posts(&hooks(OWN, "/w/new")[0]);
        }
        projects.push([OTHER, OWN].map(|session| daemon.project(session)));
    }
    assert!(projects.iter().all(|one| *one == projects[0]), "{RULES}");
    assert_eq!(projects[0][1], Some(id(1).to_string()), "{RULES}");
}

/// Nobody waits for a session of which only a transcript tells, so where the system gives up on the way to its checkouts it is
/// filed at once, as by the disk, to which that is an error as each other one.
#[test]
fn a_session_of_a_transcript_is_filed_where_the_system_gives_up() {
    for away in [
        "/w",
        "/w/shop",
        "/w/tree/.git",
        "/w/tree/api/.hive",
        "/v/kept",
    ] {
        let projects = [true, false].map(|is_by_the_disk| {
            let mut daemon = Daemon::new(shop(), is_by_the_disk);
            daemon.case.node.turns(Some(Turn {
                folders: vec![away.into()],
                does: Does::Fails(io::ErrorKind::TimedOut),
                ..hangs()
            }));
            for _ in 0..5 {
                if daemon.imports(OWN, TREE) {
                    break;
                }
                is_at_rest(&daemon.case.picture);
            }
            daemon.project(OWN)
        });
        assert!(projects[0].is_some(), "{away}: {RULES}");
        assert_eq!(projects[0], projects[1], "{away}: {RULES}");
    }
}

/// A session begins in a checkout that was gone with its folder and is back. It waits for the scan that reads the files, and is
/// told of as each other one that waits, by itself and in the count. What is behind it goes on.
#[test]
fn a_session_that_waits_for_the_scan_is_told_as_one_that_waits() {
    let mut daemon = Daemon::by_the_picture(shop());
    daemon.posts(&hooks(OTHER, "/w/tree")[0]);
    daemon.case.node.removes("/w/tree");
    daemon.case.scan();
    daemon.case.node.worktree("/w/shop", "/w/tree");
    daemon.case.node.declares("/w/tree", 4, None, &[]);
    is_at_rest(&daemon.case.picture);
    daemon.case.passes_by(LATELY + Duration::from_secs(1));
    let _ = daemon.said.taken();
    daemon.posts(&hooks(OWN, "/w/tree")[0]);
    let waiting = lock(&daemon.hub.hub.waits().expect("it has them")).waiting();
    let told: Vec<_> = waiting
        .iter()
        .map(|one| (one.folder.as_str(), one.inputs))
        .collect();
    assert_eq!(told, [("/w/tree", 1)], "{RULES}");
    let said = daemon.said.taken();
    assert!(
        said.contains("nobody knows yet which checkout"),
        "{said}: {RULES}"
    );
    let runs = daemon.hub.hub.unfiled_sessions().expect("the log is read");
    assert_eq!(runs.len(), 1, "{runs:?}: {RULES}");
    // Another one is not held up, and no pass of the drain helps the first before the scan.
    daemon.posts(&hooks("9d1c2d3e-0000-4000-8000-000000000003", LAB)[0]);
    assert_eq!((daemon.passes(), daemon.waits()), (0, 1), "{RULES}");
    daemon.case.scan();
    assert_eq!((daemon.passes(), daemon.waits()), (1, 0), "{RULES}");
    assert_eq!(daemon.project(OWN), Some(id(4).to_string()), "{RULES}");
}

/// The first input of a session may open no run: a status line that comes before the first hook, or a hook of which no event is
/// made. The session begins still as the next one comes, at once or after some minutes, and waits for nothing.
#[test]
fn a_session_whose_first_input_opened_no_run_waits_for_nothing() {
    let line =
        json!({"profile": null, "status": {"session_id": OWN, "cwd": TREE, "version": "2.1.300"}});
    let mut nothing = hooks(OWN, TREE)[0].clone();
    nothing["hook_event_name"] = json!("SomethingNew");
    for (door, first) in [("statusline", line), ("hooks", nothing)] {
        for after in [Duration::ZERO, 2 * LATELY] {
            let told = format!("{door}, {after:?}: {RULES}");
            let mut daemon = Daemon::by_the_picture(shop());
            daemon.posts_to(door, &first);
            assert_eq!((daemon.waits(), daemon.project(OWN)), (0, None), "{told}");
            // A reading that is under way as the clock moves would have hung for as long.
            is_at_rest(&daemon.case.picture);
            daemon.case.passes_by(after);
            for hook in hooks(OWN, TREE) {
                daemon.posts(&hook);
                assert_eq!(daemon.waits(), 0, "{told}");
            }
            assert_eq!(daemon.project(OWN), Some(id(2).to_string()), "{told}");
        }
    }
}

/// A session that the log holds goes on, whatever becomes of the drive of its checkout, and so does what it starts. Its hooks
/// ask no disk for its checkouts any more, as only the first one does.
#[test]
fn a_session_that_was_filed_waits_for_no_checkout() {
    let mut daemon = Daemon::by_the_picture(shop());
    let [starts, asks, ends] = hooks(OWN, TREE);
    let line =
        json!({"profile": null, "status": {"session_id": OWN, "cwd": TREE, "version": "2.1.300"}});
    let looks = |daemon: &mut Daemon, (door, hook): (&str, &Value)| {
        lock(&daemon.case.node.asked).clear();
        daemon.posts_to(door, hook);
        is_at_rest(&daemon.case.picture);
        let asked = lock(&daemon.case.node.asked);
        asked
            .iter()
            .any(|path| path.ends_with(".hive/project.toml"))
    };
    assert!(looks(&mut daemon, ("hooks", &starts)), "{RULES}");
    assert_eq!(daemon.project(OWN), Some(id(2).to_string()), "{RULES}");
    daemon.case.passes_by(2 * LATELY);
    assert!(!looks(&mut daemon, ("hooks", &asks)), "{RULES}");
    assert!(!looks(&mut daemon, ("statusline", &line)), "{RULES}");
    daemon.case.node.turns(Some(hangs()));
    daemon.case.passes_by(2 * LATELY);
    daemon.posts(&ends);
    assert_eq!(daemon.waits(), 0, "{RULES}");
    let is_an_end = |text: &String| text.contains("\"session.ended\"");
    assert!(daemon.log().iter().any(is_an_end), "{RULES}");
}
