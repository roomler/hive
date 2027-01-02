//! A rotation whose first try to end the session fails is given up, and its stop with it: the session goes on as if
//! nobody had asked. What was asked of the keeper before may still end it, and the daemon may end between any two steps.

use hive::daemon::inbox::unstopped::{Harness, NotStopped, Still};
use hive::daemon::launched::keeper::ask;
use hive_testkit::fake::orphan::{kill, runs};

use super::super::unstopped::Told;
use super::*;

/// A session whose rotation was asked for while its keeper took no ask.
struct Case {
    daemon: Daemon,
    told: Arc<Told>,
    part: Option<Launched>,
    of: Before,
    next: SessionId,
    /// Who had its agent go on in the next session.
    by: Actor,
    folder: PathBuf,
    /// The reach of the keeper, by which it answers.
    own: Vec<u8>,
    record: Record,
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

/// Where the daemon is as the rotation is given up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    /// It tells the hub at once.
    On,
    /// It ends before the hub took anything of it: the end of the rotation stands.
    BeforeItTold,
    /// It ends while the writer has the job in line, which finds then that nobody holds the session.
    AsItTells,
}

impl Case {
    /// The rotation that `by` asked for, once it was given up, by a daemon that `goes` as this says and by `clock` where
    /// one is given.
    fn new(goes: Goes, by: Actor, clock: Option<&Arc<SimulatedClock>>) -> Self {
        Self::with(goes, by, clock, |_, _| ())
    }

