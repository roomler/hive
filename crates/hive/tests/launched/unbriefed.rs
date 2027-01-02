//! A launch that the end of a daemon cut once the keeper of its session had started, and before the session had its brief:
//! the next start of the part asks the keeper, ends the session, records that it did not begin and tells the person, each
//! once and whatever of it an earlier daemon had done. A session that had its brief goes on.

use hive::daemon::inbox::unbriefed::{AGAIN, NotBriefed};
use hive::daemon::launched::keeper::write_tell;
use hive::daemon::spool::{self, BOUND};
use hive::daemon::stamp::{SEED_BYTES, Stamp};
use hive_core::event::{session, turn};

use super::super::spawn::ask_heard;
use super::*;

/// A writer that hears what the person is told of such a launch, and refuses the first `refuses` of it.
pub(super) struct Hears {
    pub(super) memory: Arc<Memory>,
    pub(super) refuses: AtomicUsize,
    pub(super) told: Mutex<Vec<NotBriefed>>,
}

impl Write for Hears {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.memory.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.memory.hand(handing)
    }

    fn not_briefed(&self, told: NotBriefed) -> Result<(), NotWritten> {
        let less = |left: usize| left.checked_sub(1);
        let order = Ordering::SeqCst;
        if self.refuses.try_update(order, order, less).is_ok() {
            return Err(NotWritten::Lost);
        }
        self.told.lock().expect("the list").push(told);
        Ok(())
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        self.memory.flight()
    }
}

/// The last launch, whose session runs in `folder`, kept again as a daemon leaves it that ends before it is done.
pub(super) fn left(daemon: &Daemon, folder: &Path) -> Launching {
    let mut launches = of_kind(daemon, "session.launched");
    // A later generation begins no run.
    let run_end = (launches.len() == 1).then(|| EventId::new(at(), [79; RANDOM_BYTES]));
    let launch = launches.pop().expect("a launch");
    let name = folder.file_name().and_then(|name| name.to_str());
    let left = Launching {
        event: launch.id,
        end: EventId::new(at(), [78; RANDOM_BYTES]),
        run_end,
        node: launch.node,
        session: launch.session.expect("a session"),
        run: launch.run.expect("a run"),
        agent: launch.agent.expect("an agent"),
        harness_id: name.map(|name| ExternalId::from_reported(name).expect("an id")),
    };
    let file = daemon.home.join(LAUNCHING).join("left.json");
    std::fs::write(file, serde_json::to_vec(&left).expect("JSON")).expect("the file");
    left
}

/// Makes the session in `folder` one of a launch that was cut before its brief: its stream holds what stands before its
/// first prompt, and a port in the place of its keeper says that the harness was given none, and hands every other ask on
/// to that keeper.
pub(super) fn unprompted(folder: &Path) {
    unprompted_and(folder, |_| {});
}

/// [`unprompted`], where `asked` runs before each answer whether the harness was given a prompt, with how many went before.
fn unprompted_and(folder: &Path, asked: impl Fn(usize) + Send + Sync + 'static) {
    let stream = folder.join(STREAM);
    let lines = std::fs::read_to_string(&stream).expect("the stream");
    let is_prompt = |line: &str| {
        let line: serde_json::Value = serde_json::from_str(line).expect("a line of the stream");
        line["type"] == "user"
    };
    let first: String = lines
        .split_inclusive('\n')
        .take_while(|line| !is_prompt(line))
        .collect();
    assert!(first.len() < lines.len(), "the session took its brief");
    std::fs::write(&stream, first).expect("the stream");
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let own: Reach = serde_json::from_slice(&own).expect("the reach reads");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    let reach = Reach {
        port,
        ..own.clone()
    };
    let asked = Arc::new((AtomicUsize::new(0), asked));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (own, asked) = (own.clone(), Arc::clone(&asked));
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(WAIT));
                match ask_heard(&stream, &own.proof) {
                    None => {}
                    Some(Ask::Prompted) => {
                        asked.1(asked.0.fetch_add(1, Ordering::SeqCst));
                        let told = Tell::Prompted { prompted: false };
                        let _ = write_tell(&mut &stream, &told, &[]);
                    }
                    Some(ask) => {
                        let answers = hive::daemon::launched::keeper::ask(&own, &ask);
                        let Ok(mut answers) = answers else { return };
                        let _ = answers.get_ref().set_read_timeout(None);
                        let _ = io::copy(&mut answers, &mut &stream);
                    }
                }
            });
        }
    });
    let reach = serde_json::to_vec(&reach).expect("JSON");
    std::fs::write(folder.join(REACH), reach).expect("the reach");
}

