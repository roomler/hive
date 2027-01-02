//! A stop that is recorded and that no keeper carries out: the part looks at the harness itself, has the end taken back
//! and the person told where it runs, tries on for as long as it may run, and has the end stand again, once, whoever
//! ended the harness and whenever the daemon was killed. All the while the session is held as a launched one.

use hive::daemon::inbox::uninterrupted::{Became, NotInterrupted};
use hive::daemon::inbox::unstopped::{Harness, NotStopped, Still};
use hive_core::event::session::Resumed;
use hive_testkit::fake::orphan::kill;

use super::*;

/// A writer that keeps what the part says of the stops that it could not carry out, and takes the end of a session that
/// runs back as the hub does.
pub(super) struct Told {
    memory: Arc<Memory>,
    pub(super) of: Mutex<Vec<NotStopped>>,
    pub(super) over: Mutex<Vec<EventId>>,
    /// What the part said of the interrupts that did not arrive, and those that it said arrived.
    interrupts: Mutex<Vec<(EventId, Became)>>,
    arrived: Mutex<Vec<EventId>>,
    /// Whether what the part says is written only once the test runs [`Told::later`].
    waits: bool,
    later: Mutex<Vec<(NotStopped, Still)>>,
    /// Whether the log takes nothing of it, and how often it did not.
    pub(super) refuses: AtomicBool,
    refused: AtomicUsize,
    /// Whether a job of the thread that does the commands of a session waits, while the others go on.
    holds: AtomicBool,
    /// Whether the writer takes no job of that thread.
    pub(super) loses: AtomicBool,
    /// How many milliseconds after now the resume stands, as where the clock was set back since.
    ahead: AtomicU64,
}