    /// The same of a session whose record in its folder is made into another one first.
    fn with(
        goes: Goes,
        by: Actor,
        clock: Option<&Arc<SimulatedClock>>,
        makes: impl FnOnce(&Path, Record),
    ) -> Self {
        let home = Home::new("launched-rotate-given-up").expect("a folder");
        let ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, part, before, folder) = began(&home, &kit);
        drop(part);
        let record = std::fs::read(folder.join(TREE)).expect("the record of its tree");
        let record = serde_json::from_slice(&record).expect("the record reads");
        makes(&folder, record);
        let told = Told::before(&daemon.memory, goes == Goes::AsItTells);
        daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
        if let Some(clock) = clock {
            daemon.clock = Arc::clone(clock) as Arc<dyn Clock>;
        }
        let taken = Arc::new(Taken::default());
        let mut part = super::super::part(every_seam(home.folder()), &kit, &taken);
        daemon.start(&mut part);
        // From here on the part hears how the session ends, whoever is in the place of its keeper.
        daemon.within("the part follows the session", || {
            part.held() == [before] && taken.count(before) > 0
        });
        told.refuses
            .store(goes == Goes::BeforeItTold, Ordering::SeqCst);
        let own = busy_keeper(&folder);
        let of = place(&daemon, None);
        let rotating = Rotating {
            actor: by.clone(),
            ..onward(&daemon, of)
        };
        let next = rotate(&daemon, &part, &kit, rotating)
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        let case = Self {
            daemon,
            told,
            part: Some(part),
            of,
            next,
            by,
            folder,
            own,
            record,
            kit,
            _ends: ends,
            home,
        };
        case.daemon.within("the rotation is given up", || {
            let found = case.told.found();
            case.kept() == Some(goes == Goes::On) || matches!(found[..], [Harness::Unknown(_)])
        });
        case.daemon
            .within("the next session is said not to begin", || {
                // It looks again by the clock, which stands where one is given.
                if let Some(clock) = clock {
                    clock.advance(millis(20));
                }
                left_launching(case.home.folder()) == 0
            });
        assert_eq!(ends_of(&case.daemon, next), [(EndCause::Lost {}, None)]);
        case
    }

    /// Whether the hub was told that the rotation is given up, where it is kept that it is.
    fn kept(&self) -> Option<bool> {
        self.given_up().map(|(_, told)| told)
    }

    /// When the rotation was given up, and whether the hub was told, where that is kept. No stop is kept then.
    fn given_up(&self) -> Option<(Timestamp, bool)> {
        let kept = std::fs::read_dir(self.folder.join(PENDING)).ok()?;
        let kept = kept.flatten().filter_map(|file| {
            serde_json::from_slice::<Pending>(&std::fs::read(file.path()).ok()?).ok()
        });
        let kept: Vec<Pending> = kept.collect();
        let stops = |kept: &Pending| matches!(kept, Pending::Stop { .. });
        match kept.iter().find(|kept| !stops(kept))? {
            Pending::GivenUp { at, told, .. } if !kept.iter().any(stops) => Some((*at, *told)),
            _ => None,
        }
    }

    /// The daemon ends.
    fn goes(&mut self) {
        drop(self.part.take());
        self.told.refuses.store(false, Ordering::SeqCst);
        if self.told.waiting() > 0 {
            self.told.later();
            assert_eq!(self.told.found(), [], "nobody holds the session");
            self.told = Told::before(&self.daemon.memory, false);
            self.daemon.writer = Arc::clone(&self.told) as Arc<dyn Write>;
        }
    }

    /// The keeper answers again.
    fn answers(&self) {
        std::fs::write(self.folder.join(REACH), &self.own).expect("the reach");
    }

    /// The next daemon starts, over a keeper that answers where it is there.
    fn starts(&mut self) {
        if self.folder.join(REACH).exists() {
            self.answers();
        }
        let seams = every_seam(self.home.folder());
        let mut part = super::super::part(seams, &self.kit, &Arc::default());
        self.daemon.start(&mut part);
        self.part = Some(part);
    }

    fn part(&self) -> &Launched {
        self.part.as_ref().expect("a daemon")
    }

    /// The keeper carries out what it was asked before.
    fn comes_late(&self) {
        let own: Reach = serde_json::from_slice(&self.own).expect("the reach reads");
        let answers = ask(&own, &Ask::End).expect("the keeper takes it");
        for process in [self.record.harness, own.keeper] {
            assert!(gone_within(process), "the keeper does not end the session");
        }
        drop(answers);
    }

    /// What the hub was told of the rotation, in the order in which it was.
    fn tells(&self, found: &[Harness]) {
        let of = &self.daemon;
        of.within("the hub is told", || self.told.found() == found);
        let told = self.told.of.lock().expect("the list");
        let rotated = of_kind(of, "session.ended").remove(0).id;
        assert!(told.iter().all(|told| told.stop == rotated), "{told:?}");
    }

    /// The same of a session whose harness runs.
    fn tells_that_it_runs(&self) {
        self.tells(&[Harness::Runs(self.record.harness)]);
    }

    /// The end by the rotation, as often as the log is to hold it, is all that ended the session, and it stands.
    fn ended_as_rotated(&self, times: usize) {
        let rotated = (EndCause::Rotated {}, Some(self.by.clone()));
        let of = self.of.session;
        self.daemon.within("the end stands", || {
            stands(&self.daemon, self.of).is_some() && ends_of(&self.daemon, of).len() == times
        });
        assert_eq!(ends_of(&self.daemon, of), vec![rotated; times]);
        assert_eq!(stands(&self.daemon, self.of), Some(EndCause::Rotated {}));
    }

    /// The part holds the session no more, and keeps nothing of it.
    fn lets_go(&self) {
        self.daemon.within("the session is let go", || {
            self.part().held().is_empty() && !self.folder.join(KEPT).exists()
        });
        assert_eq!(
            self.kept(),
            None,
            "an end of the next process would be taken for this one"
        );
    }

    /// The next session did not begin, and the agent goes on from there in one more, which is given, or the words in which
    /// that is refused.
    fn goes_on(&self) -> Result<SessionId, String> {
        let never = Before {
            session: self.next,
            end: Some(EndCause::Lost {}),
            ..self.of
        };
        let onward = onward(&self.daemon, never);
        let next = rotate(&self.daemon, self.part(), &self.kit, onward);
        next.map_err(|answer| words_of(&answer))
    }

    fn asks(&self, route: &str, body: &serde_json::Value) {
        let asked = self
            .daemon
            .ask(self.part(), route, Some(self.of.session), body);
        asked.unwrap_or_else(|answer| panic!("{route} is refused: {}", words_of(&answer)));
    }
}

