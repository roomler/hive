//! A stop that is recorded and that no keeper carries out: the part looks at the harness itself, has the end taken back
//! and the person told where it runs, tries on for as long as it may run, and has the end stand again, once, whoever
//! ended the harness and whenever the daemon was killed. All the while the session is held as a launched one.

use hive::daemon::inbox::unstopped::{Harness, NotStopped, Still};
use hive_core::event::session::Resumed;
use hive_testkit::fake::orphan::kill;

use super::*;

/// A writer that keeps what the part says of the stops that it could not carry out, and takes the end of a session that
/// runs back as the hub does.
struct Told {
    memory: Arc<Memory>,
    of: Mutex<Vec<NotStopped>>,
    over: Mutex<Vec<EventId>>,
    /// Whether what the part says is written only once the test runs [`Told::later`].
    waits: bool,
    later: Mutex<Vec<(NotStopped, Still)>>,
    /// Whether the log takes nothing of it, and how often it did not.
    refuses: AtomicBool,
    refused: AtomicUsize,
    /// Whether a job of the thread that does the commands of a session waits, while the others go on.
    holds: AtomicBool,
    /// How many milliseconds after now the resume stands, as where the clock was set back since.
    ahead: AtomicU64,
}

impl Told {
    fn before(memory: &Arc<Memory>, waits: bool) -> Arc<Self> {
        Arc::new(Self {
            memory: Arc::clone(memory),
            of: Mutex::default(),
            over: Mutex::default(),
            waits,
            later: Mutex::default(),
            refuses: AtomicBool::new(false),
            refused: AtomicUsize::new(0),
            holds: AtomicBool::new(false),
            ahead: AtomicU64::new(0),
        })
    }

    /// The job of the hub: where what the part found holds still, it is told once, and where the harness runs, an end
    /// that stands is taken back.
    fn takes(&self, told: NotStopped, still: Still) {
        if !still() {
            return;
        }
        let mut of = self.of.lock().expect("the list");
        if of.last() != Some(&told) {
            of.push(told);
        }
        drop(of);
        let Harness::Runs(_) = told.harness else {
            return;
        };
        let moves = moves(&self.memory);
        if moves.last().is_none_or(|kind| kind != "session.ended") {
            return;
        }
        let ahead = self.ahead.load(Ordering::SeqCst);
        let ahead = hive_core::time::Duration::from_millis(ahead);
        self.memory.run(|writing| {
            let seed = SEED_OF_EVENTS.fetch_add(1, Ordering::SeqCst);
            let resumed = Event::new(EventFields {
                id: EventId::new(at(), [seed; RANDOM_BYTES]),
                at: (SystemClock.now())
                    .checked_add(ahead.expect("a duration"))
                    .expect("a time"),
                node: NodeId::new(at(), [7; RANDOM_BYTES]),
                source: Source::Hive,
                run: Some(told.run),
                agent: Some(told.agent),
                session: Some(told.session),
                turn: None,
                actor: None,
                data: Data::SessionResumed(Resumed {
                    rotation: None,
                    placement: None,
                }),
            });
            let text = serde_json::to_string(&resumed.expect("an event")).expect("JSON");
            writing
                .writer()
                .append(vec![text])
                .expect("the store takes it");
        });
    }

    /// Runs the jobs that wait.
    fn later(&self) {
        for (told, still) in std::mem::take(&mut *self.later.lock().expect("the list")) {
            self.takes(told, still);
        }
    }

    /// What the part found of the harness, in the order in which it said it.
    fn found(&self) -> Vec<Harness> {
        let told = self.of.lock().expect("the list");
        told.iter().map(|told| told.harness).collect()
    }

    /// How many jobs wait.
    fn waiting(&self) -> usize {
        self.later.lock().expect("the list").len()
    }
}

/// The events of the end and of the resume, in the order of the log.
fn moves(memory: &Memory) -> Vec<String> {
    let of_it = |kind: &String| *kind == "session.ended" || *kind == "session.resumed";
    memory.kinds().into_iter().filter(of_it).collect()
}

impl Write for Told {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let (_open, pause) = mpsc::channel::<()>();
        let by_session = std::thread::current().name() == Some("hive-launched-session");
        while by_session && self.holds.load(Ordering::SeqCst) {
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn not_stopped(&self, told: NotStopped, still: Still) -> Result<(), NotWritten> {
        if self.refuses.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            return Err(NotWritten::Lost);
        }
        if self.waits {
            self.later.lock().expect("the list").push((told, still));
        } else {
            self.takes(told, still);
        }
        Ok(())
    }