/// The ends of the session and of the run of `left`, as the part records them.
fn ends_of(left: &Launching) -> Vec<String> {
    let ended = EventFields {
        id: left.end,
        at: at(),
        node: left.node,
        source: Source::Hive,
        run: Some(left.run),
        agent: Some(left.agent),
        session: Some(left.session),
        turn: None,
        actor: None,
        data: Data::SessionEnded(session::Ended {
            cause: EndCause::Lost {},
            harness_id: None,
        }),
    };
    let run_ended = EventFields {
        id: left.run_end.expect("an id"),
        agent: None,
        session: None,
        data: Data::RunEnded(run::Ended {
            outcome: RunOutcome::NotStarted,
        }),
        ..ended.clone()
    };
    let text = |fields| {
        let event = Event::new(fields).expect("an event");
        serde_json::to_string(&event).expect("JSON")
    };
    vec![text(ended), text(run_ended)]
}

/// The harness waits for a brief that nobody sends any more. It is ended, its launch did not begin, and the person is told
/// once how to start it again: also where the daemon before had recorded the ends and went then, where a hook of the harness
/// had said that it started, where a prompt was recorded after the end, where what the person is told is not kept at first,
/// and where the keeper does not answer at first. It is not done again by a later start. A run that another agent joined
/// meanwhile goes on. The log of the daemon says it once.
#[test]
fn a_launch_that_was_cut_before_its_brief_is_ended_and_told_once() {
    for case in [
        "cut",
        "joined by another",
        "recorded before",
        "started and recorded before",
        "prompted and recorded before",
        "not kept at first",
        "not answered at first",
    ] {
        let home = Home::new("launched-part-unbriefed").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        daemon.within("the launch is done", || left_launching(home.folder()) == 0);
        drop(launched);
        let mut started = of_kind(&daemon, "agent.started").remove(0).into_fields();
        let Data::AgentStarted(agent) = &mut started.data else {
            panic!("no start of an agent: {:?}", started.data);
        };
        let brief = agent.brief.take();
        assert!(brief.is_some(), "the log names the brief");
        if case == "joined by another" {
            started.id = EventId::new(at(), [77; RANDOM_BYTES]);
            started.agent = Some(AgentId::new(at(), [77; RANDOM_BYTES]));
            let joined = Event::new(started).expect("an event");
            daemon.memory.run(|writing| {
                let joined = serde_json::to_string(&joined).expect("JSON");
                let written = writing.writer().append(vec![joined]);
                written.expect("the store takes it");
            });
            daemon.memory.run(|_| ());
        }
        let left = left(&daemon, &folder);
        unprompted(&folder);
        if case.ends_with("recorded before") {
            let mut texts = ends_of(&left);
            if case.starts_with("prompted") {
                texts.push(prompt_text(&daemon, brief.clone().expect("a brief")));
            }
            if case.starts_with("started") {
                let record = of_kind(&daemon, "session.launched").remove(0);
                let harness_id = left.harness_id.clone().expect("the id of its harness");
                texts.insert(0, start_text(&record, harness_id));
            }
            daemon.memory.run(|writing| {
                writing.writer().append(texts).expect("the store takes it");
            });
            daemon.memory.run(|_| ());
        }
        let hears = Arc::new(Hears {
            memory: Arc::clone(&daemon.memory),
            refuses: AtomicUsize::new(usize::from(case == "not kept at first")),
            told: Mutex::default(),
        });
        daemon.writer = Arc::clone(&hears) as Arc<dyn Write>;
        let mut own = (case == "not answered at first").then(|| busy_keeper(&folder));
        for start in ["the next", "a later"] {
            let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
            daemon.start(&mut again);
            if let Some(own) = own.take() {
                daemon.within("the part says that it does not know it yet", || {
                    daemon.diagnosed().contains("that is not settled yet")
                });
                assert!(
                    ends(&daemon).is_empty(),
                    "a session is ended that may have its brief"
                );
                std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
            }
            daemon.within("the launch is kept no longer", || {
                left_launching(home.folder()) == 0
            });
            daemon.within("nothing of the session runs", || {
                !folder.join(REACH).exists() && !folder.join(TREE).exists()
            });
            let says = "look at cut in crates/hive/src/daemon/launched/part.rs";
            assert_eq!(ends(&daemon), ["lost"], "{case}, {start} start: {says}");
            let of_run = run_ends(&daemon);
            let over: &[RunOutcome] = if case == "joined by another" {
                &[]
            } else {
                &[RunOutcome::NotStarted]
            };
            assert_eq!(of_run, over, "{case}, {start} start: {says}");
            let told = NotBriefed {
                session,
                run: left.run,
                agent: left.agent,
                launch: left.event,
                brief: brief.clone(),
            };
            let heard = hears.told.lock().expect("the list");
            assert_eq!(*heard, [told], "{case}, {start} start: {says}");
            drop(heard);
            // The log is written by a thread of its own, so the line may still be on its way.
            daemon.within("the log says it", || daemon.diagnosed().contains(AGAIN));
            let said = daemon.diagnosed();
            let of_it = format!("a daemon ended while it launched the session {session}");
            for words in [AGAIN, &of_it] {
                let lines = said.lines().filter(|line| line.contains(words)).count();
                let settles = usize::from(case.starts_with("not ") && words != AGAIN);
                assert_eq!(lines, 1 + settles, "{case}, {start} start: {said}");
            }
        }
    }
}