impl Told {
    pub(super) fn before(memory: &Arc<Memory>, waits: bool) -> Arc<Self> {
        Arc::new(Self {
            memory: Arc::clone(memory),
            of: Mutex::default(),
            over: Mutex::default(),
            interrupts: Mutex::default(),
            arrived: Mutex::default(),
            waits,
            later: Mutex::default(),
            refuses: AtomicBool::new(false),
            refused: AtomicUsize::new(0),
            holds: AtomicBool::new(false),
            loses: AtomicBool::new(false),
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
    pub(super) fn later(&self) {
        for (told, still) in std::mem::take(&mut *self.later.lock().expect("the list")) {
            self.takes(told, still);
        }
    }

    /// What the part found of the harness, in the order in which it said it.
    pub(super) fn found(&self) -> Vec<Harness> {
        let told = self.of.lock().expect("the list");
        told.iter().map(|told| told.harness).collect()
    }

    /// How many jobs wait.
    pub(super) fn waiting(&self) -> usize {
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
        if by_session && self.loses.load(Ordering::SeqCst) {
            return Err(NotWritten::Lost);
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

    fn not_interrupted(&self, told: NotInterrupted) -> Result<(), NotWritten> {
        if self.refuses.load(Ordering::SeqCst) {
            self.refused.fetch_add(1, Ordering::SeqCst);
            return Err(NotWritten::Lost);
        }
        let mut interrupts = self.interrupts.lock().expect("the list");
        interrupts.push((told.interrupt, told.became));
        Ok(())
    }

    fn interrupt_over(&self, _: SessionId, _: AgentId, cause: EventId) -> Result<(), NotWritten> {
        self.arrived.lock().expect("the list").push(cause);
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
    session: SessionId,
    folder: PathBuf,
    record: Record,
    /// What the parts of the case took of the streams.
    taken: Arc<Taken>,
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
        Self::of(name, waits, turns(4))
    }

    /// The same of a session that takes these steps.
    fn of(name: &str, waits: bool, steps: Vec<Step>) -> Self {
        let home = Home::new(name).expect("a folder");
        let ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, steps);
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
            session,
            folder,
            record,
            taken: Arc::new(Taken::default()),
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

    /// Waits until the part said that the last end in the log takes away what the person was told, which it says last.
    fn goes_with_its_end(&self) {
        self.daemon
            .within("what was told goes with the end that stands", || {
                let end = of_kind(&self.daemon, "session.ended").pop();
                let over = self.told.over.lock().expect("the list");
                end.is_some_and(|end| over.last() == Some(&end.id))
            });
    }

    /// The process of the keeper.
    fn keeper(&self) -> u32 {
        let reach: Reach = serde_json::from_slice(&self.own).expect("the reach reads");
        reach.keeper
    }

    /// Has the daemon go by a clock that the test moves by hand.
    fn by_hand(&mut self) -> Arc<SimulatedClock> {
        let clock = Arc::new(SimulatedClock::new(at()));
        self.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        clock
    }

    /// Waits until nothing runs on of the parts that the case started and dropped, whose keeper takes no ask. The stop of a
    /// part waits for the thread of its commands and not for the one that takes a session up: that one asks the keeper on
    /// for a moment, reads the folder for it, and would follow a keeper that answers again, while the test already makes the
    /// next state there. Each thread of a part holds what the part takes the streams into.
    fn nothing_runs_on(&self) {
        self.daemon.within("nothing of a dropped part runs", || {
            Arc::strong_count(&self.taken) == 1
        });
    }

    /// Kills the keeper, and the harness where it outlived it. A killed keeper leaves its reach, and the test goes on with
    /// that: where it is gone, something else of the test took it away.
    fn both_are_killed(&self) {
        for process in [self.keeper(), self.record.harness] {
            kill(process);
            assert!(gone_within(process), "a killed process runs on");
        }
        assert!(
            self.folder.join(REACH).exists(),
            "the reach of a killed keeper is gone: where a part was dropped before, look at Case::nothing_runs_on"
        );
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

/// Moves `clock` on by a second.
fn passes(clock: &SimulatedClock) {
    clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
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
    // The take-up may have let the session go, and the stop then finds that at its next try.
    case.daemon.within("the stop is kept no longer", || {
        left_pending(&case.folder) == 0
    });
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

/// The harness is gone and its keeper answers nothing: the end stands at once, by the stop. The session is held until the
/// bound of the stop, since a process of its tree may run on. Then the keeper is ended, by its id and its start, and the
/// session is let go. A keeper that recorded no start of itself is not ended by its id alone: the stop is left, the session
/// is held, and the stop is done once the keeper answers.
#[test]
fn a_keeper_that_answers_nothing_once_its_harness_is_gone_is_ended_at_the_bound_of_the_stop() {
    for named in [true, false] {
        let case = Case::new("launched-part-keeper-hangs", false);
        let mut harness = waiting();
        let runs = Harness::Runs(case.holds(&harness).harness);
        let record = harness.record(case.record);
        let keeper_start = record.keeper_start.filter(|_| named);
        tree_left(
            &case.folder,
            &Record {
                keeper_start,
                ..record
            },
        );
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
        if named {
            case.lets_go(&part);
            assert!(gone_within(case.keeper()), "the keeper runs on");
            assert!(!case.folder.join(KEPT).exists());
        } else {
            case.daemon.within("the stop is given up at its bound", || {
                case.daemon
                    .diagnosed()
                    .contains("is left to the next start")
            });
            let runs = hive_testkit::fake::orphan::runs(case.keeper());
            assert!(
                runs.expect("the system tells it"),
                "a process is ended by its id alone"
            );
            assert!(case.is_held(&part));
            drop(part);
            case.answers();
            let last = case.starts_within(ACT_MOST);
            case.daemon
                .within("the stop is done", || last.held().is_empty());
        }
        assert_eq!(recorded(&case.daemon, "session.ended"), 2);
        assert_eq!(case.told.found(), [runs]);
    }
}

/// A keeper is gone without a word while its harness runs on, and nobody stopped the session: no end of it is written for as
/// long as the harness runs or may run, whether the keeper goes under the daemon or before its start. Once the harness is
/// gone the session is lost, as any other.
#[test]
fn a_session_whose_keeper_went_is_lost_only_once_its_harness_is_gone() {
    for before in [false, true] {
        let mut case = Case::new("launched-part-keeper-went", false);
        case.answers();
        let mut harness = waiting();
        // Nothing is ended by the id alone, so the harness outlives the start as well.
        let record = harness.record(case.record);
        tree_left(
            &case.folder,
            &Record {
                start: None,
                ..record
            },
        );
        let clock = case.by_hand();
        if before {
            case.both_are_killed();
        }
        let part = case.starts();
        if !before {
            case.is_followed();
            case.both_are_killed();
        }
        case.daemon
            .within("the part says why it writes no end", || {
                passes(&clock);
                let said = case.daemon.diagnosed();
                said.contains("so the session is kept and asked again")
                    || (!before && said.contains("its harness runs or may run"))
            });
        for _ in 0..200 {
            passes(&clock);
        }
        assert_eq!(recorded(&case.daemon, "session.ended"), 0, "{before}");
        assert!(harness.runs() && case.is_held(&part));
        // It goes on, so its loss is no earlier than that.
        let on = clock.now();
        let after = on.since(at()).expect("a later time").as_millis();
        let prompt = r#","prompt":"Go on.""#;
        let of = id_in(&case.folder);
        let versions = part.versions();
        hook_after(
            &case.daemon,
            versions,
            after,
            &of,
            "UserPromptSubmit",
            prompt,
        );
        drop(harness);
        case.daemon.within("the end is written", || {
            passes(&clock);
            case.end() == Some(EndCause::Lost {})
        });
        case.goes_with_its_end();
        let end = of_kind(&case.daemon, "session.ended").remove(0);
        assert_eq!(end.at, on, "{before}: the loss is not at its last sign");
    }
}

/// An end that nobody asked for takes away what the person was told as well, of an interrupt for one: that of a harness
/// that ends while the part follows it, which the part writes, and the one that a hook of the harness told before.
#[test]
fn an_end_by_itself_takes_away_what_the_person_was_told() {
    for hooked in [false, true] {
        let case = Case::new("launched-part-own-over", false);
        case.answers();
        let part = case.starts_within(ACT_MOST);
        case.is_followed();
        if hooked {
            let of = id_in(&case.folder);
            hook(
                &case.daemon,
                &part,
                &of,
                "SessionEnd",
                r#","reason":"other""#,
            );
        }
        assert!(case.told.over.lock().expect("the list").is_empty());
        kill(case.record.harness);
        case.goes_with_its_end();
        assert_eq!(recorded(&case.daemon, "session.ended"), 1, "{hooked}");
    }
}

/// The keeper went while a stop was meant, and a prompt of the person took that stop back and reached nobody. Once the
/// harness is gone the end of the session is written all the same.
#[test]
fn a_session_whose_stop_was_taken_back_is_lost_once_its_harness_is_gone() {
    let mut case = Case::new("launched-part-taken-back", false);
    case.answers();
    let harness = waiting();
    let runs = Harness::Runs(case.holds(&harness).harness);
    let clock = case.by_hand();
    let part = case.starts_within(ACT_MOST);
    case.is_followed();
    let _ = busy_keeper(&case.folder);
    case.stops(&part);
    case.tells(&[runs]);
    case.both_are_killed();
    // No try of the stop comes while the clock stands.
    case.asks(&part, "sessions.prompt", &text(COUNT));
    case.daemon.within("the stop is taken back", || {
        !case.told.over.lock().expect("the list").is_empty()
    });
    case.daemon
        .within("the part says why it writes no end", || {
            // The follower asks a keeper that closed its ask again after a pause by this clock.
            passes(&clock);
            case.daemon
                .diagnosed()
                .contains("its harness runs or may run")
        });
    assert_eq!(case.end(), None);
    drop(harness);
    case.daemon.within("the end is written", || {
        passes(&clock);
        case.end() == Some(EndCause::Lost {})
    });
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
        case.nothing_runs_on();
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
    case.nothing_runs_on();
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
    let clock = case.by_hand();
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
        passes(&clock);
        case.told.refused.load(Ordering::SeqCst) > 3
    });
    let said = case.daemon.diagnosed();
    for words in ["is not told to the person yet", "is not done yet"] {
        assert_eq!(said.matches(words).count(), 1, "{words}: {said}");
    }
    case.told.refuses.store(false, Ordering::SeqCst);
    case.daemon.within("the part finds the harness alive", || {
        passes(&clock);
        case.told.found() == [Harness::Runs(case.record.harness)]
    });
    case.answers();
    case.daemon.within("the stop is done", || {
        passes(&clock);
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
    // Its file goes with that of the prompt, and says until then that the stop was taken back.
    case.daemon.within("the stop is none any more", || {
        let kept = pending_files(&case.folder);
        let kept = kept.iter().filter_map(|path| std::fs::read(path).ok());
        kept.filter_map(|kept| serde_json::from_slice(&kept).ok())
            .any(|kept| matches!(kept, Pending::TakenBack { .. }))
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
        case.nothing_runs_on();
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

/// A port in the place of the keeper's that takes each ask and says nothing, until it lets all of them go.
struct Mute(Arc<Mutex<Option<Vec<TcpStream>>>>);

impl Mute {
    fn in_place_of(case: &Case) -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let mut reach: Reach = serde_json::from_slice(&case.own).expect("the reach reads");
        reach.port = listener.local_addr().expect("the port's address").port();
        let asks = Arc::new(Mutex::new(Some(Vec::new())));
        let held = Arc::clone(&asks);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Some(asks) = held.lock().expect("the asks").as_mut() {
                    asks.push(stream);
                }
            }
        });
        let reach = serde_json::to_vec(&reach).expect("JSON");
        std::fs::write(case.folder.join(REACH), reach).expect("the reach");
        Self(asks)
    }

    /// How many asks it holds.
    fn asks(&self) -> usize {
        self.0
            .lock()
            .expect("the asks")
            .as_ref()
            .map_or(0, Vec::len)
    }

    /// Closes each ask unanswered, and each that comes from now on.
    fn lets_go(&self) {
        drop(self.0.lock().expect("the asks").take());
    }
}

/// The part shuts while it asks the keeper of a session that it takes up, and the keeper is killed before that ask ends.
/// The part does nothing more then: what the keeper left is there for the next start, which ends it.
#[test]
fn a_part_that_shut_while_it_asked_a_keeper_changes_nothing_of_its_session() {
    let case = Case::new("launched-part-shut-asking", false);
    let mut harness = waiting();
    case.holds(&harness);
    let port = Mute::in_place_of(&case);
    let taken = Arc::clone(&case.taken);
    let mut part = part_with(every_seam(case.home.folder()), taken, helper(&case.kit, 1));
    case.daemon.start(&mut part);
    // One asks for the stream, and the other hands over what the stream is searched by.
    case.daemon
        .within("both threads of the part ask", || port.asks() == 2);
    drop(part);
    case.both_are_killed();
    port.lets_go();
    case.nothing_runs_on();
    let look = "look at Attacher::take_up in crates/hive/src/daemon/launched/part.rs";
    assert!(
        case.folder.join(REACH).exists(),
        "the reach is gone: {look}"
    );
    assert!(harness.runs(), "the harness is ended: {look}");
    let part = case.starts();
    case.lets_go(&part);
    assert!(!harness.runs(), "the next start ends no harness");
    assert_eq!(case.end(), Some(EndCause::Lost {}));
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
        assert!(gone_within(harness.0.id()), "{how}: the harness runs on");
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
    let clock = case.by_hand();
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
    let clock = case.by_hand();
    let part = case.starts_within(MOST);
    case.stops(&part);
    case.tells(&[runs]);
    let goes_on = || {
        clock.advance(hive_core::time::Duration::from_millis(STEP).expect("a duration"));
    };
    let since = |then| {
        let passed = clock.now().since(then);
        passed.map_or(0, |passed| passed.as_millis())
    };
    let bound = || case.daemon.diagnosed().contains("the keeper is ended");
    // Each try is told, so the tries until twice the bound is over are counted by a log that takes none.
    case.told.refuses.store(true, Ordering::SeqCst);
    let mut tries = 0;
    while since(at()) <= 2 * MOST {
        tries += 1;
        case.daemon.within("the stop is tried again", || {
            goes_on();
            case.told.refused.load(Ordering::SeqCst) >= tries
        });
    }
    assert!(tries > 1, "the stop is tried once");
    assert!(!bound(), "a keeper is ended while its harness runs");
    case.told.refuses.store(false, Ordering::SeqCst);
    drop(harness);
    let gone = clock.now();
    case.daemon.within("the end stands", || {
        goes_on();
        !case.told.over.lock().expect("the list").is_empty()
    });
    case.daemon.within("the bound of the stop comes", || {
        goes_on();
        bound()
    });
    let passed = since(gone);
    assert!(passed >= MOST, "ended after {passed} ms");
    case.daemon.within("the session is let go", || {
        goes_on();
        part.held().is_empty()
    });
}

/// The whole folder of a session is removed while its harness runs, and the person stops the session. The part writes what
/// it knows of the session there again, and the stop ends the harness. Where the record names no start of the harness,
/// nothing is ended by its id alone: the session stays held with its rules, also over a start of the daemon, and the
/// person is told, until the harness ended. So it is where the folder goes after the stop, which is then kept anew.
#[test]
fn a_stop_ends_the_harness_of_a_session_whose_folder_is_gone() {
    for (named, stopped_first) in [(true, false), (false, false), (false, true)] {
        let of = format!("named: {named}, stopped first: {stopped_first}");
        let mut case = Case::new("launched-part-no-folder", false);
        case.answers();
        let mut harness = waiting();
        let record = harness.record(case.record);
        let start = record.start.filter(|_| named);
        tree_left(&case.folder, &Record { start, ..record });
        let clock = case.by_hand();
        let rules = id_in(&case.folder);
        let part = case.starts();
        case.is_followed();
        case.both_are_killed();
        let unknown = Harness::Unknown(Some(record.harness));
        if stopped_first {
            case.stops(&part);
            case.tells(&[unknown]);
        }
        std::fs::remove_dir_all(&case.folder).expect("the folder of the session");
        if !stopped_first {
            case.stops(&part);
        }
        if named {
            case.daemon.within("the session is let go", || {
                passes(&clock);
                part.held().is_empty()
            });
            assert!(gone_within(harness.0.id()), "the harness runs on");
        } else {
            case.daemon.within("the folder is written again", || {
                passes(&clock);
                let said = case.daemon.diagnosed();
                case.told.found() == [unknown] && said.contains("is written there again")
            });
            assert_eq!(left_pending(&case.folder), 1, "{of}: the stop is kept");
            drop(part);
            let tries = || case.daemon.diagnosed().matches("is not done yet").count();
            let before = tries();
            let part = case.starts();
            case.daemon.within("the next start tries the stop too", || {
                passes(&clock);
                tries() > before
            });
            for _ in 0..200 {
                passes(&clock);
            }
            assert!(harness.runs(), "a process is ended by its id alone");
            let versions = part.versions();
            assert!(versions.of(HARNESS, rules.as_str()).is_some(), "its rules");
            assert_eq!(part.held(), [case.session]);
            assert!(case.told.over.lock().expect("the list").is_empty());
            drop(harness);
            case.daemon.within("the session is let go", || {
                passes(&clock);
                part.held().is_empty()
            });
        }
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "{of}");
        assert!(!case.told.over.lock().expect("the list").is_empty());
    }
}

/// The folder of a session and its harness are both gone as the person stops it: nothing runs that the part would have to
/// know again, so it writes nothing there, and the session is let go.
#[test]
fn nothing_is_written_again_of_a_session_whose_harness_went_with_its_folder() {
    let mut case = Case::new("launched-part-both-gone", false);
    case.answers();
    let harness = waiting();
    case.holds(&harness);
    let clock = case.by_hand();
    let part = case.starts();
    case.is_followed();
    case.both_are_killed();
    std::fs::remove_dir_all(&case.folder).expect("the folder of the session");
    drop(harness);
    case.stops(&part);
    case.daemon.within("the session is let go", || {
        passes(&clock);
        part.held().is_empty()
    });
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    let said = case.daemon.diagnosed();
    assert!(!said.contains("is written there again"), "{said}");
    assert!(!case.folder.join(KEPT).exists());
}

/// The part that launched a session knows its harness from the launch on, and needs no start for it: the whole folder is
/// removed under the keeper and the harness that run, and the stop ends both all the same. Windows removes no folder whose
/// files a process holds open.
#[cfg(unix)]
#[test]
fn the_part_that_launched_a_session_stops_it_though_its_folder_is_gone() {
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
    daemon.within("the session is let go", || launched.held().is_empty());
    for process in [record.harness, reach.keeper] {
        assert!(gone_within(process), "a process of the session runs on");
    }
}

/// A record that does not read, or that names its harness by no start while a process holds its id, is that of a harness
/// that may run, until the system was started since it was written: then nothing of it runs, and a start of the daemon
/// lets the session go, with its end.
#[test]
fn a_record_that_names_no_harness_holds_no_session_over_a_start_of_the_system() {
    let mut other = waiting();
    for reads in [true, false] {
        let case = Case::new("launched-part-older", false);
        case.answers();
        case.both_are_killed();
        let waits = if reads {
            let record = other.record(case.record);
            tree_left(
                &case.folder,
                &Record {
                    start: None,
                    ..record
                },
            );
            "names by no start"
        } else {
            std::fs::write(case.folder.join(TREE), "").expect("the record");
            "until that file is removed"
        };
        a_start_of_the_system_lets_it_go(&case, waits, other.0.id());
    }
    assert!(other.runs(), "a process is ended by its id alone");
}

/// The part of the case holds its session, which its log says with the words `waits`, until the record is older than the
/// system's start. The system then gave the id of the keeper to the process `other`, which holds nothing up.
fn a_start_of_the_system_lets_it_go(case: &Case, waits: &str, other: u32) {
    let part = case.starts();
    case.daemon
        .within("the part says why it holds the session", || {
            case.daemon.diagnosed().contains(waits)
        });
    assert!(case.is_held(&part) && case.end().is_none());
    drop(part);
    reach_left(&case.folder, other);
    is_of_long_ago(&case.folder);
    let part = case.starts();
    case.lets_go(&part);
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// Has what the keeper left in `folder` be written long before the system started.
fn is_of_long_ago(folder: &Path) {
    for path in [folder.join(TREE), folder.join(REACH)] {
        let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) else {
            continue;
        };
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        file.set_modified(long_ago).expect("the time of the file");
    }
}

/// What a record of the tree tells of the harness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tells {
    /// Its id and its start.
    All,
    /// Its id alone, as one of an earlier build.
    NoStart,
    /// Nothing: it does not read.
    Nothing,
}

/// A clock that was put forward makes each record look older than the start of the system. The keeper is asked first all
/// the same, whatever the record tells: one that answers has its session held and followed, and a stop ends it.
#[test]
fn a_keeper_that_answers_holds_its_session_whatever_the_age_of_the_record() {
    for tells in [Tells::All, Tells::NoStart, Tells::Nothing] {
        let mut case = Case::new("launched-part-answers-older", false);
        case.answers();
        match tells {
            Tells::All => {}
            Tells::NoStart => {
                let record = Record {
                    start: None,
                    keeper_start: None,
                    ..case.record
                };
                tree_left(&case.folder, &record);
            }
            Tells::Nothing => std::fs::write(case.folder.join(TREE), "").expect("the record"),
        }
        let years = hive_core::time::Duration::from_millis(100 * 365 * 86_400_000);
        let ahead = SystemClock
            .now()
            .checked_add(years.expect("a duration"))
            .expect("a time");
        let clock = Arc::new(SimulatedClock::new(ahead));
        case.daemon.clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let part = case.starts();
        case.daemon.within("the session is taken up or let go", || {
            case.taken.count(case.session) > 0 || part.held().is_empty()
        });
        assert!(
            harness_runs(&case) && case.is_held(&part) && case.end().is_none(),
            "{tells:?}: a session whose keeper answers is let go: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
        );
        case.stops(&part);
        case.daemon.within("the session is let go", || {
            passes(&clock);
            part.held().is_empty()
        });
        assert!(!harness_runs(&case), "{tells:?}");
        assert_eq!(case.end(), Some(EndCause::Stopped {}), "{tells:?}");
    }
}

/// The age of a record that names its harness with its start says nothing, also once the keeper is gone: a start ends that
/// harness as it ends that of a new record, and lets the session go only then.
#[test]
fn a_harness_that_its_record_names_is_ended_whatever_the_age_of_the_record() {
    let case = Case::new("launched-part-named-older", false);
    case.answers();
    let harness = waiting();
    case.holds(&harness);
    case.both_are_killed();
    is_of_long_ago(&case.folder);
    let part = case.starts();
    case.lets_go(&part);
    assert!(
        gone_within(harness.0.id()),
        "a session whose harness runs is let go: look at end_left_tree in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// The keeper and the harness of a session went while no daemon ran, and another program listens on the port of the keeper
/// since and says nothing that a keeper says. The next start lets the session go, and does not ask that program for good.
#[test]
fn a_keeper_that_is_gone_holds_no_session_though_another_program_has_its_port() {
    let mut case = Case::new("launched-part-port-taken", false);
    case.both_are_killed();
    let clock = case.by_hand();
    let part = case.starts();
    case.daemon.within(
        "the session is let go: look at Attacher::take_up in crates/hive/src/daemon/launched/part.rs",
        || {
            passes(&clock);
            part.held().is_empty()
        },
    );
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// The harness of such a session left a process in its group. The next start ends that process too, which it knows as one of
/// the session by the keeper alone that the reach names.
#[test]
fn what_a_harness_left_is_ended_though_another_program_has_the_port_of_its_keeper() {
    let mut steps = turns(4);
    steps.insert(1, Step::Orphan { new_session: false });
    let mut case = Case::of("launched-part-port-group", false, steps);
    let orphans = Orphans::of(&case.kit);
    let orphan = the_orphan(&orphans);
    case.both_are_killed();
    let clock = case.by_hand();
    let part = case.starts();
    case.daemon.within("the session is let go", || {
        passes(&clock);
        part.held().is_empty()
    });
    assert!(
        gone_within(orphan),
        "what the harness left runs on: look at Attacher::take_up in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// The writer of a store that is busy at each of the next jobs, as many as `left` says, and does each one after them.
struct BusyAtFirst {
    memory: Arc<Memory>,
    left: AtomicUsize,
}

impl Write for BusyAtFirst {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let one_less = |left: usize| left.checked_sub(1);
        let busy = (self.left).try_update(Ordering::SeqCst, Ordering::SeqCst, one_less);
        if busy.is_ok() {
            return Err(NotWritten::Busy(hive::daemon::keep::Busy::Full));
        }
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// The keeper and the harness of a session went while no daemon ran, and the log refuses its end so often that a pause
/// which doubles each time would be an hour long. The session, which is shown as running until then, has its end within
/// minutes once the log takes it.
#[test]
fn the_end_of_a_session_whose_harness_is_gone_stands_soon_after_the_log_takes_it() {
    let mut case = Case::new("launched-part-end-refused", false);
    case.both_are_killed();
    let clock = case.by_hand();
    let writer = Arc::new(BusyAtFirst {
        memory: Arc::clone(&case.daemon.memory),
        left: AtomicUsize::new(16),
    });
    case.daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    let part = case.starts();
    let pass = |seconds: u64| {
        let by = hive_core::time::Duration::from_millis(seconds * 1_000);
        clock.advance(by.expect("a duration"));
    };
    case.daemon.within("the log refuses the end", || {
        pass(60);
        writer.left.load(Ordering::SeqCst) == 0
    });
    assert!(!part.held().is_empty() && case.end().is_none());
    let mut steps = 0..300;
    case.daemon.within(
        "the end stands within 50 min of the clock: look at Attacher::take_up in crates/hive/src/daemon/launched/part.rs",
        || {
            if steps.next().is_some() {
                pass(10);
            }
            part.held().is_empty()
        },
    );
    assert_eq!(case.end(), Some(EndCause::Lost {}));
}

/// The keeper of a session that the part follows is ended while it ends itself: it removed the record of the tree, whose
/// harness is gone, and not its reach, and another program listens on its port since. The stop then lets the session go,
/// by the keeper that is gone and not by that program. The harness alone is killed, so that its keeper ends itself and
/// gives the part the stream to its end first, and the reach that it removed last is put back. A keeper that is killed is
/// another case: on Windows its port may be closed before the system says that the process ended.
#[test]
fn a_keeper_ended_before_it_removed_its_reach_holds_no_session() {
    let mut case = Case::new("launched-part-half-ended", false);
    case.answers();
    let clock = case.by_hand();
    let part = case.starts();
    case.is_followed();
    let _ = busy_keeper(&case.folder);
    let taken = std::fs::read(case.folder.join(REACH)).expect("the reach");
    case.stops(&part);
    case.runs_on();
    kill(case.record.harness);
    assert!(gone_within(case.keeper()), "the keeper runs on");
    assert!(!case.folder.join(TREE).exists(), "the record stays");
    std::fs::write(case.folder.join(REACH), taken).expect("the reach");
    case.daemon.within(
        "the session is let go: look at Worker::ends_left in crates/hive/src/daemon/launched/part.rs",
        || {
            passes(&clock);
            part.held().is_empty()
        },
    );
    assert_eq!(case.end(), Some(EndCause::Stopped {}));
    assert!(!case.folder.join(REACH).exists(), "the reach stays");
}

/// A launch failed after its harness started, and left neither a reach nor a stream. The log refuses the end of the session
/// until the daemon started once more, and has it then: what tells that a harness ran stays until the end is written, also
/// where it names none and is older than the start of the system.
#[test]
fn the_end_of_a_launch_that_failed_is_written_once_the_log_takes_it() {
    for names in [true, false] {
        let mut case = Case::new("launched-part-end-late", false);
        case.answers();
        case.both_are_killed();
        for left in [REACH, STREAM] {
            std::fs::remove_file(case.folder.join(left)).expect("what the keeper left");
        }
        if !names {
            std::fs::write(case.folder.join(TREE), "").expect("the record");
            is_of_long_ago(&case.folder);
        }
        let takes = std::mem::replace(&mut case.daemon.writer, Arc::new(TakesNothing));
        let part = case.starts();
        case.daemon.within("the log refuses the end", || {
            case.daemon.diagnosed().contains("is not recorded yet")
        });
        assert!(!part.held().is_empty() && case.end().is_none());
        drop(part);
        case.daemon.writer = takes;
        let part = case.starts();
        case.lets_go(&part);
        assert_eq!(
            case.end(),
            Some(EndCause::Lost {}),
            "no end is written: look at Attacher::forget in crates/hive/src/daemon/launched/part.rs"
        );
        for left in [KEPT, TREE] {
            assert!(!case.folder.join(left).exists(), "{left} stays");
        }
    }
}

/// The daemon was killed after a launch kept its session and before its keeper started. The next start lets the session
/// go, and the one end of it says that the launch did not begin: no other stands before that, however long it takes.
#[test]
fn a_launch_cut_before_its_keeper_started_ends_once_as_one_that_did_not_begin() {
    let home = Home::new("launched-part-cut-early").expect("a folder");
    let kit = installed(home.folder());
    let mut daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let entry = std::fs::read_dir(home.folder().join(LAUNCHING)).expect("the folder");
    let entry = entry.flatten().next().expect("the launch is kept");
    let bytes = std::fs::read(entry.path()).expect("the launch");
    let launching: Launching = serde_json::from_slice(&bytes).expect("the launch reads");
    let harness_id = launching.harness_id.expect("the id of its harness");
    let folder = home.folder().join(SESSIONS).join(harness_id.as_str());
    let reach = serde_json::json!({
        "session": harness_id.as_str(),
        "version": VERSION,
        "process": folder.to_str().expect("a folder of UTF-8"),
    });
    let kept = hive::daemon::launched::part::Kept {
        session: launching.session,
        run: launching.run,
        agent: launching.agent,
        reach: reach.to_string(),
    };
    std::fs::create_dir_all(&folder).expect("the folder of the session");
    let kept = serde_json::to_vec(&kept).expect("JSON");
    std::fs::write(folder.join(KEPT), kept).expect("the record");
    let told = Told::before(&daemon.memory, false);
    daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
    daemon.clock = after_the_start(3_600_000);
    told.holds.store(true, Ordering::SeqCst);
    let mut next = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    daemon.start(&mut next);
    daemon.within("the session is let go", || {
        let said = daemon.diagnosed();
        said.contains("was cut before its keeper started") && next.held().is_empty()
    });
    assert_eq!(ends(&daemon), Vec::<String>::new());
    told.holds.store(false, Ordering::SeqCst);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
    // The start of the person's own terminal on it may reach the log later, and stands behind this end.
    let at = |kind| of_kind(&daemon, kind).remove(0).at.unix_millis();
    assert_eq!(
        at("session.ended") - at("session.launched"),
        1,
        "the end stands where it was looked for, an hour later: look at launched/ending.rs"
    );
}

mod runs;
mod uninterrupted;