    fn stop_over(&self, _: SessionId, _: AgentId, cause: EventId) -> Result<(), NotWritten> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(NotWritten::Lost);
        }
        self.over.lock().expect("the list").push(cause);
        Ok(())
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// A session that runs, whose keeper takes no ask, and a daemon that starts again over it and whose person stops it.
struct Case {
    daemon: Daemon,
    told: Arc<Told>,
    /// What the parts of the case handed the intake.
    taken: Arc<Taken>,
    session: SessionId,
    folder: PathBuf,
    record: Record,
    /// The reach of the keeper, by which it answers again.
    own: Vec<u8>,
    kit: PathBuf,
    /// Before the home, whose folder says what is to be ended.
    _ends: Ends,
    home: Home,
}

impl Drop for Case {
    /// The keeper that is still there is the one that is asked to end, whatever the test asserted.
    fn drop(&mut self) {
        if self.folder.join(REACH).exists() {
            let _ = std::fs::write(self.folder.join(REACH), &self.own);
        }
    }
}

impl Case {
    fn new(name: &str, waits: bool) -> Self {
        let home = Home::new(name).expect("a folder");
        let ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(4));
        let start = r#","source":"startup""#;
        hook(&daemon, &launched, &id_in(&folder), "SessionStart", start);
        drop(launched);
        let told = Told::before(&daemon.memory, waits);
        daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
        let record = std::fs::read(folder.join(TREE)).expect("the record of its tree");
        let record = serde_json::from_slice(&record).expect("the record reads");
        let own = busy_keeper(&folder);
        Self {
            daemon,
            told,
            taken: Arc::new(Taken::default()),
            session,
            folder,
            record,
            own,
            kit,
            _ends: ends,
            home,
        }
    }

    /// The part of a daemon that starts now, which gives a command up after a millisecond, but the stop of a harness that
    /// may run.
    fn starts(&self) -> Launched {
        self.starts_within(1)
    }

    /// The same of a part that gives a command up after `act_most` milliseconds.
    fn starts_within(&self, act_most: u64) -> Launched {
        let taken = Arc::clone(&self.taken);
        let mut part = part_into(self.home.folder(), &self.kit, taken, act_most);
        self.daemon.start(&mut part);
        part
    }

    fn asks(&self, part: &Launched, route: &str, body: &serde_json::Value) {
        let asked = self.daemon.ask(part, route, Some(self.session), body);
        asked.unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    }

    fn stops(&self, part: &Launched) {
        self.asks(part, "sessions.stop", &serde_json::json!({}));
    }

    /// The keeper answers again.
    fn answers(&self) {
        std::fs::write(self.folder.join(REACH), &self.own).expect("the reach");
    }

    /// Has the keeper of the session be one that holds `harness`: what the part knows of a harness is of that process.
    fn holds(&self, harness: &Waiting) -> Record {
        let record = harness.record(self.record);
        tree_left(&self.folder, &record);
        record
    }

    /// Waits until the part told these of the harness.
    fn tells(&self, found: &[Harness]) {
        self.daemon.within("the part tells what it finds", || {
            self.told.found() == found
        });
    }

    /// Waits until the part holds the session no more.
    fn lets_go(&self, part: &Launched) {
        self.daemon
            .within("the session is let go", || part.held().is_empty());
    }

    /// Waits until the part took the session up from its keeper, so that a keeper that goes after this is one that went
    /// under the part.
    fn is_followed(&self) {
        self.daemon.within("the part follows the session", || {
            self.taken.count(self.session) > 0
        });
    }

    /// Kills the keeper, and the harness where it outlived it.
    fn both_are_killed(&self) {
        let reach: Reach = serde_json::from_slice(&self.own).expect("the reach reads");
        for process in [reach.keeper, self.record.harness] {
            kill(process);
            assert!(gone_within(process), "a killed process runs on");
        }
    }

    /// The end of the session that stands in the log, read anew from its first event.
    fn end(&self) -> Option<EndCause> {
        let stores = self.daemon.memory.0.lock();
        let tree = tree_of(&stores.unwrap_or_else(PoisonError::into_inner));
        let agent = AgentId::new(at(), [2; RANDOM_BYTES]);
        let all = of_kind(&self.daemon, "session.launched");
        let agent = all.first().and_then(|event| event.agent).unwrap_or(agent);
        let sessions = tree.sessions(agent);
        let record = sessions.iter().find(|one| one.id == self.session);
        record
            .expect("the session")
            .end
            .as_ref()
            .map(|end| end.cause)
    }

    /// The events of the end and of the resume, in the order of the log.
    fn moves(&self) -> Vec<String> {
        moves(&self.daemon.memory)
    }

    /// Whether a rule is asked of the hooks of the session, as of each that Hive launched.
    fn is_held(&self, part: &Launched) -> bool {
        let named = id_in(&self.folder);
        let versions = part.versions();
        versions.of(HARNESS, named.as_str()).is_some()
            && versions.tree(HARNESS, named.as_str()).is_some()
    }

    /// Waits until the part found the harness alive.
    fn runs_on(&self) {
        self.daemon.within("the part finds the harness alive", || {
            self.told.found() == [Harness::Runs(self.record.harness)]
        });
    }
}

