//! The carrying out of a rotation through the part, over the fake harness and the helpers of [`super`].

use std::collections::BTreeSet;

use hive::daemon::inbox::unbriefed::NotBriefed;
use hive::daemon::launched::commands::rotate::{Document, Rotating, Saw, StartsFrom};
use hive_core::event::session::{self, CarryHow};
use hive_core::event::tool;
use hive_core::placement::Tier;
use hive_core::spine::RotationCause;
use hive_orch::rotation::record::Before;

use super::super::spawn::ask_heard;
use super::unbriefed::{Hears, left, unprompted};
use super::*;

mod ends;
mod gate;
mod given_up;
mod over;
mod starts;

/// The document that the next session starts from.
const HANDOFF: &str = "# Handoff\n\nThe apples are picked.";

/// The place of the one session of `daemon`, which ended as `end` says.
fn place(daemon: &Daemon, end: Option<EndCause>) -> Before {
    let launched = &of_kind(daemon, "session.launched")[0];
    Before {
        run: launched.run.expect("a run"),
        agent: launched.agent.expect("an agent"),
        session: launched.session.expect("a session"),
        node: launched.node,
        end,
    }
}

/// What the log of `daemon` says of `session` now.
fn saw(daemon: &Daemon, session: SessionId) -> Saw {
    daemon.memory.run(|deciding| {
        let mut saw = None;
        deciding.view(&mut |reader| saw = Saw::of(reader, session, &mut |_| ()).ok());
        saw.expect("the log reads")
    })
}

/// The rotation of the session `before` into one that starts from [`HANDOFF`], decided now.
fn onward(daemon: &Daemon, before: Before) -> Rotating {
    let named = (folder_of(&daemon.home, before.session)).map(|folder| id_in(&folder));
    let not_kept = || ExternalId::from_reported("not-kept").expect("an id");
    Rotating {
        before,
        named: named.unwrap_or_else(not_kept),
        project: ProjectId::new(at(), [6; RANDOM_BYTES]),
        role: None,
        ran: placed_here(),
        tier: None,
        unknown_events: None,
        returns: false,
        from: StartsFrom {
            cause: RotationCause::Context,
            how: CarryHow::Handoff,
            document: Document::Made(HANDOFF.into()),
        },
        words: None,
        actor: Actor::Person { person: person() },
        node: before.node,
        at: at(),
        saw: saw(daemon, before.session),
        laid: None,
    }
}

/// Has `part` carry `rotating` out, over a script in which the session takes prompts, and gives the session
/// that the work goes on in.
fn rotate(
    daemon: &Daemon,
    part: &Launched,
    kit: &Path,
    rotating: Rotating,
) -> Result<SessionId, Answer> {
    rotate_then(daemon, part, kit, rotating, |_| ())
}

/// The same, and `then` right after the record and in its job: the part does nothing of the rotation before that, since it
/// waits for the writer.
fn rotate_then(
    daemon: &Daemon,
    part: &Launched,
    kit: &Path,
    rotating: Rotating,
    then: impl FnOnce(&mut dyn Deciding),
) -> Result<SessionId, Answer> {
    let recording = part.commands().rotate(rotating)?;
    let harness_id = recording
        .harness_id()
        .expect("a rotation names its session");
    script(kit, harness_id, turns(3));
    let session = recording.session().expect("a session");
    recorded_then(daemon, recording, then).map(|()| session)
}

/// Has `part` end the session before of `rotating` by its rest, as [`rotate_then`] does with `then`.
fn rest_then(
    daemon: &Daemon,
    part: &Launched,
    rotating: Rotating,
    then: impl FnOnce(&mut dyn Deciding),
) -> Result<(), Answer> {
    let Rotating {
        before,
        actor,
        at,
        saw,
        ..
    } = rotating;
    let recording = part.commands().rest(before, actor, at, saw)?;
    recorded_then(daemon, recording, then)
}

/// Has the writer take `recording`, and do `then` in the same job.
fn recorded_then(
    daemon: &Daemon,
    recording: Recording,
    then: impl FnOnce(&mut dyn Deciding),
) -> Result<(), Answer> {
    let decided = daemon.memory.run(|deciding| {
        let decided = recording.record(deciding);
        then(deciding);
        decided
    });
    match decided {
        Ok(Decided::Recorded { .. }) => Ok(()),
        Ok(Decided::Refused(answer)) => Err(answer),
        Err(error) => panic!("the record is not written: {error}"),
    }
}

/// A session of the part whose launch is done, whose start stands in the log, as that of every session that runs, and
/// whose daemon waits a moment alone for its threads as it stops.
fn began(home: &Home, kit: &Path) -> (Daemon, Launched, SessionId, PathBuf) {
    let mut daemon = Daemon::new(home.folder()).with_kit(kit, turns(3));
    daemon.grace = Duration::from_millis(200);
    let (daemon, part, session, folder) = one_session_of(daemon, home.folder(), kit);
    daemon.within("the launch is done", || left_launching(home.folder()) == 0);
    let source = r#","source":"startup""#;
    hook(&daemon, &part, &id_in(&folder), "SessionStart", source);
    (daemon, part, session, folder)
}

/// A port in the place of a keeper, which hands on what the keeper is asked and holds the ask for the end back until the
/// test lets it go, or ends.
struct EndHeld {
    goes: Arc<AtomicBool>,
    asked: Arc<AtomicUsize>,
    /// The reach of the keeper itself.
    own: Vec<u8>,
}

