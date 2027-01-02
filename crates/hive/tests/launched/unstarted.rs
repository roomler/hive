//! A session whose harness ended before it started: the run that its launch opened ends as `not_started`, once, and the
//! daemon's log says once how the harness ended and where its words stand. It is so whenever the harness ended, whoever
//! ended it, after a restart of the daemon, and for one that an earlier build left. A session that started, or that may
//! have, is none of these.

use hive::daemon::spool::{self, BOUND};
use hive::daemon::stamp::{SEED_BYTES, Stamp};
use hive_testkit::fake::orphan::kill;

use super::*;

/// What the log says of a session that never started, before how it ended.
const NEVER: &str = "ended before it started: ";

/// What it says of a harness whose keeper went before it told how that ended.
const GONE: &str = "its harness is gone, and nothing says how it ended. ";

/// Writes `texts` to the log of `daemon`. Another reader sees what a job wrote from the next one on.
fn appends(daemon: &Daemon, texts: Vec<String>) {
    daemon.memory.run(|writing| {
        writing.writer().append(texts).expect("the store takes it");
    });
    daemon.memory.run(|_| ());
}

/// How a harness that ends at once, with `code`, is said to have ended. On a machine at its limit its keeper may be gone
/// before anybody follows it, and then nobody knows the code.
fn at_once(daemon: &Daemon, code: u8) -> String {
    daemon.within("the session ends", || !ends(daemon).is_empty());
    if ends(daemon) == ["lost"] {
        GONE.to_owned()
    } else {
        assert_eq!(ends(daemon), ["crashed"]);
        format!("its harness ended with the exit code {code}. ")
    }
}

/// The steps of a harness that takes its brief and says nothing, until it is ended from outside.
fn silent() -> Vec<Step> {
    vec![Step::Await(Awaited::Stop), Step::End { exit: 0 }]
}

/// A daemon and its part, which launched one session whose harness has no script: it says so on its standard error, and
/// ends with the exit code 3.
fn launched_without(home: &Home, kit: &Path) -> (Daemon, Launched, SessionId) {
    let daemon = Daemon::new(home.folder());
    let (launched, session) = launches(home, kit, &daemon, None);
    (daemon, launched, session)
}

/// A daemon and its part, which launched one session that plays `steps`.
fn launched_with(home: &Home, kit: &Path, steps: Vec<Step>) -> (Daemon, Launched, SessionId) {
    let daemon = Daemon::new(home.folder()).with_kit(kit, steps);
    let (launched, session) = launches(home, kit, &daemon, None);
    (daemon, launched, session)
}

/// The part of `daemon`, which launched one session, into the run `joins` where there is one.
fn launches(
    home: &Home,
    kit: &Path,
    daemon: &Daemon,
    joins: Option<RunId>,
) -> (Launched, SessionId) {
    let mut seams = every_seam(home.folder());
    if joins.is_some() {
        let parent = AgentId::new(at(), [31; RANDOM_BYTES]);
        seams.placement = Some(Arc::new(Placements(Some(parent))));
    }
    let mut launched = part(seams, kit, &Arc::default());
    daemon.start(&mut launched);
    let mut body = launch_body("Pick the apples.");
    body["run"] = serde_json::json!(joins);
    let session = daemon
        .ask(&launched, "sessions.launch", None, &body)
        .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
        .expect("a launch names its session");
    (launched, session)
}

/// The folder of the one session of `home`.
pub(super) fn folder_of(home: &Home) -> PathBuf {
    let mut folders = std::fs::read_dir(home.folder().join(SESSIONS))
        .into_iter()
        .flatten()
        .flatten();
    let folder = folders.next().expect("the session has a folder").path();
    assert!(folders.next().is_none(), "there is another session");
    folder
}

/// The folder of the session of `home`, once its keeper runs its harness.
fn runs_in(home: &Home, daemon: &Daemon) -> PathBuf {
    daemon.within("the harness of the session runs", || {
        kept_folders(home.folder())
            .values()
            .any(|folder| folder.join(TREE).exists() && folder.join(REACH).exists())
    });
    folder_of(home)
}