/// A time of `milliseconds`.
fn millis(milliseconds: u64) -> hive_core::time::Duration {
    hive_core::time::Duration::from_millis(milliseconds).expect("a while")
}

fn a_person() -> Actor {
    Actor::Person { person: person() }
}

/// The session goes on as if nobody had asked: its end is taken back, the next one does not begin, and no later start of
/// the daemon ends it, also where the daemon ended after it gave the rotation up and before the end was taken back. The
/// person is told once, and the session takes the next prompt.
#[test]
fn a_rotation_that_is_given_up_gives_its_stop_up_with_it() {
    for (goes, by) in [
        (Goes::On, a_person()),
        (Goes::BeforeItTold, a_rule()),
        (Goes::AsItTells, a_person()),
    ] {
        let mut case = Case::new(goes, by, None);
        let (of, before) = (case.of, case.of.session);
        if goes != Goes::On {
            assert_eq!(stands(&case.daemon, of), Some(EndCause::Rotated {}));
            assert_eq!(case.told.found(), []);
        }
        for start in 0..3 {
            if start > 0 {
                case.goes();
                case.starts();
            }
            if goes == Goes::On || start > 0 {
                case.tells_that_it_runs();
                case.daemon.within("the end is taken back", || {
                    stands(&case.daemon, of).is_none() && case.kept() == Some(true)
                });
            }
        }
        case.asks("sessions.prompt", &text(COUNT));
        case.daemon.within("the prompt reaches the session", || {
            replays(&case.folder, COUNT) == 1
        });
        assert_eq!(case.part().held(), [before], "{goes:?}");
        assert!(runs(case.record.harness).expect("the system tells it"));
        assert_eq!(ends_of(&case.daemon, before).len(), 1, "{goes:?}");
        case.tells_that_it_runs();
        assert!(run_ends(&case.daemon).is_empty());
    }
}

/// When the keeper carries out what it was asked before the rotation was given up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Late {
    /// While the daemon runs.
    Seen,
    /// While none runs, after the person was told that the session goes on.
    WhileNoneRuns,
    /// While none runs, before that.
    BeforeItTold,
}

/// A session that ends by it all the same ended by the rotation, by who rotated it, and no stop of the person. That stands
/// in the log once more where the end was taken back, and the person is told once that no next session began.
#[test]
fn a_rotation_that_came_too_late_ends_its_session_and_the_person_is_told_that_no_next_one_began() {
    for (late, by) in [
        (Late::Seen, a_rule()),
        (Late::Seen, a_person()),
        (Late::WhileNoneRuns, a_person()),
        (Late::BeforeItTold, a_rule()),
    ] {
        let goes = match late {
            Late::BeforeItTold => Goes::BeforeItTold,
            _ => Goes::On,
        };
        let mut case = Case::new(goes, by, None);
        let harness = Harness::Runs(case.record.harness);
        let (found, times): (&[Harness], usize) = match late {
            Late::BeforeItTold => (&[Harness::EndedLate], 1),
            _ => (&[harness, Harness::EndedLate], 2),
        };
        if late != Late::BeforeItTold {
            case.tells_that_it_runs();
        }
        if late != Late::Seen {
            case.goes();
        }
        case.comes_late();
        if late == Late::Seen {
            case.tells(found);
            case.ended_as_rotated(times);
            case.lets_go();
            case.tells(found);
            let over = case.told.over.lock().expect("the list").clone();
            assert_eq!(over, [], "what the person was told stays");
            case.goes();
        }
        for _ in 0..2 {
            case.starts();
            case.lets_go();
            case.tells(found);
            case.ended_as_rotated(times);
            case.goes();
        }
        assert_eq!(
            ends_of(&case.daemon, case.next),
            [(EndCause::Lost {}, None)],
            "{late:?}"
        );
        assert!(run_ends(&case.daemon).is_empty(), "{late:?}");
    }
}