/// The text of a prompt of the person for the session of `daemon`, whose words are `body`.
fn prompt_text(daemon: &Daemon, body: BodyRef) -> String {
    let mut prompt = of_kind(daemon, "session.launched").remove(0).into_fields();
    prompt.id = EventId::new(at(), [76; RANDOM_BYTES]);
    prompt.data = Data::SessionPrompted(session::Prompted::new(None, body));
    serde_json::to_string(&Event::new(prompt).expect("an event")).expect("JSON")
}

/// The keeper of a session says that it was given no prompt, and the session may work all the same: its stream holds a
/// turn, as of one that a hook of the profile gave its first words, the log holds a turn or a prompt, or a hook of it is
/// still on its way to the log. It goes on then, and the log of the daemon says so and how to stop it. A hook that says
/// nothing of a turn is waited for as well, and the session is ended once it is in the log.
#[test]
fn a_session_that_may_be_at_work_goes_on_and_the_log_says_how_to_stop_it() {
    for case in [
        "a turn in the stream",
        "a prompt in the log",
        "a hook of a turn on its way",
        "a hook that says nothing of a turn",
    ] {
        let home = Home::new("launched-part-at-work").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(1));
        daemon.within("the launch is done", || left_launching(home.folder()) == 0);
        drop(launched);
        let left = left(&daemon, &folder);
        unprompted(&folder);
        let hears = Arc::new(Hears {
            memory: Arc::clone(&daemon.memory),
            refuses: AtomicUsize::new(0),
            told: Mutex::default(),
        });
        daemon.writer = Arc::clone(&hears) as Arc<dyn Write>;
        let writes = |text: String| {
            daemon.memory.run(|writing| {
                let written = writing.writer().append(vec![text]);
                written.expect("the store takes it");
            });
            daemon.memory.run(|_| ());
        };
        let by_hook = case.starts_with("a hook");
        match case {
            "a turn in the stream" => {
                let mut stream = std::fs::File::options();
                let stream = stream.append(true).open(folder.join(STREAM));
                let line = b"{\"type\":\"assistant\",\"message\":{\"content\":[]}}\n";
                io::Write::write_all(&mut stream.expect("the stream"), line).expect("a line");
            }
            "a prompt in the log" => {
                let started = of_kind(&daemon, "agent.started").remove(0).into_fields();
                let Data::AgentStarted(agent) = started.data else {
                    panic!("no start of an agent: {:?}", started.data);
                };
                writes(prompt_text(&daemon, agent.brief.expect("a brief")));
            }
            _ => {
                let harness_id = left.harness_id.as_ref().expect("the id of its harness");
                let body = serde_json::json!({ "session_id": harness_id.as_str() }).to_string();
                let stamp = Stamp {
                    at: at(),
                    seed: [3; SEED_BYTES],
                };
                spool::keep(home.folder(), HARNESS, &stamp, body.as_bytes(), &BOUND)
                    .expect("the hook waits in the spool");
            }
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut again);
        if by_hook {
            daemon.within("the part says that it does not know it yet", || {
                daemon
                    .diagnosed()
                    .contains("a hook of it is not in the log yet")
            });
            assert!(ends(&daemon).is_empty(), "{case}");
            if case == "a hook of a turn on its way" {
                let mut turn = of_kind(&daemon, "session.launched").remove(0).into_fields();
                turn.id = EventId::new(at(), [75; RANDOM_BYTES]);
                turn.source = Source::Hook;
                turn.actor = None;
                turn.turn = Some(TurnId::new(at(), [75; RANDOM_BYTES]));
                turn.data = Data::TurnStarted(turn::Started { harness_id: None });
                let turn = Event::new(turn).expect("an event");
                writes(serde_json::to_string(&turn).expect("JSON"));
            }
            let spooled = home.folder().join(spool::SPOOL).join(HARNESS);
            std::fs::remove_dir_all(spooled).expect("the daemon took the hook");
        }
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        let is_ended = case == "a hook that says nothing of a turn";
        let told = hears.told.lock().expect("the list").len();
        assert_eq!(told, usize::from(is_ended), "{case}");
        assert_eq!(ends(&daemon).len(), usize::from(is_ended), "{case}");
        assert_eq!(run_ends(&daemon).len(), usize::from(is_ended), "{case}");
        let stops = format!("where it does nothing, hive steer stop {session} ends it");
        let expected = if is_ended { AGAIN } else { &stops };
        daemon.within("the log says it", || daemon.diagnosed().contains(expected));
        let said = daemon.diagnosed();
        assert_eq!(
            said.matches(&stops).count(),
            usize::from(!is_ended),
            "{case}: {said}"
        );
        assert_eq!(
            said.matches(AGAIN).count(),
            usize::from(is_ended),
            "{case}: {said}"
        );
        if !is_ended {
            assert!(folder.join(REACH).exists(), "{case}: its keeper runs on");
        }
    }
}