/// Ends the harness of the session in `folder` by a line that it does not read, as one that refuses its brief: with the
/// exit code 1, and with words on its standard error.
fn refuses_a_line(folder: &Path) {
    let reach: Reach =
        serde_json::from_slice(&std::fs::read(folder.join(REACH)).expect("the reach"))
            .expect("the reach reads");
    let line = "no line of a stream".to_owned();
    let sent = hive::daemon::launched::keeper::ask(&reach, &Ask::Send { line, by: None });
    sent.expect("the keeper")
        .read_line(&mut String::new())
        .expect("its answer");
}

/// What the log of `daemon` says of sessions that never started, a line for each.
fn never_started(daemon: &Daemon) -> Vec<String> {
    let said = daemon.diagnosed();
    let of_one = said.lines().filter(|line| line.contains(NEVER));
    of_one.map(str::to_owned).collect()
}

/// The part ends the run of `session` as one that did not start, once: by nobody, at the time of the end of the
/// session, and says so in one line that holds `how`.
fn ends_as_not_started(daemon: &Daemon, session: SessionId, how: &str) {
    daemon.within(
        "the run ends: look at crates/hive/src/daemon/launched/unstarted.rs",
        || !run_ends(daemon).is_empty() && !never_started(daemon).is_empty(),
    );
    assert_eq!(run_ends(daemon), [RunOutcome::NotStarted], "{how}");
    let run = of_kind(daemon, "run.ended").remove(0);
    let ended = of_kind(daemon, "session.ended").remove(0);
    assert_eq!((run.run, run.at), (ended.run, ended.at));
    assert!(run.actor.is_none() && run.agent.is_none() && run.session.is_none());
    let said = never_started(daemon);
    let [line] = &said[..] else {
        panic!("it is not said once: {said:#?}");
    };
    assert!(
        line.contains(&format!("the session {session} {NEVER}{how}")),
        "{line}"
    );
}

/// The part over `home` starts again, over what `daemon` holds, until it holds no session. The keeper of a session that
/// ended tells the end before it removes its reach. A part that finds the reach follows that keeper, is told the end,
/// and holds the session until its next start, so each reach is waited for to go first.
fn starts_again(home: &Home, kit: &Path, daemon: &Daemon) -> Launched {
    daemon.within("the keeper of each session that ended is done", || {
        let mut kept = kept_folders(home.folder()).into_values();
        kept.all(|folder| !folder.join(REACH).exists())
    });
    let mut again = part(every_seam(home.folder()), kit, &Arc::default());
    daemon.start(&mut again);
    daemon.within("the part lets the session go", || again.held().is_empty());
    again
}

/// Gives the threads of the part the time for a few looks, while the clock `clock` goes on by `seconds`.
fn looks_on(clock: &SimulatedClock, seconds: u64) {
    let (_open, pause) = mpsc::channel::<()>();
    for _ in 0..seconds {
        clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
        let _ = pause.recv_timeout(Duration::from_millis(60));
    }
}

/// A harness that ends at once, before or after it read its brief: its run is over, and so it stays after a restart
/// of the daemon, which says nothing of it again.
#[test]
fn a_session_whose_harness_ends_at_once_never_started_and_its_run_is_over() {
    let home = Home::new("launched-part-never-at-once").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session) = launched_without(&home, &kit);
    let how = at_once(&daemon, 3);
    ends_as_not_started(&daemon, session, &how);
    daemon.within("nothing is left of the launch", || {
        left_launching(home.folder()) == 0
    });
    let said = daemon.diagnosed();
    assert!(!said.contains("never began"), "it began: {said}");
    drop(launched);
    let _again = starts_again(&home, &kit, &daemon);
    looks_on(&after_the_start(0), 3);
    ends_as_not_started(&daemon, session, &how);
    assert_eq!(ends(&daemon).len(), 1);
}

/// The writer of a test that holds whoever wrote the end of the session back until the end of its run is written, by the
/// word of another that found that end. So the two tell of it in that order.
struct Late {
    memory: Arc<Memory>,
    /// Whether the end of the session is written.
    ended: AtomicBool,
    /// The thread that wrote the end of the run.
    settles: Mutex<Option<ThreadId>>,
    goes_on: AtomicBool,
    /// How many jobs that thread handed since the one that was held back went on.
    looks: AtomicUsize,
}