/// The daemon that saw such an end holds the session no more, as after a stop, so the agent goes on in a next one without a
/// new start of the daemon.
#[test]
fn the_agent_of_a_session_that_ended_too_late_goes_on_in_a_next_one() {
    let case = Case::new(Goes::On, a_person(), None);
    case.tells_that_it_runs();
    let refused = case.goes_on().expect_err("its session goes on");
    let goes_on = format!("goes on in the session {} already", case.of.session);
    assert!(refused.contains(&goes_on), "{refused}");
    case.comes_late();
    case.lets_go();
    let next = case.goes_on().unwrap_or_else(|why| panic!("{why}"));
    case.daemon
        .within("the next session begins", || case.part().held() == [next]);
}

/// A session that ended by itself long after that is held on, as each other one. Nobody is told that the agent goes on in it.
#[test]
fn a_session_whose_process_is_over_is_named_as_none_in_which_the_agent_goes_on() {
    let clock = Arc::new(SimulatedClock::new(at()));
    let case = Case::new(Goes::On, a_rule(), Some(&clock));
    case.tells_that_it_runs();
    case.daemon
        .within("that is kept", || case.kept() == Some(true));
    let (given_up, _) = case.given_up().expect("it is kept");
    let past = given_up.checked_add(millis(ACT_MOST + 1)).expect("a time");
    clock.advance(past.since(clock.now()).expect("it is to come"));
    let own: Reach = serde_json::from_slice(&case.own).expect("the reach reads");
    case.answers();
    for process in [own.keeper, case.record.harness] {
        kill(process);
        assert!(gone_within(process), "the process runs on");
    }
    let before = case.of.session;
    let over = format!("in the session {before} of this agent is over");
    case.daemon.within("that is said", || {
        clock.advance(millis(20));
        case.goes_on().is_err_and(|why| why.contains(&over))
    });
    assert_eq!(case.part().held(), [before]);
}

/// A stop of the person after that is theirs. It is carried out, at the next start too, its end stands as theirs, and
/// nothing is told of the rotation any more, also where nobody had been told of it.
#[test]
fn a_stop_of_the_person_after_a_rotation_that_was_given_up_is_theirs() {
    for goes in [Goes::On, Goes::BeforeItTold] {
        let mut case = Case::new(goes, a_rule(), None);
        case.asks("sessions.stop", &serde_json::json!({}));
        let stop = of_kind(&case.daemon, "session.ended").pop();
        let stop = stop.expect("the stop").id;
        case.goes();
        case.starts();
        let of = (case.of, case.of.session);
        case.daemon.within("the session is let go", || {
            case.part().held().is_empty() && !case.folder.join(KEPT).exists()
        });
        assert_eq!(stands(&case.daemon, of.0), Some(EndCause::Stopped {}));
        let last = ends_of(&case.daemon, of.1).pop();
        assert_eq!(last, Some((EndCause::Stopped {}, Some(a_person()))));
        let told = case.told.of.lock().expect("the list").clone();
        let of_it = told.iter().filter(|told| told.stop != stop).count();
        assert_eq!(of_it, usize::from(goes == Goes::On), "{told:?}");
        assert!(
            told.iter().all(|told| told.harness != Harness::EndedLate),
            "{told:?}"
        );
    }
}