/// What waited in the spool as the daemon started is in the log within a moment, so the first look says nothing of it. Here
/// it leaves as the second look begins.
#[test]
fn a_hook_that_is_on_its_way_for_a_moment_is_not_said() {
    let home = Home::new("launched-part-moment").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, _, folder) = one_session(&home, &kit, turns(1));
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    drop(launched);
    let left = left(&daemon, &folder);
    let harness_id = left.harness_id.as_ref().expect("the id of its harness");
    let waits = (home.folder().join(spool::SPOOL).join(HARNESS)).join("waits");
    std::fs::create_dir_all(&waits).expect("a folder");
    let hook = waits.join(format!("{}.log", left.session));
    std::fs::write(&hook, harness_id.as_str()).expect("it waits");
    let goes = hook.clone();
    unprompted_and(&folder, move |before| {
        if before == 1 {
            std::fs::remove_file(&goes).expect("it is in the log");
        }
    });
    let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut again);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert!(!hook.exists(), "it was looked at twice");
    daemon.within("the log says it", || daemon.diagnosed().contains(AGAIN));
    let said = daemon.diagnosed();
    assert!(!said.contains("that is not settled yet"), "{said}");
}

/// Puts a port that refuses each ask, as a keeper of a build that does not know the ask, in the place of the keeper of the
/// session in `folder`, and gives the bytes of the keeper's own reach.
fn refusing_keeper(folder: &Path) -> Vec<u8> {
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let reach: Reach = serde_json::from_slice(&own).expect("the reach reads");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    let refusing = serde_json::to_vec(&Reach {
        port,
        ..reach.clone()
    })
    .expect("JSON");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(WAIT));
            if ask_heard(&stream, &reach.proof).is_some() {
                let why = "no ask of a keeper".into();
                let _ = write_tell(&mut &stream, &Tell::Refused { why }, &[]);
            }
        }
    });
    std::fs::write(folder.join(REACH), refusing).expect("the reach");
    own
}