/// The harness of the case runs, and nobody ends it but the test: the keeper still holds it.
fn harness_runs(case: &Case) -> bool {
    hive_testkit::fake::orphan::runs(case.record.harness).expect("the system tells it")
}

/// The stop is tried past the bound for as long as the harness runs, and is done as soon as the keeper answers. The
/// person is told once. The session is held as a launched one from the record of the stop to its end.
#[test]
fn a_stop_that_no_keeper_takes_takes_no_end_of_a_harness_that_runs_and_is_tried_until_it_is_done() {
    let case = Case::new("launched-part-runs-on", false);
    let part = case.starts();
    case.stops(&part);
    assert!(case.is_held(&part), "between the end and the resume");
    case.runs_on();
    assert_eq!(case.moves(), ["session.ended", "session.resumed"]);
    assert_eq!(case.end(), None, "a session that runs is shown as ended");
    assert!(case.is_held(&part), "after the resume");
    assert_eq!(left_pending(&case.folder), 1, "the stop is kept");
    // Another command has the part look again at once, long past the bound of a millisecond.
    case.stops(&part);
    case.daemon.within("the second stop is told too", || {
        case.told.found().len() == 2
    });
    let stops = of_kind(&case.daemon, "session.ended");
    let of: Vec<EventId> = case
        .told
        .of
        .lock()
        .expect("the list")
        .iter()
        .map(|told| told.stop)
        .collect();
    assert_eq!(
        of,
        [stops[0].id, stops[1].id],
        "each stop is told by its own event"
    );
    assert!(
        !case
            .daemon
            .diagnosed()
            .contains("is left to the next start")
    );
    assert!(harness_runs(&case));
    case.answers();
    case.daemon
        .within("the stop is done", || part.held().is_empty());
    assert!(!harness_runs(&case));
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    let stops = of_kind(&case.daemon, "session.ended");
    assert_eq!(stops.len(), 3, "{:?}", case.moves());
    assert_eq!(
        stops[2].actor, stops[0].actor,
        "the end is by who stopped it"
    );
    assert_eq!(left_pending(&case.folder), 0);
    assert!(
        !case.told.over.lock().expect("the list").is_empty(),
        "what was told goes"
    );
}

/// The person ends the harness by hand while the daemon runs, or while it does not, before the end was taken back or
/// after it, also where a clock that was set back since left that ahead of the time. In each order the end stands in the log once more or still, by the stop of the person, and only once.
#[test]
fn a_harness_that_ends_by_another_hand_leaves_the_stop_of_the_person_as_the_one_end() {
    for (told_first, daemon_runs) in [(true, true), (true, false), (false, true), (false, false)] {
        let of = format!("told first: {told_first}, the daemon runs: {daemon_runs}");
        let case = Case::new("launched-part-by-hand", !told_first);
        case.told.ahead.store(3_600_000, Ordering::SeqCst);
        let mut part = Some(case.starts());
        case.stops(part.as_ref().expect("a part"));
        if told_first {
            case.runs_on();
        } else {
            case.daemon
                .within("the part has the job in line", || case.told.waiting() > 0);
        }
        if !daemon_runs {
            drop(part.take());
        }
        kill(case.record.harness);
        assert!(
            gone_within(case.record.harness),
            "{of}: the harness runs on"
        );
        // The job of the part runs after the harness is gone, as where the writer was busy.
        case.told.later();
        let part = part.unwrap_or_else(|| case.starts());
        case.daemon
            .within("the session is let go", || part.held().is_empty());
        let ends = usize::from(told_first);
        case.daemon.within("the end stands", || {
            case.end() == Some(EndCause::Stopped {})
        });
        assert_eq!(recorded(&case.daemon, "session.resumed"), ends, "{of}");
        assert_eq!(
            recorded(&case.daemon, "session.ended"),
            1 + ends,
            "{of}: {:?}",
            case.moves()
        );
        let last = of_kind(&case.daemon, "session.ended")
            .pop()
            .expect("an end");
        assert!(
            matches!(last.actor, Some(Actor::Person { .. })),
            "{of}: {:?}",
            last.actor
        );
        let over = case.told.over.lock().expect("the list").clone();
        let stop = of_kind(&case.daemon, "session.ended").remove(0).id;
        assert!(over.contains(&stop), "{of}: what was told stays");
        // Nothing comes after it at a later start.
        drop(part);
        let last = case.starts();
        case.daemon
            .within("the last start holds nothing", || last.held().is_empty());
        assert_eq!(recorded(&case.daemon, "session.ended"), 1 + ends, "{of}");
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "{of}");
    }
}