/// A stop of the person that is recorded while the keeper is asked for the end by the rotation has the session ended: where
/// that try fails the rotation is not given up, the person is told of their stop, and that is done once the keeper answers.
#[test]
fn a_rotation_is_not_given_up_once_the_person_stopped_its_session() {
    let home = Home::new("launched-rotate-not-given-up").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, part, before, folder) = began(&home, &kit);
    drop(part);
    let told = Told::before(&daemon.memory, false);
    daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
    let taken = Arc::new(Taken::default());
    let mut part = super::super::part(every_seam(home.folder()), &kit, &taken);
    daemon.start(&mut part);
    daemon.within("the part follows the session", || {
        part.held() == [before] && taken.count(before) > 0
    });
    let own = busy_keeper(&folder);
    let held = EndHeld::before(&folder);
    let of = place(&daemon, None);
    rotate(&daemon, &part, &kit, onward(&daemon, of))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    held.is_asked(&daemon);
    daemon
        .ask(&part, "sessions.stop", Some(before), &serde_json::json!({}))
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", words_of(&answer)));
    let stop = of_kind(&daemon, "session.ended").pop();
    let stop = stop.expect("the stop").id;
    held.lets_go();
    daemon.within("the person is told", || !told.found().is_empty());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the session is let go", || part.held().is_empty());
    let told = told.of.lock().expect("the list").clone();
    let of_it = told.iter().all(|told| told.stop == stop);
    assert!(of_it, "{stop}: {told:?}, {}", daemon.diagnosed());
    assert_eq!(stands(&daemon, of), Some(EndCause::Stopped {}));
    let last = ends_of(&daemon, before).pop();
    assert_eq!(last, Some((EndCause::Stopped {}, Some(a_person()))));
    // Nor does the log say that the session goes on.
    assert!(!daemon.diagnosed().contains("the rotation is given up"));
}

/// Something that holds the files of a folder, so that none of them goes and none comes.
struct Holds {
    #[cfg(windows)]
    _files: Vec<std::fs::File>,
    #[cfg(unix)]
    folder: PathBuf,
}

impl Holds {
    fn the_files_of(folder: &Path) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            // Read by somebody who shares its reading alone.
            let open = |file: std::fs::DirEntry| {
                let options = std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(file.path());
                options.expect("the file opens")
            };
            let files = std::fs::read_dir(folder).expect("the folder");
            Self {
                _files: files.flatten().map(open).collect(),
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let rights = std::fs::Permissions::from_mode(0o500);
            std::fs::set_permissions(folder, rights).expect("the rights");
            Self {
                folder: folder.to_owned(),
            }
        }
    }
}

#[cfg(unix)]
impl Drop for Holds {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        let rights = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(&self.folder, rights).expect("the rights");
    }
}

/// A writer that loses what the thread of a session writes once a folder holds the note that its rotation was given up.
struct LosesAfterTheNote {
    told: Arc<Told>,
    /// That folder, while it is to lose any.
    of: Mutex<Option<PathBuf>>,
}

impl LosesAfterTheNote {
    fn loses(&self) -> bool {
        let of = self.of.lock().expect("a folder");
        let files = of.as_ref().and_then(|of| std::fs::read_dir(of).ok());
        files.into_iter().flatten().flatten().any(|file| {
            let text = std::fs::read(file.path()).unwrap_or_default();
            matches!(serde_json::from_slice(&text), Ok(Pending::GivenUp { .. }))
        })
    }
}

impl Write for LosesAfterTheNote {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        if std::thread::current().name() == Some("hive-launched-session") && self.loses() {
            return Err(NotWritten::Lost);
        }
        self.told.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.told.hand(handing)
    }

    fn not_stopped(&self, told: NotStopped, still: Still) -> Result<(), NotWritten> {
        self.told.not_stopped(told, still)
    }

    fn stop_over(&self, session: SessionId, agent: AgentId, by: EventId) -> Result<(), NotWritten> {
        self.told.stop_over(session, agent, by)
    }

    fn ask_shadow(&self) {
        self.told.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.told.flight()
    }
}