/// Where the keeper does not answer in time, the launch is left to the next start of the daemon. The person may work in the
/// session until then, and a session in which anybody works is none that waits for its brief: it goes on, although its
/// keeper says that it was given no prompt. One that still waits then is ended.
#[test]
fn a_session_in_which_the_person_works_goes_on_at_a_later_start() {
    for is_used in [true, false] {
        let home = Home::new("launched-part-used").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        daemon.within("the launch is done", || left_launching(home.folder()) == 0);
        drop(launched);
        left(&daemon, &folder);
        unprompted(&folder);
        let hears = Arc::new(Hears {
            memory: Arc::clone(&daemon.memory),
            refuses: AtomicUsize::new(0),
            told: Mutex::default(),
        });
        daemon.writer = Arc::clone(&hears) as Arc<dyn Write>;
        let own = busy_keeper(&folder);
        let mut keeper = helper(&kit, AGAIN_MOST);
        keeper.act_most = 1;
        let mut next = part_kept_by(every_seam(home.folder()), &Arc::default(), keeper);
        daemon.start(&mut next);
        daemon.within("the part leaves it to the next start", || {
            let said = daemon.diagnosed();
            said.contains("is left to the next start of the daemon")
        });
        assert_eq!(left_launching(home.folder()), 1, "the launch is kept");
        std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
        if is_used {
            daemon
                .ask(&next, "sessions.prompt", Some(session), &text(COUNT))
                .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
            daemon.within("the session works", || replays(&folder, COUNT) == 1);
        }
        drop(next);
        let mut last = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut last);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        let (over, told): (&[&str], usize) = if is_used { (&[], 0) } else { (&["lost"], 1) };
        assert_eq!(ends(&daemon), over, "used: {is_used}");
        assert_eq!(run_ends(&daemon).len(), told, "used: {is_used}");
        let heard = hears.told.lock().expect("the list").len();
        assert_eq!(heard, told, "used: {is_used}");
    }
}

/// Where a fault ends the thread that settles a launch that was cut, the next start of the part settles it. Until then the
/// session takes prompts, as where the thread tried for too long.
#[test]
fn a_session_takes_prompts_where_a_fault_ended_who_settles_its_launch() {
    let home = Home::new("launched-part-unsettled").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    drop(launched);
    left(&daemon, &folder);
    let writer = Arc::new(Faulty {
        memory: Arc::clone(&daemon.memory),
        faults: AtomicUsize::new(0),
    });
    daemon.writer = Arc::clone(&writer) as Arc<dyn Write>;
    unprompted_and(&folder, move |_| {
        writer.faults.store(EACH, Ordering::SeqCst);
    });
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    daemon.within("the log says that the thread ended", || {
        faults_said(&daemon) == 1
    });
    assert_eq!(left_launching(home.folder()), 1, "the launch is kept");
    daemon.within("the prompt is taken", || {
        let asked = daemon.ask(&next, "sessions.prompt", Some(session), &text(COUNT));
        asked.is_ok()
    });
}