/// The harness ends by the hand of the person and its keeper tells the part so: what the person was told goes with the end
/// at once, and not only at the next try of the stop.
#[test]
fn an_end_that_the_keeper_tells_takes_away_what_was_told() {
    let case = Case::new("launched-part-end-told", false);
    case.answers();
    let taken = Arc::new(Taken::default());
    let into = Arc::clone(&taken) as Arc<dyn Intake>;
    let mut part = part_into(case.home.folder(), &case.kit, into, 1);
    case.daemon.start(&mut part);
    case.daemon.within("the stream is followed", || {
        taken.count(case.session) == stream_lines(&case.folder).len()
    });
    let _ = busy_keeper(&case.folder);
    case.stops(&part);
    case.runs_on();
    // The thread that tries the stop writes nothing meanwhile.
    case.told.holds.store(true, Ordering::SeqCst);
    kill(case.record.harness);
    let stop = of_kind(&case.daemon, "session.ended").remove(0).id;
    case.daemon.within("what was told goes with the end", || {
        *case.told.over.lock().expect("the list") == [stop]
    });
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    case.told.holds.store(false, Ordering::SeqCst);
    case.daemon
        .within("the session is let go", || part.held().is_empty());
    assert_eq!(case.moves().len(), 3, "{:?}", case.moves());
}

/// A stop counts for what the person is told only once its record is kept: one that the log does not hold is no stop of
/// the session, though its command waits behind the first.
#[test]
fn a_stop_whose_record_is_not_kept_is_told_to_nobody() {
    let case = Case::new("launched-part-lost-stop", false);
    let part = case.starts();
    case.stops(&part);
    case.runs_on();
    // The record of this stop is written in another store than the one that the part reads.
    let asked = case.daemon.ask_in(
        &Memory::new(),
        &part,
        "sessions.stop",
        Some(case.session),
        &serde_json::json!({}),
    );
    asked.unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    // What the part finds next differs, so it is told, and of the stop that is kept.
    let without = Record {
        start: None,
        ..case.record
    };
    tree_left(&case.folder, &without);
    case.tells(&[Harness::Runs(case.record.harness), Harness::Unknown(None)]);
    let stop = of_kind(&case.daemon, "session.ended").remove(0).id;
    let told = case.told.of.lock().expect("the list").clone();
    assert!(told.iter().all(|told| told.stop == stop), "{told:?}");
    tree_left(&case.folder, &case.record);
    case.answers();
    case.daemon
        .within("the stop is done", || part.held().is_empty());
}

/// The harness is gone and its keeper answers nothing: the end stands at once, by the stop, and is no second one once the
/// keeper answers again. The session is held until then, since a process of its tree may run on.
#[test]
fn the_end_stands_once_the_harness_is_gone_though_its_keeper_answers_nothing() {
    let case = Case::new("launched-part-keeper-hangs", false);
    let mut harness = waiting();
    let runs = Harness::Runs(case.holds(&harness).harness);
    let part = case.starts();
    case.stops(&part);
    case.tells(&[runs]);
    assert!(harness.runs());
    drop(harness);
    case.daemon.within("the end stands", || {
        case.end() == Some(EndCause::Stopped {})
    });
    case.daemon.within("what was told goes", || {
        !case.told.over.lock().expect("the list").is_empty()
    });
    case.daemon.within("the stop is given up at its bound", || {
        case.daemon
            .diagnosed()
            .contains("is left to the next start")
    });
    assert!(case.is_held(&part));
    drop(part);
    case.answers();
    let last = case.starts_within(ACT_MOST);
    case.daemon
        .within("the stop is done", || last.held().is_empty());
    assert_eq!(recorded(&case.daemon, "session.ended"), 2);
    assert_eq!(case.told.found(), [runs]);
}

/// A daemon that is killed between the stop and its end, and starts again while the keeper still takes no ask, holds the
/// session as a launched one from its start on, finds the harness and says the same of it.
#[test]
fn a_daemon_that_starts_again_holds_the_session_and_finds_its_harness() {
    let case = Case::new("launched-part-found-again", false);
    let part = case.starts();
    case.stops(&part);
    case.runs_on();
    drop(part);
    case.told.of.lock().expect("the list").clear();
    let again = case.starts();
    assert!(case.is_held(&again), "from the start on");
    case.runs_on();
    assert!(case.is_held(&again));
    let stop = of_kind(&case.daemon, "session.ended").remove(0);
    let told = case.told.of.lock().expect("the list").clone();
    assert_eq!(told[0].stop, stop.id, "the item is that of the same stop");
    case.answers();
    case.daemon
        .within("the stop is done", || again.held().is_empty());
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
}