impl EndHeld {
    /// The one in the place of the keeper of the session in `folder`.
    fn before(folder: &Path) -> Self {
        let bytes = std::fs::read(folder.join(REACH)).expect("the reach");
        let own: Reach = serde_json::from_slice(&bytes).expect("the reach reads");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("the port's address").port();
        let held = Self {
            goes: Arc::default(),
            asked: Arc::default(),
            own: bytes,
        };
        let reach = Reach {
            port,
            ..own.clone()
        };
        let (goes, asked) = (Arc::clone(&held.goes), Arc::clone(&held.asked));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (own, goes, asked) = (own.clone(), Arc::clone(&goes), Arc::clone(&asked));
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(WAIT));
                    let Some(ask) = ask_heard(&stream, &own.proof) else {
                        return;
                    };
                    if matches!(ask, Ask::End) {
                        asked.fetch_add(1, Ordering::SeqCst);
                        let (_open, pause) = mpsc::channel::<()>();
                        while !goes.load(Ordering::SeqCst) {
                            let _ = pause.recv_timeout(Duration::from_millis(10));
                        }
                    }
                    let Ok(mut answers) = hive::daemon::launched::keeper::ask(&own, &ask) else {
                        return;
                    };
                    let _ = answers.get_ref().set_read_timeout(None);
                    let _ = io::copy(&mut answers, &mut &stream);
                });
            }
        });
        let reach = serde_json::to_vec(&reach).expect("JSON");
        std::fs::write(folder.join(REACH), reach).expect("the reach");
        held
    }

    /// Waits until the keeper is asked for the end.
    fn is_asked(&self, daemon: &Daemon) {
        daemon.within("the keeper is asked for the end", || {
            self.asked.load(Ordering::SeqCst) > 0
        });
    }

    /// Lets the ask for the end go to the keeper.
    fn lets_go(&self) {
        self.goes.store(true, Ordering::SeqCst);
    }
}

impl Drop for EndHeld {
    fn drop(&mut self) {
        self.lets_go();
    }
}

/// The ends of `session` in the log of `daemon`, each with who had it ended.
fn ends_of(daemon: &Daemon, session: SessionId) -> Vec<(EndCause, Option<Actor>)> {
    of_kind(daemon, "session.ended")
        .into_iter()
        .filter(|event| event.session == Some(session))
        .filter_map(|event| match &event.data {
            Data::SessionEnded(ended) => Some((ended.cause, event.actor.clone())),
            _ => None,
        })
        .collect()
}

/// The end of the session `before` that stands in the run tree.
fn stands(daemon: &Daemon, before: Before) -> Option<EndCause> {
    let stores = daemon.memory.0.lock().expect("the store");
    let tree = tree_of(&stores);
    let sessions = tree.sessions(before.agent);
    let record = sessions.iter().find(|record| record.id == before.session);
    let record = record.expect("the tree holds the session");
    record.end.as_ref().map(|end| end.cause)
}

/// The folder in which the launches kept the session `session`, by the ids of the log.
fn folder_of(home: &Path, session: SessionId) -> Option<PathBuf> {
    kept_folders(home).remove(&session)
}

/// The start of a turn in the session of `launched` at `at`, another one for each `of`.
fn turn_in(launched: &Event, of: u8, at: Timestamp) -> String {
    let harness_id = ExternalId::from_reported(&format!("prompt-{of}")).expect("an id");
    let session = launched.session.expect("a launch names its session");
    let mut fields = EventFields {
        id: EventId::new(at, [of; RANDOM_BYTES]),
        at,
        turn: Some(TurnId::derived(session, &harness_id)),
        actor: None,
        data: turn::Started {
            harness_id: Some(harness_id),
        }
        .into(),
        ..(**launched).clone()
    };
    if let Some(key) = fields.key() {
        fields.id = EventId::derived(&key);
    }
    let event = Event::new(fields).expect("an event");
    serde_json::to_string(&event).expect("its text")
}

/// The words of a refusal.
fn words_of(answer: &Answer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// Waits longer than what waits for nothing takes.
fn a_while() {
    let (_open, pause) = mpsc::channel::<()>();
    let _ = pause.recv_timeout(Duration::from_millis(1_500));
}

/// The kinds of the events of `daemon` that a launch, a rotation and an end write.
fn story(daemon: &Daemon) -> Vec<String> {
    daemon
        .memory
        .kinds()
        .into_iter()
        .filter(|kind| {
            [
                "run.started",
                "run.ended",
                "agent.started",
                "session.launched",
                "session.resumed",
                "session.prompted",
                "session.ended",
            ]
            .contains(&kind.as_str())
        })
        .collect()
}

/// The next session begins only once the one before has left its folder: while a line of the stream of the
/// session before is not taken, its harness has ended and still nothing of the next one runs.
#[test]
fn the_next_session_begins_only_once_the_one_before_left_its_folder() {
    let home = Home::new("launched-rotate-order").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, before, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let taken = Arc::new(Taken::default());
    let intake = Arc::new(Gated {
        taken: Arc::clone(&taken),
        closed: before,
        open: AtomicBool::new(false),
        handed: AtomicUsize::new(0),
    });
    let mut part = part_into(
        home.folder(),
        &kit,
        Arc::clone(&intake) as Arc<dyn Intake>,
        60_000,
    );
    daemon.start(&mut part);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, place(&daemon, None)))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
    daemon.within("the session before is stopped", || {
        !folder.join(REACH).exists()
    });
    a_while();
    assert_eq!(
        part.held(),
        [before],
        "look at left in crates/hive/src/daemon/launched/part.rs"
    );
    assert_eq!(
        folder_of(home.folder(), next),
        None,
        "two sessions of one agent at once"
    );
    intake.open.store(true, Ordering::SeqCst);
    daemon.within("the next session begins", || part.held() == [next]);
    assert!(!folder.join(KEPT).exists());
    let folder = folder_of(home.folder(), next).expect("the next session is kept");
    daemon.within("the next session starts from the handoff", || {
        replayed(&folder, HANDOFF)
    });
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    assert_eq!(
        story(&daemon),
        [
            "run.started",
            "agent.started",
            "session.launched",
            "session.ended",
            "session.launched"
        ]
    );
    assert_eq!(ends(&daemon), ["rotated"]);
    let [first, second] = &of_kind(&daemon, "session.launched")[..] else {
        panic!("not two launches");
    };
    assert_eq!((second.run, second.agent), (first.run, first.agent));
    let Data::SessionLaunched(launched) = &second.data else {
        panic!("no launch");
    };
    assert_eq!(launched.continues, Some(before));
    assert_eq!(launched.rotation, Some(RotationCause::Context));
}