/// A rotation that is taken back, since no session may begin any more, ends its session at no later start. The log says
/// that the session goes on only once its stop is kept no more, so not while the system holds the file of that. Where the
/// log takes that not, the rotation is given up as after a try that failed, and no start ends the session either.
#[test]
fn a_rotation_that_was_taken_back_ends_its_session_at_no_later_start() {
    for is_held in [true, false] {
        let home = Home::new("launched-rotate-back").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, part, before, folder) = began(&home, &kit);
        drop(part);
        let loses = Arc::new(LosesAfterTheNote {
            told: Told::before(&daemon.memory, false),
            of: Mutex::default(),
        });
        daemon.writer = Arc::clone(&loses) as Arc<dyn Write>;
        let starts = || {
            let mut part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut part);
            daemon.within("the session is taken up", || part.held() == [before]);
            part
        };
        let part = starts();
        let lets = Letting::new(Some(true));
        part.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        let of = place(&daemon, None);
        let held = Mutex::new(None);
        let changes = |_: &mut dyn Deciding| {
            lets.says(Some(false));
            if is_held {
                let holds = Holds::the_files_of(&folder.join(PENDING));
                *held.lock().expect("what holds them") = Some(holds);
            } else {
                *loses.of.lock().expect("a folder") = Some(folder.join(PENDING));
            }
        };
        rotate_then(&daemon, &part, &kit, onward(&daemon, of), changes)
            .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
        if is_held {
            daemon.within("it is not taken back yet", || {
                daemon.diagnosed().contains("is not recorded yet")
            });
            assert_eq!(stands(&daemon, of), Some(EndCause::Rotated {}));
            drop(held.lock().expect("what holds them").take());
        } else {
            daemon.within("the log does not take it", || {
                daemon.diagnosed().contains("is not told to the person yet")
            });
            *loses.of.lock().expect("a folder") = None;
        }
        daemon.within("the session goes on", || {
            stands(&daemon, of).is_none() && left_launching(home.folder()) == 0
        });
        let harness = loses.told.found();
        assert_eq!(harness.len(), usize::from(!is_held), "{harness:?}");
        drop(part);
        let part = starts();
        a_while();
        assert_eq!(part.held(), [before], "{is_held}");
        assert_eq!(stands(&daemon, of), None, "{is_held}");
        assert_eq!(ends_of(&daemon, before).len(), 1, "{is_held}");
        assert!(folder.join(REACH).exists(), "{is_held}");
    }
}

/// What the keeper was asked may come for as long as Hive tries a command. Until then the session is none that rests, so
/// that no rule gives it work that the end would cut. An end after that is its own, by nobody, and is told as no rotation.
#[test]
fn an_end_long_after_a_rotation_was_given_up_is_its_own() {
    for (passed, is_late) in [(ACT_MOST, true), (ACT_MOST + 1, false)] {
        let clock = Arc::new(SimulatedClock::new(at()));
        let case = Case::new(Goes::On, a_rule(), Some(&clock));
        let before = case.of.session;
        case.tells_that_it_runs();
        case.daemon
            .within("that is kept", || case.kept() == Some(true));
        let busy = || case.part().rests().busy(before);
        assert_eq!(busy(), Some(Busy::Stopped));
        let (given_up, _) = case.given_up().expect("it is kept");
        let until = given_up.checked_add(millis(passed)).expect("a time");
        clock.advance(until.since(clock.now()).expect("it is to come"));
        assert_eq!(busy() == Some(Busy::Stopped), is_late, "{passed}");
        kill(case.record.harness);
        case.daemon
            .within("the end stands", || stands(&case.daemon, case.of).is_some());
        if is_late {
            case.tells(&[Harness::Runs(case.record.harness), Harness::EndedLate]);
            case.ended_as_rotated(2);
            continue;
        }
        let ends = ends_of(&case.daemon, before);
        let killed = if cfg!(unix) {
            EndCause::Killed {}
        } else {
            EndCause::Crashed {}
        };
        assert_eq!(ends.len(), 2, "{ends:?}");
        assert_eq!(ends[1], (killed, None));
        case.tells_that_it_runs();
        let end = of_kind(&case.daemon, "session.ended").pop();
        let end = end.expect("the end").id;
        case.daemon.within("what the person was told goes", || {
            case.told.over.lock().expect("the list").contains(&end)
        });
    }
}