/// A job that waited until the session was let go writes nothing: no session that ended is taken for one that runs.
#[test]
fn what_the_part_found_counts_no_more_once_it_let_the_session_go() {
    let case = Case::new("launched-part-late-job", true);
    let part = case.starts();
    case.stops(&part);
    case.daemon
        .within("the part has the job in line", || case.told.waiting() > 0);
    case.answers();
    case.daemon
        .within("the stop is done", || part.held().is_empty());
    case.told.later();
    assert_eq!(case.told.found(), []);
    assert_eq!(case.moves(), ["session.ended"]);
}

/// The keeper and the harness end while no daemon runs. The next start lets the session go, and what the person was told
/// of it goes too, also that Hive does not know: nothing else would ever take that away. So it is where the thread that
/// takes the sessions up comes before the one that does the stop.
#[test]
fn a_start_that_finds_nothing_left_of_a_session_takes_away_what_was_told_of_it() {
    for (known, holds) in [(true, false), (false, false), (true, true), (false, true)] {
        let case = Case::new("launched-part-nothing-left", false);
        let harness = case.record.harness;
        let mut found = Harness::Runs(harness);
        if !known {
            let start = None;
            tree_left(
                &case.folder,
                &Record {
                    start,
                    ..case.record
                },
            );
            found = Harness::Unknown(Some(harness));
        }
        let part = case.starts();
        case.stops(&part);
        case.daemon
            .within("the person is told", || case.told.found() == [found]);
        drop(part);
        case.answers();
        case.both_are_killed();
        assert!(case.told.over.lock().expect("the list").is_empty());
        case.told.holds.store(holds, Ordering::SeqCst);
        let last = case.starts();
        case.daemon
            .within("the session is let go", || last.held().is_empty());
        case.told.holds.store(false, Ordering::SeqCst);
        let stop = of_kind(&case.daemon, "session.ended").remove(0);
        let over = case.told.over.lock().expect("the list").clone();
        assert_eq!(over.first(), Some(&stop.id), "known: {known}");
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "known: {known}");
        let ends = 1 + usize::from(known);
        assert_eq!(recorded(&case.daemon, "session.ended"), ends);
    }
}