/// The daemon asks the keeper of a session what a command left behind in it, and where the keeper is not there or
/// does not answer it says why, never that there is nothing.
#[test]
fn the_keeper_of_a_session_says_what_was_left_behind_in_it() {
    let home = Home::new("launched-rotate-left").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let orphans = Orphans::of(&kit);
    let mut steps = turns(3);
    steps.insert(1, Step::Orphan { new_session: false });
    let (daemon, part, session, folder) = one_session(&home, &kit, steps);
    the_orphan(&orphans);
    assert_eq!(part.commands().left_behind(session), Ok(1));
    let other = SessionId::new(at(), [9; RANDOM_BYTES]);
    let of_nobody = part.commands().left_behind(other);
    assert!(of_nobody.is_err_and(|why| why.contains("does not hold")));
    let own = busy_keeper(&folder);
    assert!(part.commands().left_behind(session).is_err());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    assert_eq!(part.commands().left_behind(session), Ok(1));
    drop((daemon, part));
}

/// A daemon that is killed between the stop and the launch does the stop at its next start, and says once
/// that the next session did not begin. The run of the agent goes on, and no later start says it again.
#[test]
fn a_daemon_killed_between_the_stop_and_the_launch_says_that_the_next_session_did_not_begin() {
    for stopped in [false, true] {
        let home = Home::new("launched-rotate-cut").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, before, folder) = began(&home, &kit);
        let held = EndHeld::before(&folder);
        rotate(
            &daemon,
            &launched,
            &kit,
            onward(&daemon, place(&daemon, None)),
        )
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
        // The daemon goes while the keeper has not answered the stop.
        held.is_asked(&daemon);
        drop(launched);
        assert_eq!(
            (left_pending(&folder), left_launching(home.folder())),
            (1, 1)
        );
        std::fs::write(folder.join(REACH), &held.own).expect("the keeper answers again");
        let launching = std::fs::read_dir(home.folder().join(LAUNCHING))
            .expect("the folder")
            .flatten()
            .next()
            .expect("the launch is kept")
            .path();
        let kept = std::fs::read(&launching).expect("the file");
        if stopped {
            // The daemon that did the stop goes before the launch.
            std::fs::remove_file(&launching).expect("the file goes");
            let mut part = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
            daemon.start(&mut part);
            daemon.within("the stop is done", || !folder.join(KEPT).exists());
            drop(part);
            std::fs::write(&launching, &kept).expect("the file");
        }
        for _ in 0..2 {
            std::fs::write(&launching, &kept).expect("the file");
            let mut part = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
            daemon.start(&mut part);
            daemon.within("nothing is left to do", || {
                part.held().is_empty() && left_launching(home.folder()) == 0
            });
            assert!(!folder.join(KEPT).exists(), "the session {before} is left");
            assert_eq!(ends(&daemon), ["rotated", "lost"]);
            assert!(run_ends(&daemon).is_empty(), "the run ends with its agent");
            assert!(kept_folders(home.folder()).is_empty());
        }
    }
}