/// A session that had its brief goes on, by the file that its own launch kept. So does one whose keeper refuses to say it,
/// as one of an earlier build does, and the log says so. Of one whose keeper is gone nobody says it either, and it is no
/// launch that never had its brief. What is kept of a launch is what an earlier build kept, so one that starts in between
/// reads it, and leaves nothing to a later start.
#[test]
fn a_launch_that_was_cut_after_its_brief_goes_on() {
    for case in ["known", "refused", "killed"] {
        let home = Home::new("launched-part-briefed").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let mut daemon = Daemon::new(home.folder()).with_kit(&kit, turns(2));
        let (asked, asks) = mpsc::channel();
        let (go, goes) = mpsc::channel();
        let mut seams = every_seam(home.folder());
        let goes = Mutex::new(goes);
        seams.definitions = Some(Arc::new(Waited { asked, goes }));
        let mut launched = part(seams, &kit, &Arc::default());
        daemon.start(&mut launched);
        let body = launch_body("Pick the apples.");
        let session = daemon
            .ask(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status))
            .expect("a launch names its session");
        asks.recv_timeout(WAIT).expect("the launch begins");
        let kept = std::fs::read_dir(home.folder().join(LAUNCHING)).expect("the folder");
        let kept = kept.flatten().next().expect("the launch is kept").path();
        let launching: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&kept).expect("the file")).expect("JSON");
        go.send(()).expect("it goes on");
        let says = || replays(&kept_folders(home.folder())[&session], "Pick the apples.");
        daemon.within("the launch is done, and the session has its brief", || {
            left_launching(home.folder()) == 0 && says() == 1
        });
        let folder = kept_folders(home.folder()).remove(&session).expect("kept");
        drop(launched);
        let fields = launching.as_object().expect("an object").keys();
        let fields: BTreeSet<&str> = fields.map(String::as_str).collect();
        let known = [
            "agent",
            "end",
            "event",
            "harness_id",
            "node",
            "run",
            "run_end",
            "session",
        ];
        assert_eq!(fields, BTreeSet::from(known), "an earlier build reads it");
        std::fs::write(&kept, launching.to_string()).expect("the file");
        let hears = Arc::new(Hears {
            memory: Arc::clone(&daemon.memory),
            refuses: AtomicUsize::new(0),
            told: Mutex::default(),
        });
        daemon.writer = Arc::clone(&hears) as Arc<dyn Write>;
        let own = (case == "refused").then(|| refusing_keeper(&folder));
        if case == "killed" {
            let bytes = std::fs::read(folder.join(REACH)).expect("the reach");
            let reach: Reach = serde_json::from_slice(&bytes).expect("the reach reads");
            hive_testkit::fake::orphan::kill(reach.keeper);
            assert!(gone_within(reach.keeper), "the keeper runs on");
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
        daemon.start(&mut again);
        daemon.within("the launch is kept no longer", || {
            left_launching(home.folder()) == 0
        });
        if let Some(own) = own {
            std::fs::write(folder.join(REACH), own).expect("its keeper answers again");
        }
        let told = || hears.told.lock().expect("the list").len();
        assert_eq!(told(), 0, "{case}");
        let stops = format!("where it does nothing, hive steer stop {session} ends it");
        let said = || daemon.diagnosed().matches(&stops).count();
        let is_said = usize::from(case == "refused");
        daemon.within("the log says it", || said() >= is_said);
        assert_eq!(said(), is_said, "{case}");
        if case == "killed" {
            continue;
        }
        daemon
            .ask(&again, "sessions.prompt", Some(session), &text(COUNT))
            .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
        daemon.within("the session goes on", || replays(&folder, COUNT) == 1);
        assert!(ends(&daemon).is_empty(), "{case}");
        assert!(run_ends(&daemon).is_empty(), "{case}");
        assert_eq!(told(), 0, "{case}");
    }
}

/// A launch whose keeper never started did not begin, also where a prompt of the person was recorded for its session
/// meanwhile: no harness was there to take it. So its session and its run end all the same.
#[test]
fn a_launch_that_never_began_ends_although_a_prompt_was_recorded_for_it() {
    let home = Home::new("launched-part-unbegun").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    launch_cut(&daemon, &kit, &daemon.memory);
    let started = of_kind(&daemon, "agent.started").remove(0).into_fields();
    let Data::AgentStarted(agent) = started.data else {
        panic!("no start of an agent: {:?}", started.data);
    };
    let body = agent.brief.expect("the log names the brief");
    let prompt = prompt_text(&daemon, body);
    daemon.memory.run(|writing| {
        let written = writing.writer().append(vec![prompt]);
        written.expect("the store takes it");
    });
    daemon.memory.run(|_| ());
    let mut next = part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut next);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"]);
    assert_eq!(run_ends(&daemon), [RunOutcome::NotStarted]);
}