impl Write for Late {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let went_on = self.goes_on.load(Ordering::SeqCst);
        let (written, wrote_it) = self.memory.run(|writing| {
            let (written, mut kinds) = (job(writing), (false, false));
            writing.view(&mut |log| {
                let events = events(log);
                let holds = |kind: &str| events.iter().any(|text| text.contains(kind));
                kinds = (holds("session.ended"), holds("run.ended"));
            });
            if kinds.1 {
                let mut settles = self.settles.lock().unwrap_or_else(PoisonError::into_inner);
                settles.get_or_insert(std::thread::current().id());
            }
            (written, kinds.0 && !self.ended.swap(true, Ordering::SeqCst))
        });
        let settles = || *self.settles.lock().unwrap_or_else(PoisonError::into_inner);
        if wrote_it {
            let deadline = Deadline::after(WAIT);
            let (_open, pause) = mpsc::channel::<()>();
            while settles().is_none() && !deadline.passed() {
                let _ = pause.recv_timeout(Duration::from_millis(5));
            }
            self.goes_on.store(true, Ordering::SeqCst);
        } else if went_on && settles() == Some(std::thread::current().id()) {
            self.looks.fetch_add(1, Ordering::SeqCst);
        }
        written.map_err(NotWritten::Store)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// Two tell of one end: here the start that ends a cut launch and the look over the folders of the sessions, and as well a
/// launch that failed and what follows its keeper. It is said once, also where the one that wrote the end tells of it
/// after the run ended by the word of the one that found it.
#[test]
fn an_end_of_which_two_tell_is_said_once() {
    let home = Home::new("launched-part-never-twice").expect("a folder");
    let kit = installed(home.folder());
    let mut daemon = Daemon::new(home.folder());
    let (kept, folder) = failed_once_it_ran(&home, &kit, &daemon);
    std::fs::write(folder.join(STREAM), "no line of a session\n").expect("its stream");
    // The look over the folders takes the session along, since the log does not read then, and waits until its harness is
    // known to be gone.
    std::fs::write(folder.join(TREE), "no record").expect("a file");
    let unread = {
        let stores = daemon.memory.0.lock();
        Arc::clone(&stores.unwrap_or_else(PoisonError::into_inner).unread)
    };
    unread.store(true, Ordering::SeqCst);
    let late = Arc::new(Late {
        memory: Arc::clone(&daemon.memory),
        ended: AtomicBool::new(false),
        settles: Mutex::new(None),
        goes_on: AtomicBool::new(false),
        looks: AtomicUsize::new(0),
    });
    daemon.writer = Arc::clone(&late) as Arc<dyn Write>;
    let clock = after_the_start(0);
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    daemon.within("the end of the session is written", || {
        !ends(&daemon).is_empty()
    });
    // The log holds that end before it reads again: a look that begins only now takes the session along by it.
    daemon.memory.run(|_| ());
    unread.store(false, Ordering::SeqCst);
    std::fs::remove_file(folder.join(TREE)).expect("the record");
    daemon.within("the one that wrote the end tells of it last", || {
        looks_on(&clock, 1);
        late.looks.load(Ordering::SeqCst) > 0
    });
    // The part ends what it does before it shuts, so its last line is written before this one.
    drop(next);
    let last = "the last line of the test";
    daemon.diagnostics.say(last.to_owned());
    daemon.within("the lines are written", || {
        daemon.diagnosed().contains(last)
    });
    ends_as_not_started(&daemon, kept.session, GONE);
}

/// A harness that took its brief and ends later, with words on its standard error: the line names the file in which
/// they stand, and holds none of them. The run ends when the session did.
#[test]
fn a_harness_that_took_its_brief_and_ends_before_it_starts_is_said_with_the_file_of_its_words() {
    let home = Home::new("launched-part-never-later").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session) = launched_with(&home, &kit, silent());
    let folder = runs_in(&home, &daemon);
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    assert!(
        ends(&daemon).is_empty() && run_ends(&daemon).is_empty(),
        "it runs"
    );
    refuses_a_line(&folder);
    ends_as_not_started(&daemon, session, "its harness ended with the exit code 1. ");
    let words = std::fs::read_to_string(folder.join(ERRORS)).expect("the words of the harness");
    let line = never_started(&daemon).remove(0);
    let file = folder.join(ERRORS).display().to_string();
    assert!(line.contains(&file), "{line}");
    assert!(!words.trim().is_empty(), "the harness said why");
    for word in words.lines().filter(|word| !word.trim().is_empty()) {
        assert!(!daemon.diagnosed().contains(word.trim()), "{word}");
    }
    drop(launched);
    let _again = starts_again(&home, &kit, &daemon);
    ends_as_not_started(&daemon, session, "its harness ended with the exit code 1. ");
}