/// A session that rests ends as rotated, and nothing begins, whatever time goes by. The next word to the agent
/// starts the next one, which goes on from that session.
#[test]
fn a_session_that_rests_ends_and_the_next_one_waits_for_a_word() {
    let home = Home::new("launched-rotate-rests").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = one_session(&home, &kit, turns(3));
    let rests = |saw: Saw| {
        let actor = Actor::Person { person: person() };
        let recording = part
            .commands()
            .rest(place(&daemon, None), actor, at(), saw)
            .unwrap_or_else(|answer| panic!("the end is refused: {}", words_of(&answer)));
        daemon
            .memory
            .run(|deciding| recording.record(deciding))
            .expect("the store takes it")
    };
    let seen = saw(&daemon, before);
    assert!(matches!(rests(seen.clone()), Decided::Recorded { .. }));
    // One that was decided at the same time finds the session ended.
    assert!(matches!(rests(seen), Decided::Refused(answer) if answer.status == 422));
    daemon.within("the session is over", || {
        part.held().is_empty() && folder_of(home.folder(), before).is_none()
    });
    a_while();
    assert_eq!(ends(&daemon), ["rotated"]);
    assert_eq!(of_kind(&daemon, "session.launched").len(), 1);
    assert_eq!(
        (left_pending(&folder), left_launching(home.folder())),
        (0, 0)
    );
    assert!(run_ends(&daemon).is_empty());

    let rotating = Rotating {
        words: Some(COUNT.into()),
        ..onward(&daemon, place(&daemon, Some(EndCause::Rotated {})))
    };
    let next = rotate(&daemon, &part, &kit, rotating)
        .unwrap_or_else(|answer| panic!("the word is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || part.held() == [next]);
    let launches = of_kind(&daemon, "session.launched");
    let Data::SessionLaunched(launched) = &launches[1].data else {
        panic!("no launch");
    };
    assert_eq!(launched.continues, Some(before));
    assert_eq!(ends(&daemon), ["rotated"]);
}

/// The later will of the person: a prompt to the session before, as its keeper is not asked to end it yet, takes the
/// rotation back. The session goes on, and the next one does not begin. So no prompt that was taken is lost, also where
/// the thread of the session looked at the stop before it had the prompt.
#[test]
fn a_prompt_of_the_person_after_the_rotation_takes_it_back() {
    let home = Home::new("launched-rotate-back").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = began(&home, &kit);
    let prompt = recording(&part, "sessions.prompt", Some(before), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    let rotating = onward(&daemon, place(&daemon, None));
    let next = rotate_then(&daemon, &part, &kit, rotating, |deciding| {
        // The thread of the session has the stop by then, and waits for the writer to say that its record is kept.
        a_while();
        let decided = prompt.record(deciding);
        assert!(matches!(decided, Ok(Decided::Recorded { .. })));
    })
    .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
    let given_up = format!(
        "the stop of the session {before} is given up: the person prompted the session after it"
    );
    daemon.within("the prompt goes ahead of the stop", || {
        daemon.diagnosed().contains(&given_up)
    });
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    daemon.within("the next session is said not to begin", || {
        ends(&daemon) == ["rotated", "lost"] && left_launching(home.folder()) == 0
    });
    let words =
        format!("the launch of the session {next} is not sent: the session before it goes on");
    daemon.within("why is said", || daemon.diagnosed().contains(&words));
    assert_eq!(part.held(), [before]);
    assert!(run_ends(&daemon).is_empty());
}

/// A daemon that lets each command go and no act begin, as where steer goes off right before the one write of a prompt.
struct LetsNoAct;

impl Lets for LetsNoAct {
    fn answer(&self, _record: EventId) -> Option<bool> {
        Some(true)
    }

    fn command(&self) -> bool {
        true
    }

    fn acts(&self, _session: SessionId) -> Option<hive::daemon::launched::acts::Acting> {
        None
    }
}

/// Such a prompt that steer off keeps from the session gives the stop of the rotation back no more, as it does with any
/// other stop: the next session was called off by it, and the agent would be left with none.
#[test]
fn a_prompt_that_steer_off_keeps_back_gives_no_rotation_back() {
    let home = Home::new("launched-rotate-kept-back").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = began(&home, &kit);
    part.asks(Arc::new(LetsNoAct));
    let prompt = recording(&part, "sessions.prompt", Some(before), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    let rotating = onward(&daemon, place(&daemon, None));
    rotate_then(&daemon, &part, &kit, rotating, |deciding| {
        let decided = prompt.record(deciding);
        assert!(matches!(decided, Ok(Decided::Recorded { .. })));
    })
    .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
    daemon.within("the prompt is not sent", || {
        let said = daemon.diagnosed();
        said.contains("the daemon lets no prompt into a session now")
    });
    daemon.within("nothing of it is kept, and no next session begins", || {
        left_pending(&folder) == 0 && left_launching(home.folder()) == 0
    });
    a_while();
    assert_eq!(part.held(), [before], "{}", daemon.diagnosed());
    assert_eq!(ends(&daemon), ["rotated", "lost"]);
    assert_eq!(replays(&folder, COUNT), 0);
    assert!(run_ends(&daemon).is_empty());
}

/// A stop of the session before, after the rotation and while that one is still there, ends the work of the
/// agent: the next session does not begin.
#[test]
fn a_stop_after_the_rotation_calls_the_next_session_off() {
    let home = Home::new("launched-rotate-off").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = began(&home, &kit);
    let held = EndHeld::before(&folder);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, place(&daemon, None)))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
    held.is_asked(&daemon);
    daemon
        .ask(&part, "sessions.stop", Some(before), &serde_json::json!({}))
        .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
    held.lets_go();
    daemon.within("both sessions are over", || {
        part.held().is_empty() && left_launching(home.folder()) == 0
    });
    assert_eq!(folder_of(home.folder(), next), None);
    assert_eq!(
        stands(&daemon, place(&daemon, None)),
        Some(EndCause::Stopped {})
    );
    assert_eq!(ends_of(&daemon, next), [(EndCause::Lost {}, None)]);
    assert!(run_ends(&daemon).is_empty());
}

/// What the person said as the session was rotated ends the first prompt of the next one, and the record
/// names it as a prompt, under the id by which the harness reports the turn.
#[test]
fn what_the_person_said_reaches_the_next_session_with_the_handoff() {
    let home = Home::new("launched-rotate-words").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, _) = one_session(&home, &kit, turns(3));
    let next = rotate(
        &daemon,
        &part,
        &kit,
        Rotating {
            words: Some(COUNT.into()),
            ..onward(&daemon, place(&daemon, None))
        },
    )
    .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
    daemon.within("the next session begins", || part.held() == [next]);
    let folder = folder_of(home.folder(), next).expect("the next session is kept");
    daemon.within("both reach the next session", || {
        replays(&folder, &format!("{HANDOFF}\n\n{COUNT}")) == 1
    });
    let prompted = &of_kind(&daemon, "session.prompted")[..];
    let [prompted] = prompted else {
        panic!("{} prompts are recorded", prompted.len());
    };
    assert_eq!(prompted.session, Some(next));
    let Data::SessionPrompted(prompted) = &prompted.data else {
        panic!("no prompt");
    };
    // The keeper refuses a prompt of an id that it wrote, and the first prompt was written under this one.
    let id = prompted.prompt.as_ref().expect("the id of the prompt");
    let sent = |id: &ExternalId| {
        KeeperSpawn::new(
            std::env::current_exe().expect("the path of the test executable"),
            vec![
                HELPER.into(),
                "--exact".into(),
                "--ignored".into(),
                ONE_THREAD.into(),
            ],
            Arc::new(SystemClock),
            Diagnostics::new().0,
        )
        .send(
            folder.to_str().expect("a folder of text"),
            &hive_claude::steer::prompt("Go on.", Some(id)),
        )
        .is_ok()
    };
    assert!(
        !sent(id),
        "the session was given the prompt under another id"
    );
    let another = ExternalId::from_reported("0d6b4ff2-7c1e-4b3a-9f0e-5a2c8d7e1b64");
    assert!(sent(&another.expect("an id")));
}

/// Two rotations of one agent that are asked for at once give one launch, whether its session lives or had
/// ended: what was decided is judged again as it is recorded.
#[test]
fn two_rotations_of_one_agent_asked_for_at_once_give_one_launch() {
    for ended in [false, true] {
        let home = Home::new("launched-rotate-twice").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, before, _) = one_session(&home, &kit, turns(3));
        if ended {
            daemon
                .ask(&part, "sessions.stop", Some(before), &serde_json::json!({}))
                .unwrap_or_else(|answer| panic!("the stop is refused: {}", answer.status));
            daemon.within("the session is let go", || part.held().is_empty());
            // What ended is not ended by its rest.
            let of = place(&daemon, Some(EndCause::Stopped {}));
            let rests = rest_then(&daemon, &part, onward(&daemon, of), |_| ());
            assert_eq!(rests.map_err(|answer| answer.status), Err(422));
            assert_eq!(ends(&daemon), ["stopped"]);
        }
        let end = ended.then_some(EndCause::Stopped {});
        let asked = [(); 3].map(|()| {
            let recording = part
                .commands()
                .rotate(onward(&daemon, place(&daemon, end)))
                .unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
            let harness_id = recording
                .harness_id()
                .expect("a rotation names its session");
            script(&kit, harness_id, turns(3));
            recording
        });
        let mut next = None;
        for (count, recording) in asked.into_iter().enumerate() {
            if count == 2 {
                // Also once the next session is there and its launch is kept no longer.
                daemon.within("the next session begins", || {
                    part.held() == next.as_slice() && left_launching(home.folder()) == 0
                });
            }
            let session = recording.session();
            let decided = daemon.memory.run(|deciding| recording.record(deciding));
            match decided.expect("the log reads") {
                Decided::Recorded { .. } if count == 0 => next = session,
                Decided::Refused(answer) if count > 0 => assert_eq!(answer.status, 409),
                _ => panic!("rotation {count} of an agent whose session ended: {ended}"),
            }
        }
        assert_eq!(of_kind(&daemon, "session.launched").len(), 2);
    }
}