/// A session goes on after a stop that failed, by a prompt of the person, and is lost later. The resume that Hive wrote
/// is none by hand in a terminal, so the loss is written, and the session does not stand as one that runs for ever.
#[test]
fn a_session_that_went_on_after_a_stop_that_failed_is_lost_as_any_other() {
    let case = Case::new("launched-part-lost-later", false);
    let part = case.starts();
    case.stops(&part);
    case.runs_on();
    case.asks(&part, "sessions.prompt", &text(COUNT));
    case.daemon
        .within("neither is kept", || left_pending(&case.folder) == 0);
    drop(part);
    case.answers();
    case.both_are_killed();
    let last = case.starts();
    case.daemon
        .within("the session is let go", || last.held().is_empty());
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// A log that takes nothing of what the part found has it said, and the part says it again at a later try.
#[test]
fn what_was_not_written_of_a_harness_is_told_again() {
    let mut case = Case::new("launched-part-told-again", false);
    let clock = Arc::new(SimulatedClock::new(at()));
    case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let passes = || clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
    case.told.refuses.store(true, Ordering::SeqCst);
    let part = case.starts();
    case.stops(&part);
    case.daemon.within("the part says that it is not told", || {
        case.daemon
            .diagnosed()
            .contains("is not told to the person yet")
    });
    assert_eq!(case.told.found(), []);
    case.daemon.within("it is told at each try", || {
        passes();
        case.told.refused.load(Ordering::SeqCst) > 3
    });
    let said = case.daemon.diagnosed();
    for words in ["is not told to the person yet", "is not done yet"] {
        assert_eq!(said.matches(words).count(), 1, "{words}: {said}");
    }
    case.told.refuses.store(false, Ordering::SeqCst);
    case.daemon.within("the part finds the harness alive", || {
        passes();
        case.told.found() == [Harness::Runs(case.record.harness)]
    });
    case.answers();
    case.daemon.within("the stop is done", || {
        passes();
        part.held().is_empty()
    });
}

/// A prompt of the person after the stop takes the stop back, and with it what the person was told, by that prompt. So it
/// does where its session takes the prompt no more than the stop.
#[test]
fn a_prompt_after_a_stop_that_was_not_done_takes_back_what_was_told_of_it() {
    let case = Case::new("launched-part-prompted-on", false);
    let part = case.starts_within(ACT_MOST);
    case.stops(&part);
    case.runs_on();
    // While the log does not take back what was told, the stop stays, so that no later try leaves the point behind.
    case.told.refuses.store(true, Ordering::SeqCst);
    case.asks(&part, "sessions.prompt", &text(COUNT));
    case.daemon
        .within("the part says why the prompt waits", || {
            let said = case.daemon.diagnosed();
            said.contains("a stop kept before it is not removed")
        });
    assert_eq!(left_pending(&case.folder), 2, "the stop and the prompt");
    case.told.refuses.store(false, Ordering::SeqCst);
    case.daemon.within("the stop is kept no more", || {
        left_pending(&case.folder) == 1
    });
    let prompted = of_kind(&case.daemon, "session.prompted")
        .pop()
        .expect("the prompt");
    let over = case.told.over.lock().expect("the list").clone();
    assert_eq!(over, [prompted.id]);
    case.answers();
    case.daemon.within("the prompt reaches the session", || {
        replays(&case.folder, COUNT) == 1 && left_pending(&case.folder) == 0
    });
    assert_eq!(case.end(), None);
    assert!(harness_runs(&case) && case.is_held(&part));
}

/// Where the record of the keeper names no start of the harness, nobody knows whether the process of that id is the
/// harness: the end stands, and the person is told that Hive does not know.
#[test]
fn a_harness_that_the_record_does_not_name_whole_is_told_as_unknown() {
    let case = Case::new("launched-part-unknown", false);
    let without = Record {
        start: None,
        ..case.record
    };
    tree_left(&case.folder, &without);
    let part = case.starts();
    case.stops(&part);
    case.daemon
        .within("the part says that it does not know", || {
            case.told.found() == [Harness::Unknown(Some(case.record.harness))]
        });
    assert_eq!(case.moves(), ["session.ended"]);
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    assert!(case.is_held(&part));
    drop(part);
    tree_left(&case.folder, &case.record);
    let part = case.starts();
    case.daemon.within("the part finds it by its start", || {
        case.told.found().last() == Some(&Harness::Runs(case.record.harness))
    });
    case.answers();
    case.daemon
        .within("the stop is done", || part.held().is_empty());
}

/// How the record of a harness that runs says too little of it, or nothing.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Short {
    /// It does not read.
    Unread,
    /// It does not read, and the keeper took its reach away.
    UnreadNoReach,
    /// It names no start of the harness.
    NoStart,
}

/// Where the record of a harness that runs on after its keeper does not say whether it runs, a start of the daemon lets
/// go of nothing: the session is held as a launched one from the start on, so that its rules hold its calls, the stop is
/// kept and tried on, the person is told that Hive does not know, and no process is ended by its id alone. So it is at
/// each start, until the harness is gone or a person took the damaged record away.
#[test]
fn a_session_whose_record_does_not_tell_is_held_over_each_start_and_its_stop_is_kept() {
    for short in [Short::Unread, Short::UnreadNoReach, Short::NoStart] {
        let case = Case::new("launched-part-short", false);
        let mut harness = waiting();
        let part = case.starts();
        case.stops(&part);
        case.runs_on();
        drop(part);
        case.answers();
        case.both_are_killed();
        let whole = case.holds(&harness);
        let tree = case.folder.join(TREE);
        let found = match short {
            Short::Unread | Short::UnreadNoReach => {
                std::fs::write(&tree, "{").expect("the record");
                Harness::Unknown(None)
            }
            Short::NoStart => {
                let start = None;
                tree_left(&case.folder, &Record { start, ..whole });
                Harness::Unknown(Some(whole.harness))
            }
        };
        if short == Short::UnreadNoReach {
            std::fs::remove_file(case.folder.join(REACH)).expect("the reach");
        }
        for start in 1..=2 {
            let of = format!("{short:?}, start {start}");
            case.told.of.lock().expect("the list").clear();
            let part = case.starts();
            assert!(case.is_held(&part), "{of}: at the start");
            case.tells(&[found]);
            assert!(case.is_held(&part), "{of}: after the first try");
            assert!(harness.runs(), "{of}: a process is ended by its id alone");
            assert_eq!(left_pending(&case.folder), 1, "{of}: the stop is kept");
            assert!(case.told.over.lock().expect("the list").is_empty(), "{of}");
        }
        let part = case.starts();
        case.tells(&[found]);
        drop(harness);
        if matches!(short, Short::Unread | Short::UnreadNoReach) {
            assert!(case.is_held(&part));
            std::fs::remove_file(&tree).expect("the record");
        }
        case.lets_go(&part);
        let stop = of_kind(&case.daemon, "session.ended").remove(0).id;
        let over = case.told.over.lock().expect("the list").clone();
        assert_eq!(over.first(), Some(&stop), "{short:?}: what was told stays");
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "{short:?}");
        assert!(!case.folder.join(KEPT).exists(), "{short:?}");
    }
}