/// One that somebody ended before it started: by a signal, or by the stop of the person.
#[test]
fn a_session_that_is_killed_or_stopped_before_it_starts_never_started() {
    for stopped in [false, true] {
        let home = Home::new("launched-part-never-killed").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session) = launched_with(&home, &kit, silent());
        let folder = runs_in(&home, &daemon);
        let how = if stopped {
            let stop = daemon.ask(
                &launched,
                "sessions.stop",
                Some(session),
                &serde_json::json!({}),
            );
            stop.unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
            "it was stopped"
        } else {
            let record = std::fs::read(folder.join(TREE)).expect("the record of its tree");
            let record: Record = serde_json::from_slice(&record).expect("the record reads");
            kill(record.harness);
            if cfg!(unix) {
                "the signal 9 ended its harness"
            } else {
                "its harness ended with the exit code "
            }
        };
        ends_as_not_started(&daemon, session, how);
        let ended = of_kind(&daemon, "session.ended").remove(0);
        assert_eq!(ended.actor.is_some(), stopped, "a stop says who stopped it");
    }
}

/// Nothing says that a session did not start whose start may still come: a hook of it lies in the spool. Once the hook
/// left the spool, the log says what was in it.
#[test]
fn a_session_of_which_a_hook_waits_is_looked_at_again_until_the_log_holds_what_the_hook_said() {
    // Whether it started, whether the hook waits for the folder of the session, and whether its harness ends at once, so
    // that the launch fails.
    for (starts, for_its_folder, at_once) in [
        (true, false, false),
        (false, false, false),
        (false, true, false),
        (true, false, true),
        (false, false, true),
    ] {
        let home = Home::new("launched-part-never-waits").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let mut daemon = Daemon::new(home.folder());
        let clock = after_the_start(0);
        daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut launched);
        let body = launch_body("Pick the apples.");
        let recording = recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        let id = recording
            .harness_id()
            .expect("the id of the harness")
            .clone();
        let session = recording.session().expect("a launch names its session");
        if !at_once {
            script(&kit, &id, silent());
        }
        let body = serde_json::json!({
            "hook_event_name": "SessionStart", "session_id": id, "source": "startup"
        });
        let stamp = Stamp {
            at: at(),
            seed: [3; SEED_BYTES],
        };
        let spooled = home.folder().join(spool::SPOOL).join(HARNESS);
        if for_its_folder {
            // Where the daemon keeps what comes of a session before its folder is known.
            let waits = spooled.join("waits");
            std::fs::create_dir_all(&waits).expect("a folder");
            std::fs::write(waits.join(format!("{session}.log")), "one").expect("a file");
        } else {
            spool::keep(
                home.folder(),
                HARNESS,
                &stamp,
                body.to_string().as_bytes(),
                &BOUND,
            )
            .expect("the hook waits in the spool");
        }
        let recorded = daemon.memory.run(|writing| recording.record(writing));
        assert!(matches!(recorded, Ok(Decided::Recorded { .. })));
        if !at_once {
            refuses_a_line(&runs_in(&home, &daemon));
        }
        // The clock goes on meanwhile, since the part waits by it where a keeper does not answer at once.
        daemon.within("its end is recorded and the launch is done", || {
            looks_on(&clock, 1);
            !ends(&daemon).is_empty() && left_launching(home.folder()) == 0
        });
        looks_on(&clock, 5);
        assert!(run_ends(&daemon).is_empty(), "its start may still come");
        assert!(never_started(&daemon).is_empty(), "{}", daemon.diagnosed());
        if starts {
            // Of one that the part let go, the tree of the log knows the run.
            hook(
                &daemon,
                &launched,
                &id,
                "SessionStart",
                r#","source":"startup""#,
            );
        }
        std::fs::remove_dir_all(spooled).expect("the daemon took the hook");
        if starts {
            looks_on(&clock, 20);
            assert!(run_ends(&daemon).is_empty(), "it started");
            assert!(never_started(&daemon).is_empty(), "{}", daemon.diagnosed());
        } else {
            daemon.within("it is looked at again", || {
                looks_on(&clock, 1);
                !run_ends(&daemon).is_empty()
            });
            let how = self::at_once(&daemon, if at_once { 3 } else { 1 });
            ends_as_not_started(&daemon, session, &how);
        }
    }
}