/// What came since a decision counts once. A prompt, a turn that began, a resume and an end refuse its job by their place
/// in the log, whatever time they have. Work and the end of a turn refuse it by their time, so that a hook that waited in
/// the spool does not, and not where the person ends what works. What is no work refuses nothing, and what this build
/// cannot read counts as work.
#[test]
fn what_came_since_a_decision_refuses_its_rotation() {
    let second = |of: i64| Timestamp::from_unix_millis(at().unix_millis() + of * 1_000);
    let agent = AgentId::new(at(), [2; RANDOM_BYTES]);
    let session = SessionId::derived(
        &harness(),
        None,
        &ExternalId::from_reported("session").expect("an id"),
    );
    let of_log = |id: u8, at: i64, data: Data| {
        let by_hive = matches!(data, Data::SessionLaunched(_) | Data::SessionPrompted(_));
        let in_turn = matches!(
            data,
            Data::TurnStarted(_) | Data::TurnEnded(_) | Data::ToolCalled(_)
        );
        let at = second(at).expect("a time");
        let event = Event::new(EventFields {
            id: EventId::new(at, [id; RANDOM_BYTES]),
            at,
            node: NodeId::new(super::at(), [7; RANDOM_BYTES]),
            source: if by_hive { Source::Hive } else { Source::Hook },
            run: Some(RunId::new(super::at(), [1; RANDOM_BYTES])),
            agent: Some(agent),
            session: Some(session),
            turn: in_turn.then(|| TurnId::new(super::at(), [4; RANDOM_BYTES])),
            actor: by_hive.then(|| Actor::Person { person: person() }),
            data,
        });
        serde_json::to_string(&event.expect("an event")).expect("its text")
    };
    let compacted = || session::Compacted {
        context_before: None,
        context_after: None,
    };
    let calls = || tool::Called {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("a name"),
        class: None,
    };
    let unread = of_log(9, 41, compacted().into()).replace("session.compacted", "session.dreamt");
    let ends = turn::Ended::of(TurnEndCause::Finished {});
    let begins = turn::Started { harness_id: None };
    let resumes = session::Resumed {
        rotation: None,
        placement: None,
    };
    let closes = session::Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    };
    let body = BodyRef::try_from(format!("sha256:{}", "a".repeat(64))).expect("a body");
    let prompts = session::Prompted::new(None, body);
    for (name, text, refuses, refuses_a_cut) in [
        ("nothing", None, false, false),
        ("a call", Some(of_log(9, 41, calls().into())), true, false),
        (
            "a call that came late",
            Some(of_log(9, 39, calls().into())),
            false,
            false,
        ),
        (
            "an end of a turn",
            Some(of_log(9, 41, ends.into())),
            true,
            false,
        ),
        (
            "a compaction",
            Some(of_log(9, 41, compacted().into())),
            false,
            false,
        ),
        ("what does not read", Some(unread), true, false),
        ("a turn", Some(of_log(9, 39, begins.into())), true, true),
        ("a prompt", Some(of_log(9, 39, prompts.into())), true, true),
        ("a resume", Some(of_log(9, 39, resumes.into())), true, true),
        ("an end", Some(of_log(9, 39, closes.into())), true, true),
    ] {
        let memory = Memory::new();
        let adds = |text: String| {
            memory.run(|deciding| {
                let added = deciding.writer().append(vec![text]);
                added.expect("the store takes it");
            });
        };
        let launched = session::Launched {
            rotation: None,
            carry: None,
            continues: None,
        };
        adds(of_log(5, 0, launched.into()));
        adds(of_log(6, 40, compacted().into()));
        let saw = memory.run(|deciding| {
            let mut saw = None;
            deciding.view(&mut |reader| saw = Saw::of(reader, session, &mut |_| ()).ok());
            saw.expect("the log reads")
        });
        let mut cut = saw.clone();
        cut.cuts();
        if let Some(text) = text {
            adds(text);
        }
        for (saw, expected) in [(saw, refuses), (cut, refuses_a_cut)] {
            let went_on = memory.run(|deciding| saw.went_on(session, &*deciding));
            assert_eq!(went_on.expect("the log reads"), expected, "{name}");
        }
    }
}

/// A session whose turn started after the decision is not rotated by it. One whose turn from before it only
/// came again, as from its transcript, is.
#[test]
fn a_session_that_went_on_since_the_decision_is_not_rotated() {
    for (later, rests) in [(true, false), (false, false), (true, true), (false, true)] {
        let home = Home::new("launched-rotate-went-on").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, ..) = one_session(&home, &kit, turns(3));
        let launched = of_kind(&daemon, "session.launched").remove(0);
        let comes = |text: &String| {
            daemon.memory.run(|deciding| {
                let texts = vec![text.clone()];
                deciding.writer().append(texts).expect("the store takes it");
            });
        };
        comes(&turn_in(&launched, 77, at()));
        let rotating = onward(&daemon, place(&daemon, None));
        let commands = part.commands();
        let recording = if rests {
            commands.rest(rotating.before, rotating.actor, at(), rotating.saw)
        } else {
            commands.rotate(rotating)
        };
        let recording =
            recording.unwrap_or_else(|answer| panic!("the rotation is refused: {}", answer.status));
        if let Some(harness_id) = recording.harness_id() {
            script(&kit, harness_id, turns(3));
        }
        if later {
            comes(&turn_in(&launched, 78, at()));
        } else {
            // The store holds the earlier of two tellings of one turn, and gives it at a place of its own.
            let earlier = Timestamp::from_unix_millis(at().unix_millis() - 1).expect("a time");
            daemon
                .memory
                .takes_the_place(&turn_in(&launched, 77, earlier));
        }
        let decided = daemon.memory.run(|deciding| recording.record(deciding));
        let refused = matches!(decided.expect("the log reads"), Decided::Refused(_));
        assert_eq!(refused, later, "{rests}");
        assert_eq!(ends(&daemon).is_empty(), later, "{rests}");
        assert_eq!(
            of_kind(&daemon, "session.launched").len(),
            if later || rests { 1 } else { 2 }
        );
    }
}