/// The part knows the harness of a session from its launch or from the start of the daemon on. Where another hand takes
/// the record away, damages it or has it name another process, Hive ends nothing and names nothing, and lets the session
/// go no more than before. With the record of the keeper in its place again, the stop is done.
#[test]
fn a_record_that_another_hand_changed_has_nothing_ended_and_no_session_let_go() {
    for how in ["removed", "damaged", "of another process"] {
        let case = Case::new("launched-part-changed", false);
        let mut harness = waiting();
        let mut other = waiting();
        case.answers();
        let record = case.holds(&harness);
        // The clock stands, so that the part looks at nothing but by the stop.
        let clock = Arc::new(SimulatedClock::new(at()));
        let mut case = case;
        case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let part = case.starts();
        case.is_followed();
        case.both_are_killed();
        let tree = case.folder.join(TREE);
        match how {
            "removed" => std::fs::remove_file(&tree).expect("the record"),
            "damaged" => std::fs::write(&tree, "{").expect("the record"),
            _ => tree_left(&case.folder, &other.record(case.record)),
        }
        case.stops(&part);
        let passes =
            || clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
        case.daemon
            .within("the part says that it does not know", || {
                passes();
                case.told.found() == [Harness::Unknown(None)]
            });
        for _ in 0..200 {
            passes();
        }
        assert!(case.is_held(&part), "{how}");
        assert!(harness.runs() && other.runs(), "{how}: a process is ended");
        assert_eq!(left_pending(&case.folder), 1, "{how}: the stop is kept");
        tree_left(&case.folder, &record);
        case.daemon.within("the stop is done", || {
            passes();
            part.held().is_empty()
        });
        assert!(!harness.runs(), "{how}: the harness runs on");
        assert!(other.runs(), "{how}: another process is ended");
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "{how}");
    }
}

/// The keeper is killed and its harness lives on, on each system: the stop ends that harness, and is not left to the next
/// start of the daemon. The clock stands, so that nothing but the stop looks at what was left.
#[test]
fn a_stop_ends_a_harness_that_outlived_its_keeper() {
    let mut case = Case::new("launched-part-outlived", false);
    case.answers();
    let mut harness = waiting();
    case.holds(&harness);
    let clock = Arc::new(SimulatedClock::new(at()));
    case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let part = case.starts();
    case.is_followed();
    case.both_are_killed();
    assert!(harness.runs(), "the harness lives before the stop");
    case.stops(&part);
    case.daemon
        .within("the stop ends the harness", || !harness.runs());
    case.daemon.within("the stop is done", || {
        clock.advance(hive_core::time::Duration::from_millis(100).expect("a duration"));
        part.held().is_empty()
    });
    assert_eq!(
        case.told.found(),
        [],
        "the person is told of a harness that Hive ended"
    );
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    assert!(!case.folder.join(KEPT).exists());
}

/// The hook of a harness that a stop did not reach says that the session ends, and its process runs on. That end is
/// taken back at the next try as the first one was, and the person is told nothing a second time.
#[test]
fn an_end_that_the_harness_tells_is_taken_back_for_as_long_as_it_runs() {
    let case = Case::new("launched-part-says-end", false);
    let part = case.starts();
    case.stops(&part);
    case.runs_on();
    case.daemon
        .within("the end is taken back", || case.moves().len() == 2);
    let named = id_in(&case.folder);
    hook(
        &case.daemon,
        &part,
        &named,
        "SessionEnd",
        r#","reason":"other""#,
    );
    case.daemon
        .within("the end of the harness is taken back", || {
            case.moves()
                == [
                    "session.ended",
                    "session.resumed",
                    "session.ended",
                    "session.resumed",
                ]
        });
    assert_eq!(case.end(), None, "a session that runs is shown as ended");
    assert!(harness_runs(&case) && case.is_held(&part));
    assert_eq!(case.told.found(), [Harness::Runs(case.record.harness)]);
    case.answers();
    case.lets_go(&part);
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
}