/// A launch that a daemon recorded and did not begin ends its run once, also where the person stopped the session
/// meanwhile and its run ended with that.
#[test]
fn a_launch_that_was_cut_and_stopped_ends_its_run_once() {
    for is_over in [false, true] {
        let home = Home::new("launched-part-never-cut").expect("a folder");
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder());
        launch_cut(&daemon, &kit, &daemon.memory);
        let launch = of_kind(&daemon, "session.launched").remove(0);
        let run = launch.run.expect("its run");
        let mut stop = launch.into_fields();
        stop.id = EventId::new(at(), [79; RANDOM_BYTES]);
        stop.actor = Some(Actor::Person { person: person() });
        stop.data = Data::SessionEnded(hive_core::event::session::Ended {
            cause: EndCause::Stopped {},
            harness_id: None,
        });
        let stop = Event::new(stop).expect("an event");
        let mut texts = vec![serde_json::to_string(&stop).expect("JSON")];
        if is_over {
            texts.push(ended_run(run, RunOutcome::NotStarted));
        }
        appends(&daemon, texts);
        let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut next);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        let says = "look at not_begun in crates/hive/src/daemon/launched/part.rs";
        assert_eq!(ends(&daemon), ["stopped"], "{is_over}: {says}");
        assert_eq!(
            run_ends(&daemon),
            [RunOutcome::NotStarted],
            "{is_over}: {says}"
        );
    }
}

/// A launch whose keeper went before it told how the harness ended, as on a machine at its limit: the next start of the
/// part says that nobody knows it, names the file with the words of the harness all the same, and ends the run once no
/// hook of the session waits.
#[test]
fn a_launch_of_which_nobody_told_how_its_harness_ended_names_the_file_of_its_words() {
    for waits in [false, true] {
        let home = Home::new("launched-part-never-told").expect("a folder");
        let kit = installed(home.folder());
        let mut daemon = Daemon::new(home.folder());
        launch_cut(&daemon, &kit, &daemon.memory);
        let session = of_kind(&daemon, "session.launched").remove(0).session;
        let session = session.expect("its session");
        let kept = std::fs::read_dir(home.folder().join(LAUNCHING)).expect("the folder");
        let kept = kept.flatten().next().expect("the launch is kept");
        let kept = std::fs::read(kept.path()).expect("the file");
        let kept: Launching = serde_json::from_slice(&kept).expect("a launch");
        let id = kept.harness_id.expect("the id of the harness");
        let folder = home.folder().join(SESSIONS).join(id.as_str());
        std::fs::create_dir_all(&folder).expect("the folder of the session");
        std::fs::write(folder.join(STREAM), "").expect("its stream");
        std::fs::write(folder.join(ERRORS), "no such option").expect("the words");
        let hooks = home.folder().join(spool::SPOOL).join(HARNESS).join("waits");
        if waits {
            std::fs::create_dir_all(&hooks).expect("a folder");
            std::fs::write(hooks.join(format!("{session}.log")), "one").expect("a file");
        }
        let clock = after_the_start(0);
        daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut next);
        daemon.within("its end is recorded", || ends(&daemon) == ["lost"]);
        if waits {
            looks_on(&clock, 5);
            assert!(run_ends(&daemon).is_empty(), "its start may still come");
            std::fs::remove_dir_all(hooks).expect("the daemon took the hook");
        }
        daemon.within("its run ends", || {
            looks_on(&clock, 1);
            !run_ends(&daemon).is_empty()
        });
        ends_as_not_started(&daemon, session, GONE);
        let line = never_started(&daemon).remove(0);
        let file = folder.join(ERRORS).display().to_string();
        assert!(line.contains(&file), "{line}");
        assert!(!daemon.diagnosed().contains("never began"), "said once");
    }
}