/// The steps of a session that says of itself that it rests, once its first turn is over.
fn at_rest() -> Vec<Step> {
    vec![
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        // Hive's own hook before a call, by which the stream shows that it tells of hooks.
        Step::Tool {
            id: "call-1".into(),
            name: "Bash".into(),
            input: r#"{"command":"ls"}"#.into(),
            takes_ms: 0,
            ends: ToolEnd::Result {
                text: "Done.".into(),
            },
        },
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::End { exit: 0 },
    ]
}

/// What the harness of a session at rest begins after the decision may stand in no log yet. So the job of a rotation by
/// that rest asks once more: where the harness says it no longer, nothing is recorded or kept and the session goes on.
/// Who ends what works is not held up by it.
#[test]
fn a_session_that_rested_is_asked_once_more_right_before_it_ends() {
    for (name, cuts, works, goes) in [
        ("rests", false, false, true),
        ("works-again", false, true, false),
        ("cut", true, true, true),
    ] {
        for ends_alone in [false, true] {
            let home = Home::new(&format!("launched-rotate-{name}")).expect("a folder");
            let _ends = Ends(home.folder().to_owned());
            let kit = installed(home.folder());
            Installed::at(kit.clone())
                .install(Some(SAYS[0]))
                .expect("the harness of this version");
            let (daemon, part, before, folder) = one_session(&home, &kit, at_rest());
            daemon.within("the session rests", || part.rests().busy(before).is_none());
            let mut rotating = onward(&daemon, place(&daemon, None));
            rotating.saw.rests();
            if cuts {
                rotating.saw.cuts();
            }
            if works {
                // A line that the part did not read yet may say anything.
                let mut stream = std::fs::OpenOptions::new()
                    .append(true)
                    .open(folder.join(STREAM))
                    .expect("the stream");
                io::Write::write_all(&mut stream, b"{}\n").expect("a line more");
            }
            let went = if ends_alone {
                let Rotating {
                    before, actor, saw, ..
                } = rotating;
                let recording = part.commands().rest(before, actor, at(), saw);
                let recording = recording.unwrap_or_else(|_| panic!("{name}: no command"));
                let decided = daemon.memory.run(|deciding| recording.record(deciding));
                matches!(decided, Ok(Decided::Recorded { .. }))
            } else {
                rotate(&daemon, &part, &kit, rotating).is_ok()
            };
            assert_eq!(went, goes, "{name}, {ends_alone}");
            if !goes {
                assert_eq!(part.held(), [before]);
                assert!(ends(&daemon).is_empty());
                assert_eq!(
                    (left_pending(&folder), left_launching(home.folder())),
                    (0, 0)
                );
            }
        }
    }
}

/// A stop goes ahead of a prompt that Hive still has to give the session, and the next session would know nothing of it.
/// So nobody rotates the session before that prompt is given, also who ends what works.
#[test]
fn a_prompt_that_is_still_on_its_way_holds_every_rotation() {
    let home = Home::new("launched-rotate-prompt").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = one_session(&home, &kit, turns(3));
    let own = busy_keeper(&folder);
    daemon
        .ask(&part, "sessions.prompt", Some(before), &text(COUNT))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt waits", || {
        daemon.diagnosed().contains("is not sent yet")
    });
    let decides = || {
        let mut rotating = onward(&daemon, place(&daemon, None));
        rotating.saw.cuts();
        rotating
    };
    let held = rotate(&daemon, &part, &kit, decides());
    let held = held.expect_err("a prompt waits");
    assert!(
        words_of(&held).contains("A prompt is still on its way"),
        "{}",
        words_of(&held)
    );
    assert!(ends(&daemon).is_empty());
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1 && left_pending(&folder) == 0
    });
    rotate(&daemon, &part, &kit, decides())
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
}

/// A stop is kept from before its record until the keeper did it. A session that is being stopped so is not rotated, also
/// where its log says nothing of the stop yet: the next session would begin what somebody just stopped.
#[test]
fn a_session_that_is_being_stopped_is_not_rotated() {
    let home = Home::new("launched-rotate-stopped").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, folder) = one_session(&home, &kit, turns(3));
    let pending = folder.join(PENDING);
    std::fs::create_dir_all(&pending).expect("the folder of what is kept");
    let kept = pending.join("00000000000000000009-by-hand.json");
    let stop = Pending::Stop {
        event: EventId::new(at(), [3; RANDOM_BYTES]),
    };
    std::fs::write(&kept, serde_json::to_vec(&stop).expect("its text")).expect("a stop kept");
    let decides = || {
        let mut rotating = onward(&daemon, place(&daemon, None));
        rotating.saw.cuts();
        rotating
    };
    let refused = rotate(&daemon, &part, &kit, decides()).expect_err("it is being stopped");
    assert!(
        words_of(&refused).contains("is being stopped already"),
        "{}",
        words_of(&refused)
    );
    assert!(ends(&daemon).is_empty());
    std::fs::remove_file(&kept).expect("it was there");
    rotate(&daemon, &part, &kit, decides())
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
}

/// The launch of a later generation that the end of a daemon cut before the harness had its first prompt is told with the
/// document from which it was to start. The brief of its agent was given long ago. No run ends with it.
#[test]
fn a_later_generation_that_was_cut_is_told_with_the_document_that_it_was_to_start_from() {
    let home = Home::new("launched-rotate-unbriefed").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, part, ..) = one_session(&home, &kit, turns(3));
    let next = rotate(&daemon, &part, &kit, onward(&daemon, place(&daemon, None)))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || {
        part.held() == [next] && left_launching(home.folder()) == 0
    });
    let folder = folder_of(home.folder(), next).expect("its folder");
    daemon.within("it takes its first prompt", || {
        let stream = std::fs::read_to_string(folder.join(STREAM)).unwrap_or_default();
        stream.contains("The apples are picked.")
    });
    drop(part);
    let cut = left(&daemon, &folder);
    unprompted(&folder);
    let hears = Arc::new(Hears {
        memory: Arc::clone(&daemon.memory),
        refuses: AtomicUsize::new(0),
        told: Mutex::default(),
    });
    daemon.writer = Arc::clone(&hears) as Arc<dyn Write>;
    let mut again = super::part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut again);
    daemon.within("the launch is kept no longer", || {
        left_launching(home.folder()) == 0
    });
    let launched = of_kind(&daemon, "session.launched").remove(1).into_fields();
    let Data::SessionLaunched(launched) = launched.data else {
        panic!("no launch: {:?}", launched.data);
    };
    let told = NotBriefed {
        session: next,
        run: cut.run,
        agent: cut.agent,
        launch: cut.event,
        brief: launched.carry.map(|carry| carry.body),
    };
    assert!(told.brief.is_some(), "the log names the document");
    assert_eq!(*hears.told.lock().expect("the list"), [told]);
    assert_eq!(ends(&daemon), ["rotated", "lost"]);
    assert!(run_ends(&daemon).is_empty());
}