/// Where the system does not say whether the harness runs, the rotation is given up as well, and the end stands until that
/// is known. A daemon that finds the harness alive takes it back then, and asks the keeper for nothing.
#[test]
fn a_rotation_is_given_up_also_where_nobody_knows_whether_its_session_runs() {
    let mut case = Case::with(Goes::On, a_person(), None, |folder, record| {
        let start = None;
        tree_left(folder, &Record { start, ..record });
    });
    let harness = case.record.harness;
    case.tells(&[Harness::Unknown(Some(harness))]);
    assert_eq!(stands(&case.daemon, case.of), Some(EndCause::Rotated {}));
    assert_eq!(case.kept(), Some(false), "it is still to be told");
    case.goes();
    tree_left(&case.folder, &case.record);
    case.starts();
    case.tells(&[Harness::Unknown(Some(harness)), Harness::Runs(harness)]);
    case.daemon.within("the end is taken back", || {
        stands(&case.daemon, case.of).is_none() && case.kept() == Some(true)
    });
    assert_eq!(case.part().held(), [case.of.session]);
    assert!(runs(harness).expect("the system tells it"));
}

/// A prompt that steer off keeps from the session gives no rotation back that was given up: nothing of it is a stop any
/// more, so the session goes on, over a start of the daemon too.
#[test]
fn a_prompt_that_steer_off_keeps_back_gives_back_no_rotation_that_was_given_up() {
    let mut case = Case::new(Goes::On, a_person(), None);
    case.tells_that_it_runs();
    case.daemon
        .within("it is told", || case.kept() == Some(true));
    case.part().asks(Arc::new(LetsNoAct));
    case.answers();
    case.asks("sessions.prompt", &text(COUNT));
    case.daemon.within("the prompt is not sent", || {
        let said = case.daemon.diagnosed();
        said.contains("the daemon lets no prompt into a session now")
    });
    for _ in 0..2 {
        case.daemon.within("the note alone is kept", || {
            left_pending(&case.folder) == 1 && case.kept() == Some(true)
        });
        a_while();
        assert_eq!(case.part().held(), [case.of.session]);
        assert!(runs(case.record.harness).expect("the system tells it"));
        case.goes();
        case.starts();
    }
    assert_eq!(replays(&case.folder, COUNT), 0);
    assert_eq!(ends_of(&case.daemon, case.of.session).len(), 1);
}

/// A person who prompts a session of which nobody knows that waits for no look at it: the prompt goes ahead, and what they
/// were told goes.
#[test]
fn a_prompt_of_the_person_waits_for_no_look_at_the_harness() {
    // The next look comes only as the clock goes on.
    let clock = Arc::new(SimulatedClock::new(at()));
    let case = Case::with(Goes::On, a_person(), Some(&clock), |folder, record| {
        let start = None;
        tree_left(folder, &Record { start, ..record });
    });
    case.tells(&[Harness::Unknown(Some(case.record.harness))]);
    case.answers();
    case.asks("sessions.prompt", &text(COUNT));
    case.daemon.within("the prompt reaches the session", || {
        replays(&case.folder, COUNT) == 1
    });
    case.daemon
        .within("nothing is left to be told", || case.kept() == Some(true));
    // It can end the session no more, so the next prompt takes away what is kept of it.
    clock.advance(millis(ACT_MOST + 1));
    case.asks("sessions.prompt", &text("Go on."));
    case.daemon.within("the next prompt reaches it too", || {
        replays(&case.folder, "Go on.") == 1 && left_pending(&case.folder) == 0
    });
    case.tells(&[Harness::Unknown(Some(case.record.harness))]);
    assert_eq!(case.part().held(), [case.of.session]);
}