/// A launch that failed once its harness had written the first line of its stream, as a daemon that is killed then leaves
/// it: what is kept of it, and the folder of its session. Nothing of it runs.
fn failed_once_it_ran(home: &Home, kit: &Path, daemon: &Daemon) -> (Launching, PathBuf) {
    launch_cut(daemon, kit, &daemon.memory);
    let kept = std::fs::read_dir(home.folder().join(LAUNCHING)).expect("the folder");
    let kept = kept.flatten().next().expect("the launch is kept");
    let kept = std::fs::read(kept.path()).expect("the file");
    let kept: Launching = serde_json::from_slice(&kept).expect("a launch");
    let harness_id = kept.harness_id.clone().expect("the id of the harness");
    let folder = home.folder().join(SESSIONS).join(harness_id.as_str());
    std::fs::create_dir_all(&folder).expect("the folder of the session");
    let line = serde_json::json!({
        "type": "system",
        "subtype": "init",
        "session_id": harness_id.as_str(),
    });
    std::fs::write(folder.join(STREAM), format!("{line}\n")).expect("its stream");
    (kept, folder)
}

/// Records the end of the session of the launch `kept` alone, as the last word of a daemon that is killed then.
fn records_its_end(daemon: &Daemon, kept: &Launching) {
    let mut end = of_kind(daemon, "session.launched").remove(0).into_fields();
    end.id = kept.end;
    end.actor = None;
    end.data = Data::SessionEnded(hive_core::event::session::Ended {
        cause: EndCause::Lost {},
        harness_id: None,
    });
    let end = Event::new(end).expect("an event");
    appends(daemon, vec![serde_json::to_string(&end).expect("JSON")]);
}

/// The daemon was killed after it recorded the end of a launch that failed and before it ended the run. The next start ends
/// that, although the harness wrote the first line of its stream: it never had its brief.
#[test]
fn a_launch_that_failed_and_whose_end_alone_was_recorded_ends_its_run() {
    let home = Home::new("launched-part-never-half").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let (kept, _) = failed_once_it_ran(&home, &kit, &daemon);
    records_its_end(&daemon, &kept);
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    ends_as_not_started(&daemon, kept.session, GONE);
    assert_eq!(ends(&daemon), ["lost"]);
}

/// Where the record of its harness does not read, nobody knows whether that runs, and it may still start. So the run goes
/// on until it is known.
#[test]
fn a_session_of_whose_harness_nobody_knows_may_still_start() {
    let home = Home::new("launched-part-never-known").expect("a folder");
    let kit = installed(home.folder());
    let mut daemon = Daemon::new(home.folder());
    let (kept, folder) = failed_once_it_ran(&home, &kit, &daemon);
    records_its_end(&daemon, &kept);
    std::fs::write(folder.join(TREE), "no record").expect("a file");
    let clock = after_the_start(0);
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    looks_on(&clock, 5);
    assert!(run_ends(&daemon).is_empty(), "nobody knows of its harness");
    assert!(never_started(&daemon).is_empty(), "{}", daemon.diagnosed());
    std::fs::remove_file(folder.join(TREE)).expect("the record");
    daemon.within("its run ends once its harness is known to be gone", || {
        looks_on(&clock, 1);
        !run_ends(&daemon).is_empty()
    });
    ends_as_not_started(&daemon, kept.session, GONE);
}