/// Under a clock that went back the session still ends after the last that it did, and the next one is
/// launched no earlier: the tree would hold a session as one that goes on whose end stands before its turn.
#[test]
fn a_clock_that_went_back_ends_no_session_before_what_it_did() {
    for rests in [false, true] {
        let home = Home::new("launched-rotate-clock").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, part, ..) = one_session(&home, &kit, turns(3));
        let launched = of_kind(&daemon, "session.launched").remove(0);
        let later = an_hour_later(&daemon);
        let rotating = onward(&daemon, place(&daemon, None));
        assert_eq!(rotating.at, at());
        let began = if rests {
            rest_then(&daemon, &part, rotating, |_| ())
        } else {
            rotate(&daemon, &part, &kit, rotating).map(|_| ())
        };
        began.unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
        let ended = of_kind(&daemon, "session.ended").remove(0);
        assert_eq!((ended.session, ended.at), (launched.session, later));
        let next = of_kind(&daemon, "session.launched").into_iter().nth(1);
        assert_eq!(next.map(|next| next.at), (!rests).then_some(later));
    }
}

/// Has the session of the first launch of `daemon` begin a turn an hour after the time of the tests, which it gives.
fn an_hour_later(daemon: &Daemon) -> Timestamp {
    hours_later(daemon, 1)
}

/// The same so many `hours` after it.
fn hours_later(daemon: &Daemon, hours: u32) -> Timestamp {
    let launched = of_kind(daemon, "session.launched").remove(0);
    let hours = hive_core::time::Duration::from_millis(u64::from(hours) * 60 * 60_000);
    let later = at()
        .checked_add(hours.expect("some hours"))
        .expect("a time");
    daemon.memory.run(|deciding| {
        let texts = vec![turn_in(&launched, 77, later)];
        deciding.writer().append(texts).expect("the store takes it");
    });
    later
}

/// What only a person can give is refused where the actor of the rotation is none: a tier, a yes to events that are not
/// known, and the return to a session. Nothing else can tell whose word it is.
#[test]
fn a_rotation_that_no_person_asked_for_names_nothing_of_theirs() {
    let home = Home::new("launched-rotate-whose").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, ..) = one_session(&home, &kit, turns(1));
    let rule = Actor::Rule {
        rule: "rotation".parse().expect("the name of a rule"),
        project: None,
    };
    let names: [&dyn Fn(&mut Rotating); 4] = [
        &|_| {},
        &|rotating| rotating.tier = Some(Tier::Deep),
        &|rotating| rotating.unknown_events = core::num::NonZeroU32::new(2),
        &|rotating| rotating.returns = true,
    ];
    for (nth, names) in names.into_iter().enumerate() {
        for actor in [Actor::Person { person: person() }, rule.clone()] {
            let refused = nth > 0 && actor == rule;
            let mut rotating = onward(&daemon, place(&daemon, None));
            names(&mut rotating);
            rotating.actor = actor;
            let recording = part.commands().rotate(rotating);
            assert_eq!(recording.is_err(), refused, "{nth}");
            if let Err(answer) = recording {
                assert!(words_of(&answer).contains("Only a person"), "{nth}");
            }
        }
    }
}

/// A launch is under way until its session began. Until then that session is not rotated, and who asks is told that it is
/// still being launched, and not that it ended. Nor does its agent go on from the session before it.
#[test]
fn a_session_that_is_still_being_launched_is_not_rotated() {
    let home = Home::new("launched-rotate-launching").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, folder) = began(&home, &kit);
    let held = EndHeld::before(&folder);
    let before = place(&daemon, None);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, before))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    let of_next = Before {
        session: next,
        ..before
    };
    for way in ["a rotation", "a return", "its rest"] {
        let returns = way == "a return";
        let again = |of: Before| {
            let rotating = Rotating {
                returns,
                ..onward(&daemon, of)
            };
            let taken = if way == "its rest" {
                rest_then(&daemon, &part, rotating, |_| ())
            } else {
                rotate(&daemon, &part, &kit, rotating).map(|_| ())
            };
            taken.expect_err("it is still being launched")
        };
        let refused = again(of_next);
        assert_eq!(refused.status, 422, "{way}");
        let refused = words_of(&refused);
        assert!(
            refused.contains("is still being launched"),
            "{way}: {refused}"
        );
        // A second rotation of the session before meets it as a conflict, and a return, which names its session itself, as
        // a refusal.
        let refused = again(before);
        assert_eq!(refused.status, if returns { 422 } else { 409 }, "{way}");
        let refused = words_of(&refused);
        let goes_on = format!("The agent goes on in the session {next} already.");
        assert!(refused.contains(&goes_on), "{way}: {refused}");
    }
    assert_eq!(ends(&daemon), ["rotated"]);
    held.lets_go();
    daemon.within("the next session began", || {
        part.held() == [next] && left_launching(home.folder()) == 0
    });
    rotate(&daemon, &part, &kit, onward(&daemon, of_next))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
}

/// What lies in the folder of the launches and is none that is under way holds no rotation: what a write that failed left,
/// the file of a launch that was done and that the system did not let the part remove, and one that does not read.
#[test]
fn a_file_of_a_launch_that_is_not_under_way_holds_no_rotation() {
    let home = Home::new("launched-rotate-leftovers").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, ..) = began(&home, &kit);
    let before = place(&daemon, None);
    let of = |session| Launching {
        event: EventId::new(at(), [4; RANDOM_BYTES]),
        end: EventId::new(at(), [5; RANDOM_BYTES]),
        run_end: None,
        node: before.node,
        session,
        run: before.run,
        agent: before.agent,
        harness_id: None,
    };
    let launches = home.folder().join(LAUNCHING);
    let never = SessionId::new(at(), [44; RANDOM_BYTES]);
    for (name, session) in [
        ("never.json.new", never),
        ("never.json", never),
        ("done.json.new", before.session),
        ("done.json", before.session),
    ] {
        let text = serde_json::to_vec(&of(session)).expect("its text");
        std::fs::write(launches.join(name), text).expect("the file");
    }
    std::fs::write(launches.join("unread.json"), b"{").expect("the file");
    let next = rotate(&daemon, &part, &kit, onward(&daemon, before))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || part.held() == [next]);
}