/// The bound of a stop counts from when its harness was found gone, and not from the stop: until then the stop is tried
/// on, however long that is. The clock goes on by ten seconds at each look of the test, so by less than the bound in one
/// pause of the part, and a bound that was over before the harness ended would show at the first try after it.
#[test]
fn the_bound_of_a_stop_counts_from_the_end_of_its_harness() {
    const MOST: u64 = 180_000;
    const STEP: u64 = 10_000;
    let mut case = Case::new("launched-part-counts", false);
    let harness = waiting();
    let runs = Harness::Runs(case.holds(&harness).harness);
    let clock = Arc::new(SimulatedClock::new(at()));
    case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let passes = |millis| {
        clock.advance(hive_core::time::Duration::from_millis(millis).expect("a duration"));
    };
    let part = case.starts_within(MOST);
    case.stops(&part);
    case.tells(&[runs]);
    let left = || {
        case.daemon
            .diagnosed()
            .contains("is left to the next start")
    };
    let since = |then| {
        let passed = clock.now().since(then);
        passed.map_or(0, |passed| passed.as_millis())
    };
    // Each try is told, so the tries until twice the bound is over are counted by a log that takes none.
    case.told.refuses.store(true, Ordering::SeqCst);
    let mut tries = 0;
    while since(at()) <= 2 * MOST {
        tries += 1;
        case.daemon.within("the stop is tried again", || {
            passes(STEP);
            case.told.refused.load(Ordering::SeqCst) >= tries
        });
    }
    assert!(tries > 1, "the stop is tried once");
    assert!(!left(), "a stop is given up while its harness runs");
    case.told.refuses.store(false, Ordering::SeqCst);
    drop(harness);
    let gone = clock.now();
    case.daemon.within("the end stands", || {
        passes(STEP);
        !case.told.over.lock().expect("the list").is_empty()
    });
    case.daemon.within("the stop is given up at its bound", || {
        passes(STEP);
        left()
    });
    let passed = since(gone);
    assert!(passed >= MOST, "given up after {passed} ms");
    drop(part);
    case.answers();
}

/// The whole folder of a session is removed while its harness runs. That is no end of it: the session stays held with its
/// rules, the stop of the person is told as one that was not carried out, and once the harness ended the session is let
/// go. The clock stands but for the tries.
#[test]
fn a_session_whose_folder_is_gone_is_held_until_its_harness_ended() {
    let mut case = Case::new("launched-part-no-folder", false);
    case.answers();
    let mut harness = waiting();
    case.holds(&harness);
    let clock = Arc::new(SimulatedClock::new(at()));
    case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let named = id_in(&case.folder);
    let part = case.starts();
    case.is_followed();
    case.both_are_killed();
    std::fs::remove_dir_all(&case.folder).expect("the folder of the session");
    case.stops(&part);
    let passes = || {
        clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
    };
    case.daemon
        .within("the part says that it does not know", || {
            passes();
            case.told.found() == [Harness::Unknown(None)]
        });
    for _ in 0..200 {
        passes();
    }
    assert!(harness.runs(), "a process is ended by a guess");
    let versions = part.versions();
    assert!(versions.of(HARNESS, named.as_str()).is_some(), "its rules");
    assert_eq!(part.held(), [case.session]);
    assert!(case.told.over.lock().expect("the list").is_empty());
    drop(harness);
    case.daemon.within("the session is let go", || {
        passes();
        part.held().is_empty()
    });
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    assert!(!case.told.over.lock().expect("the list").is_empty());
}

/// The part that launched a session knows its harness from the launch on, and needs no start for it: the whole folder is
/// removed under the keeper and the harness that run, the stop finds no keeper, and the session stays held until the
/// harness ended. Windows removes no folder whose files a process holds open.
#[cfg(unix)]
#[test]
fn the_part_that_launched_a_session_holds_it_though_its_folder_is_gone() {
    let home = Home::new("launched-part-launched").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    let read = |name: &str| std::fs::read(folder.join(name)).expect("what the keeper wrote");
    let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach reads");
    let record: Record = serde_json::from_slice(&read(TREE)).expect("the record reads");
    std::fs::remove_dir_all(&folder).expect("the folder of the session");
    let nothing = serde_json::json!({});
    let asked = daemon.ask(&launched, "sessions.stop", Some(session), &nothing);
    asked.unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    daemon.within("the stop is not done", || {
        daemon
            .diagnosed()
            .contains("is not done yet: its harness may still run")
    });
    let runs = hive_testkit::fake::orphan::runs(record.harness);
    assert!(runs.expect("the system tells it"), "the harness ended");
    assert_eq!(launched.held(), [session]);
    for process in [reach.keeper, record.harness] {
        kill(process);
        assert!(gone_within(process), "a killed process runs on");
    }
    daemon.within("the session is let go", || launched.held().is_empty());
}