/// The end of a launch that failed is said also where its run goes on, since another agent joined that: by the start that
/// wrote the end, and by no later one.
#[test]
fn a_launch_that_failed_in_a_run_that_goes_on_is_said_once() {
    let home = Home::new("launched-part-never-joined").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let (kept, _) = failed_once_it_ran(&home, &kit, &daemon);
    appends(&daemon, vec![joined_run(kept.run)]);
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    daemon.within("its end is said", || !never_started(&daemon).is_empty());
    assert_eq!(ends(&daemon), ["lost"]);
    drop(next);
    let again = starts_again(&home, &kit, &daemon);
    looks_on(&after_the_start(0), 5);
    drop(again);
    assert!(run_ends(&daemon).is_empty(), "the run goes on");
    let said = never_started(&daemon);
    assert_eq!(said.len(), 1, "{said:#?}");
    assert!(said[0].contains(GONE), "{said:#?}");
    assert!(!said[0].contains("Its run ends"), "{said:#?}");
}

/// A launch whose program is gone never begins, and neither does one whose program answers without a version, as a wrapper
/// of a missing one does. The log names the program.
#[test]
fn a_launch_whose_program_does_not_say_its_version_names_it() {
    let missing = format!("no-such-harness{}", std::env::consts::EXE_SUFFIX);
    // The executable of these tests knows no such option, and writes nothing on its standard output.
    let silent = std::env::current_exe().expect("the executable of the test");
    for (name, program) in [
        ("launched-part-never-there", Err(missing)),
        ("launched-part-never-says", Ok(silent)),
    ] {
        let home = Home::new(name).expect("a folder");
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder());
        let mut seams = every_seam(home.folder());
        let program = program.unwrap_or_else(|missing| home.folder().join(missing));
        seams.program = Some(program.clone());
        let mut launched = part(seams, &kit, &Arc::default());
        daemon.start(&mut launched);
        let body = launch_body("Pick the apples.");
        (daemon.ask(&launched, "sessions.launch", None, &body))
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        daemon.within("its run ends", || !run_ends(&daemon).is_empty());
        assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
        let says = format!("the harness failed: {} --version: ", program.display());
        daemon.within("the log names the program", || {
            daemon.diagnosed().contains(&says)
        });
    }
}

/// The stop of a person stands in the log before it is carried out. A session whose harness runs on although the log
/// holds such an end may still start, so its run goes on until its harness is gone.
#[test]
fn a_session_that_was_to_stop_and_whose_harness_runs_may_still_start() {
    let home = Home::new("launched-part-never-stopped").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session) = launched_with(&home, &kit, silent());
    let folder = runs_in(&home, &daemon);
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    let nothing = serde_json::json!({});
    let stop = recording(&launched, "sessions.stop", Some(session), &nothing)
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    drop(launched);
    let recorded = daemon.memory.run(|writing| stop.record(writing));
    assert!(matches!(recorded, Ok(Decided::Recorded { .. })));
    // The stop is not carried out later either: what the daemon kept of it is gone.
    std::fs::remove_dir_all(folder.join(PENDING)).expect("the stop that was kept");
    daemon.memory.run(|_| ());

    let clock = after_the_start(0);
    daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut again);
    looks_on(&clock, 5);
    assert!(run_ends(&daemon).is_empty(), "its harness runs");
    assert!(never_started(&daemon).is_empty(), "{}", daemon.diagnosed());
    refuses_a_line(&folder);
    // The line of the log is written behind the end of the run.
    daemon.within("its run ends, and the log says so", || {
        looks_on(&clock, 1);
        !run_ends(&daemon).is_empty() && !never_started(&daemon).is_empty()
    });
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
    assert_eq!(never_started(&daemon).len(), 1, "{}", daemon.diagnosed());
}

/// A session whose first hook was lost started all the same: its stream says so, and its run is left alone, also by
/// the next start of the part.
#[test]
fn a_session_whose_stream_began_is_none_that_never_started() {
    let home = Home::new("launched-part-never-lost").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, _, folder) = one_session(&home, &kit, turns(1));
    assert_eq!(recorded(&daemon, "session.started"), 0, "its hook was lost");
    refuses_a_line(&folder);
    daemon.within("its end is recorded", || !ends(&daemon).is_empty());
    drop(launched);
    let again = starts_again(&home, &kit, &daemon);
    // The stop waits for no thread of these looks, so they get their time here.
    looks_on(&after_the_start(0), 5);
    drop(again);
    assert!(run_ends(&daemon).is_empty(), "it started");
    assert!(never_started(&daemon).is_empty(), "{}", daemon.diagnosed());
}