/// A launch that an earlier daemon left counts as one under way until the log holds that it did not begin: so long the
/// agent goes on in no other session.
#[test]
fn a_launch_that_an_earlier_daemon_left_holds_the_rotation_until_it_is_settled() {
    let home = Home::new("launched-rotate-left-launch").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (mut daemon, part, before, _) = began(&home, &kit);
    drop(part);
    let of = place(&daemon, None);
    let left = Launching {
        event: EventId::new(at(), [4; RANDOM_BYTES]),
        end: EventId::new(at(), [5; RANDOM_BYTES]),
        run_end: None,
        node: of.node,
        session: SessionId::new(at(), [44; RANDOM_BYTES]),
        run: of.run,
        agent: of.agent,
        harness_id: None,
    };
    let record = Event::new(EventFields {
        id: left.event,
        session: Some(left.session),
        ..of_kind(&daemon, "session.launched").remove(0).into_fields()
    });
    let record = serde_json::to_string(&record.expect("the record")).expect("its text");
    daemon.memory.run(|deciding| {
        let added = deciding.writer().append(vec![record]);
        added.expect("the store takes it");
    });
    let kept = home.folder().join(LAUNCHING).join("left.json");
    std::fs::write(kept, serde_json::to_vec(&left).expect("its text")).expect("it is kept");
    let told = super::unstopped::Told::before(&daemon.memory, false);
    told.loses.store(true, Ordering::SeqCst);
    daemon.writer = Arc::clone(&told) as Arc<dyn Write>;
    let mut part = super::part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut part);
    assert_eq!(part.held(), [before]);
    let refused = rotate(&daemon, &part, &kit, onward(&daemon, of));
    let refused = refused.expect_err("the launch of the earlier daemon is not settled");
    assert_eq!(refused.status, 409);
    let words = format!("goes on in the session {} already", left.session);
    assert!(
        words_of(&refused).contains(&words),
        "{}",
        words_of(&refused)
    );
    told.loses.store(false, Ordering::SeqCst);
    daemon.within("the launch is settled", || {
        !ends_of(&daemon, left.session).is_empty() && left_launching(home.folder()) == 0
    });
    rotate(&daemon, &part, &kit, onward(&daemon, of))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
}

/// A session that the part does not hold is not rotated, and nothing is written of it.
#[test]
fn a_session_that_the_part_does_not_hold_is_not_rotated() {
    let home = Home::new("launched-rotate-not-held").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, folder) = one_session(&home, &kit, turns(3));
    let written = daemon.memory.kinds();
    let other = Before {
        session: SessionId::derived(
            &harness(),
            None,
            &ExternalId::from_reported("another").expect("an id"),
        ),
        ..place(&daemon, None)
    };
    let refused = rotate(&daemon, &part, &kit, onward(&daemon, other));
    assert_eq!(refused.map_err(|answer| answer.status), Err(409));
    // One that lives is not taken for one that ended.
    let lives = rotate(
        &daemon,
        &part,
        &kit,
        onward(&daemon, place(&daemon, Some(EndCause::Closed {}))),
    );
    assert_eq!(lives.map_err(|answer| answer.status), Err(422));
    assert_eq!(daemon.memory.kinds(), written);
    assert_eq!(
        (left_pending(&folder), left_launching(home.folder())),
        (0, 0)
    );
}

/// The worker that rotates nine times, for four causes: it stays one agent of one run, each session goes on
/// from the one before it, and only the last one is there.
#[test]
fn an_agent_rotates_nine_times_for_four_causes_and_stays_one() {
    use RotationCause::{Account, Cache, Context, Loss};
    let causes = [
        Context, Cache, Context, Account, Context, Loss, Cache, Account, Context,
    ];
    let home = Home::new("launched-rotate-nine").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, first, _) = one_session(&home, &kit, turns(3));
    let mut sessions = vec![first];
    for cause in causes {
        let before = *sessions.last().expect("a session");
        let place = Before {
            session: before,
            ..place(&daemon, None)
        };
        let how = if matches!(cause, Context) {
            CarryHow::Handoff
        } else {
            CarryHow::Pack
        };
        let rotating = Rotating {
            from: StartsFrom {
                cause,
                how,
                document: Document::Made(format!("{HANDOFF} It was {cause:?}.")),
            },
            ..onward(&daemon, place)
        };
        let next = rotate(&daemon, &part, &kit, rotating)
            .unwrap_or_else(|answer| panic!("{cause:?} is refused: {}", words_of(&answer)));
        daemon.within("the next session begins", || {
            part.held() == [next] && left_launching(home.folder()) == 0
        });
        sessions.push(next);
    }

    let launches = of_kind(&daemon, "session.launched");
    let launched: Vec<SessionId> = launches.iter().filter_map(|event| event.session).collect();
    assert_eq!(launched, sessions);
    let agents: BTreeSet<_> = launches
        .iter()
        .map(|event| (event.run, event.agent))
        .collect();
    assert_eq!(agents.len(), 1, "a rotation changes the agent or its run");
    for (place, cause) in causes.into_iter().enumerate() {
        let Data::SessionLaunched(launched) = &launches[place + 1].data else {
            panic!("no launch");
        };
        assert_eq!(launched.rotation, Some(cause));
        assert_eq!(launched.continues, Some(sessions[place]));
    }
    assert_eq!(ends(&daemon), ["rotated"; 9]);
    assert_eq!(of_kind(&daemon, "agent.started").len(), 1);
    assert_eq!(of_kind(&daemon, "run.started").len(), 1);
    assert!(run_ends(&daemon).is_empty());
    assert_eq!(kept_folders(home.folder()).len(), 1);
}