/// A home in which an earlier build left the run of such a session as one that runs, as a daemon that is killed between
/// the two ends does: the next start of the part ends it, once, by what the log says of the session.
#[test]
fn a_run_that_an_earlier_build_left_running_is_ended_by_the_next_start_of_the_part() {
    let home = Home::new("launched-part-never-left").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session) = launched_without(&home, &kit);
    let how = at_once(&daemon, 3);
    ends_as_not_started(&daemon, session, &how);
    let is_told = how != GONE;
    daemon.within("nothing is left of the launch", || {
        left_launching(home.folder()) == 0
    });
    drop(launched);
    // Where the harness took its brief before it ended, the part holds the session until its next start. Nothing is left
    // of it then but its folder.
    drop(starts_again(&home, &kit, &daemon));
    daemon.within("the part forgets the session", || {
        kept_folders(home.folder()).is_empty()
    });
    let mut left = Daemon::new(home.folder());
    left.clock = after_the_start(3_600_000);
    let texts = {
        let stores = daemon.memory.0.lock().expect("the store");
        let mut texts = events(&stores.written.reader());
        texts.retain(|text| !text.contains("run.ended"));
        texts
    };
    left.memory.run(|writing| {
        writing.writer().append(texts).expect("the store takes it");
    });
    // Another reader sees what a job wrote from the next one on.
    left.memory.run(|_| ());
    assert!(run_ends(&left).is_empty(), "its run runs");
    for _ in 0..2 {
        let _again = starts_again(&home, &kit, &left);
        let how = if is_told {
            "its harness ended with an exit code that is not 0. "
        } else {
            GONE
        };
        ends_as_not_started(&left, session, how);
    }
}

/// A run that is not over by the end of the session: one that the launch joined, one that another session or another
/// agent joined, and one that has an end. It is said that the session never started, and the run stays as it is.
#[test]
fn a_run_that_goes_on_without_the_session_is_left_alone() {
    let takes = |daemon: &Daemon, text: String| {
        daemon.memory.run(|writing| {
            writing
                .writer()
                .append(vec![text])
                .expect("the store takes it");
        });
    };
    for case in ["joined", "joined by another", "joined by an agent", "ended"] {
        let home = Home::new("launched-part-never-joined").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder()).with_kit(&kit, silent());
        let named = RunId::new(at(), [30; RANDOM_BYTES]);
        let joins = (case == "joined").then_some(named);
        if joins.is_some() {
            let actor = Actor::Person { person: person() };
            let started = started("harvest");
            takes(&daemon, of_a_run(named, 1_000, Some(actor), started.into()));
        }
        let (_launched, session) = launches(&home, &kit, &daemon, joins);
        let folder = runs_in(&home, &daemon);
        daemon.within("the launch is done", || left_launching(home.folder()) == 0);
        let launch = of_kind(&daemon, "session.launched").remove(0);
        let run = launch.run.expect("its run");
        match case {
            "joined" => {}
            "ended" => takes(&daemon, ended_run(run, RunOutcome::Failed)),
            _ => {
                let of_agent = case == "joined by an agent";
                let mut other = if of_agent {
                    of_kind(&daemon, "agent.started").remove(0).into_fields()
                } else {
                    launch.into_fields()
                };
                other.id = EventId::new(at(), [77; RANDOM_BYTES]);
                if of_agent {
                    other.agent = Some(AgentId::new(at(), [78; RANDOM_BYTES]));
                } else {
                    other.session = Some(SessionId::new(at(), [78; RANDOM_BYTES]));
                }
                let other = Event::new(other).expect("an event");
                takes(&daemon, serde_json::to_string(&other).expect("JSON"));
            }
        }
        let before = run_ends(&daemon);
        refuses_a_line(&folder);
        daemon.within("it is said", || !never_started(&daemon).is_empty());
        let line = never_started(&daemon).remove(0);
        assert!(line.contains(&session.to_string()), "{case}: {line}");
        assert!(!line.contains("Its run ends"), "{case}: {line}");
        assert_eq!(run_ends(&daemon), before, "{case}");
    }
}
