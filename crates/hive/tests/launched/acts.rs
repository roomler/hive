//! The person turns steer off after the part asked whether a command or an answer may go, and right before it acts
//! (`crates/hive/src/daemon/launched/acts.rs`).

use std::io::Write as _;

use hive::daemon::launched::acts::Acting;
use hive::daemon::launched::spawn::ANSWER_WAIT;

use super::*;

/// What the daemon says: that everything may go, and that no act may begin once so many did.
struct Between {
    lets: AtomicUsize,
    /// How often it says yet that a command may go.
    commands: AtomicUsize,
    /// The session of each act that asked.
    asked: Mutex<Vec<SessionId>>,
    /// How many acts are under way.
    out: Arc<AtomicUsize>,
}

/// An act that is under way.
struct Out(Arc<AtomicUsize>);

impl Drop for Out {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Between {
    fn after(acts: usize) -> Arc<Self> {
        Self::after_both(usize::MAX, acts)
    }

    /// The same, where it says to so many questions alone that a command may go.
    fn after_both(commands: usize, acts: usize) -> Arc<Self> {
        Arc::new(Self {
            lets: AtomicUsize::new(acts),
            commands: AtomicUsize::new(commands),
            asked: Mutex::default(),
            out: Arc::default(),
        })
    }

    fn asked(&self) -> Vec<SessionId> {
        self.asked.lock().expect("the acts").clone()
    }
}

impl Lets for Between {
    fn answer(&self, _record: EventId) -> Option<bool> {
        Some(true)
    }

    fn command(&self) -> bool {
        let left = |left: usize| left.checked_sub(1);
        (self.commands)
            .try_update(Ordering::SeqCst, Ordering::SeqCst, left)
            .is_ok()
    }

    fn acts(&self, session: SessionId) -> Option<Acting> {
        self.asked.lock().expect("the acts").push(session);
        let left = |left: usize| left.checked_sub(1);
        let lets = (self.lets).try_update(Ordering::SeqCst, Ordering::SeqCst, left);
        lets.is_ok().then(|| {
            self.out.fetch_add(1, Ordering::SeqCst);
            Acting::with(Out(Arc::clone(&self.out)))
        })
    }
}

/// A launch whose record is in the log, and steer that goes off between the part's question and each of its acts: before
/// its keeper is started, before the keeper has its spec, and before the session has its brief. It is told as not begun
/// each time, and no keeper, no harness and no held session stays: its folder keeps what the launch wrote, as of every
/// launch that failed. With none cut off it begins, and no act is left out of the count.
#[test]
fn a_launch_is_cut_before_each_of_its_acts_and_leaves_nothing() {
    for acts in 0..=3 {
        let home = Home::new("launched-part-acts-launch").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let daemon = Daemon::new(home.folder());
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        let lets = Between::after(acts);
        launched.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        daemon.start(&mut launched);
        let body = launch_body("Pick the apples.");
        let recording = recording(&launched, "sessions.launch", None, &body)
            .unwrap_or_else(|answer| panic!("the launch is refused: {}", answer.status));
        let harness_id = recording.harness_id().expect("its id").clone();
        let session = recording.session().expect("its session");
        let folder = hive_claude::launch::folder(&home.folder().join(SESSIONS), &harness_id);
        script(&kit, &harness_id, turns(1));
        (daemon.memory.run(|writing| recording.record(writing))).expect("the record is written");
        if acts == 3 {
            daemon.within("the harness starts and takes its brief", || {
                stream_lines(&folder).len() >= 2
            });
            assert_eq!(lets.asked(), [session; 3], "{}", daemon.diagnosed());
            continue;
        }
        daemon.within("the launch is recorded as one that never began", || {
            run_ends(&daemon) == [RunOutcome::NotStarted] && left_launching(home.folder()) == 0
        });
        // A harness that started is ended with its keeper, and its end is that.
        let ends = ends(&daemon);
        assert_eq!(ends.len(), 1, "{acts}: {ends:?}");
        assert_eq!(ends == ["lost"], acts < 2, "{acts}: {ends:?}");
        daemon.within("the daemon's log says why", || {
            (daemon.diagnosed()).contains("the daemon lets no launch begin now")
        });
        daemon.within("nothing is held, and nothing is kept of it or runs", || {
            let left = [KEPT, REACH, TREE].map(|file| folder.join(file).exists());
            launched.held().is_empty() && left == [false; 3]
        });
        assert_eq!(replays(&folder, "Pick the apples."), 0, "{acts}");
        assert_eq!(lets.asked(), vec![session; acts + 1], "{acts}");
    }
}

/// Steer goes off between the part's question and the one write of a prompt: it is told as not sent, it is kept no more,
/// and the session never has it. An interrupt and a stop ask nobody, and go.
#[test]
fn a_prompt_is_cut_right_before_it_is_written() {
    let home = Home::new("launched-part-acts-prompt").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    let lets = Between::after(0);
    again.asks(Arc::clone(&lets) as Arc<dyn Lets>);
    daemon.start(&mut again);
    let asks = |route: &str, body: &serde_json::Value| {
        (daemon.ask(&again, route, Some(session), body))
            .unwrap_or_else(|answer| panic!("{route} is refused: {}", answer.status));
    };
    asks("sessions.prompt", &text(COUNT));
    daemon.within("the prompt is said as not sent", || {
        (daemon.diagnosed()).contains("the daemon lets no prompt into a session now")
    });
    daemon.within("the prompt is kept no more", || left_pending(&folder) == 0);
    assert_eq!(lets.asked(), [session]);
    asks("sessions.interrupt", &serde_json::json!({}));
    asks("sessions.stop", &serde_json::json!({}));
    daemon.within("the stop ends the session", || {
        again.held().is_empty() && !folder.join(REACH).exists()
    });
    assert_eq!(lets.asked(), [session], "what takes away asks nobody");
    assert_eq!(replays(&folder, COUNT), 0, "{}", daemon.diagnosed());
}

/// Steer goes off between the part's question and the one write of an answer: it is told as withheld, and the session
/// never has it.
#[test]
fn an_answer_is_cut_right_before_it_is_written() {
    for acts in [0, 1] {
        let home = Home::new("launched-part-acts-answer").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let steps = vec![
            asks("call-1", "Bash"),
            Step::Await(Awaited::Answer),
            Step::End { exit: 0 },
        ];
        let (daemon, launched, session, folder, _) = asking(&home, &kit, steps);
        drop(launched);
        let taken = Arc::new(Taken::default());
        let mut again = part(every_seam(home.folder()), &kit, &taken);
        let lets = Between::after(acts);
        again.asks(Arc::clone(&lets) as Arc<dyn Lets>);
        daemon.start(&mut again);
        daemon.within("the stream is read again", || {
            asked_for(&taken, session, &folder, "call-1")
        });
        let allow = PermissionVerdict::Allow;
        let told = became(answer(&daemon, &again.answers(), session, "call-1", allow));
        if acts == 1 {
            assert_eq!(told, Outcome::Reached, "{}", daemon.said());
            daemon.within("the yes reaches the session", || {
                verdicts(&kit) == ["allow"]
            });
        } else {
            assert_eq!(told, Outcome::Withheld, "{}", daemon.said());
            assert!(verdicts(&kit).is_empty(), "the session has it");
        }
        assert_eq!(lets.asked(), [session], "{acts}");
    }
}

/// Has one connection `asks` of [`held_back`] go on to the keeper at the port `keeper`.
fn between(asks: TcpStream, keeper: u16, goes: &Mutex<mpsc::Receiver<()>>) -> io::Result<()> {
    let (asks, to) = (
        Arc::new(asks),
        Arc::new(TcpStream::connect((Ipv4Addr::LOCALHOST, keeper))?),
    );
    let (from, on) = (Arc::clone(&asks), Arc::clone(&to));
    std::thread::spawn(move || {
        let _ = io::copy(&mut &*from, &mut &*on);
        let _ = on.shutdown(Shutdown::Write);
    });
    let (mut says, mut back, mut proof) = (BufReader::new(&*to), &*asks, String::new());
    says.read_line(&mut proof)?;
    back.write_all(proof.as_bytes())?;
    let _ = goes.lock().unwrap_or_else(PoisonError::into_inner).recv();
    io::copy(&mut says, &mut back)?;
    asks.shutdown(Shutdown::Both)
}

/// A port before the keeper of the session in `folder`, whose reach it takes the place of: each ask goes on to the keeper,
/// and of what that says its proof alone comes back, until `goes` is told or gone.
fn held_back(folder: &Path, goes: mpsc::Receiver<()>) {
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let mut reach: serde_json::Value = serde_json::from_slice(&own).expect("the reach reads");
    let keeper = u16::try_from(reach["port"].as_u64().expect("a port")).expect("a port");
    let before = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    reach["port"] = serde_json::json!(before.local_addr().expect("the port's address").port());
    let goes = Arc::new(Mutex::new(goes));
    std::thread::spawn(move || {
        for asks in before.incoming().flatten() {
            let goes = Arc::clone(&goes);
            std::thread::spawn(move || {
                let _ = between(asks, keeper, &goes);
            });
        }
    });
    std::fs::write(folder.join(REACH), reach.to_string()).expect("the reach");
}

/// An act is over once its line is with the keeper, and not once the keeper has answered it, which may take a minute: a
/// turn off of steer would wait for it, and say that something may still arrive that has arrived.
#[test]
fn an_act_is_over_before_its_keeper_has_answered() {
    let home = Home::new("launched-part-acts-over").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    drop(launched);
    let taken = Arc::new(Taken::default());
    let mut again = part(every_seam(home.folder()), &kit, &taken);
    let lets = Between::after(1);
    again.asks(Arc::clone(&lets) as Arc<dyn Lets>);
    daemon.start(&mut again);
    let own = std::fs::read(folder.join(REACH)).expect("the reach");
    let (answers, goes) = mpsc::channel();
    held_back(&folder, goes);
    (daemon.ask(&again, "sessions.prompt", Some(session), &text(COUNT)))
        .unwrap_or_else(|answer| panic!("the prompt is refused: {}", answer.status));
    daemon.within("the prompt reaches the session", || {
        replays(&folder, COUNT) == 1
    });
    // Well before the part gives up its wait for the answer, which ends the act at the latest.
    let (bound, (_open, pause)) = (Deadline::after(ANSWER_WAIT / 3), mpsc::channel::<()>());
    while lets.out.load(Ordering::SeqCst) > 0 {
        assert!(
            !bound.passed(),
            "the act waits for the answer of the keeper"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    assert_eq!(left_pending(&folder), 1, "the premise: nobody answered yet");
    drop(answers);
    daemon.within("the prompt is done", || left_pending(&folder) == 0);
    assert_eq!(lets.asked(), [session], "{}", daemon.diagnosed());
    std::fs::write(folder.join(REACH), own).expect("the reach");
}

/// The person stopped a session, prompted it before the stop was carried out, and turned steer off before the prompt went
/// out: right after the prompt went ahead of the stop, right before the one write of it, while its keeper took nothing, or
/// while no daemon ran. The prompt took the stop
/// back, and is not sent, so the stop is done, also where a later start of the daemon comes to it. So is each of two.
#[test]
fn a_prompt_that_steer_off_keeps_back_gives_the_stop_before_it_back() {
    for off in [
        "ahead of the stop",
        "at its act",
        "between two tries",
        "over a restart",
    ] {
        let home = Home::new("launched-part-acts-stop").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        left_kept(
            &daemon,
            launched,
            &[
                ("sessions.stop", session, serde_json::json!({})),
                ("sessions.stop", session, serde_json::json!({})),
                ("sessions.prompt", session, text(COUNT)),
            ],
        );
        let taken = Arc::new(Taken::default());
        let (is_cut, is_ahead) = (off == "at its act", off == "ahead of the stop");
        let own = (!is_cut && !is_ahead).then(|| busy_keeper(&folder));
        let letting = Letting::new(Some(true));
        // The part asks once as the prompt goes ahead of the stop, and again before it takes the stop away.
        let between = Between::after_both(if is_ahead { 1 } else { usize::MAX }, 0);
        let mut again = if is_cut || is_ahead {
            let part = part(every_seam(home.folder()), &kit, &taken);
            part.asks(Arc::clone(&between) as Arc<dyn Lets>);
            part
        } else {
            asking_first(&home, &kit, &taken, 60_000, &letting)
        };
        daemon.start(&mut again);
        if let Some(own) = own {
            daemon.within("the prompt took the stop back, and is tried", || {
                let said = daemon.diagnosed();
                said.contains("is given up: the person prompted the session after it")
                    && said.contains("is not sent yet")
            });
            assert_eq!(
                left_pending(&folder),
                3,
                "{off}: the stops are kept beside it"
            );
            if off == "over a restart" {
                // The stop is given back at the next start, and that daemon ends as well before the keeper takes it.
                drop(again);
                letting.says(Some(false));
                again = asking_first(&home, &kit, &taken, 60_000, &letting);
                daemon.start(&mut again);
                daemon.within("the stops alone are kept", || left_pending(&folder) == 2);
                drop(again);
                std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
                again = asking_first(&home, &kit, &taken, 60_000, &letting);
                daemon.start(&mut again);
            } else {
                letting.says(Some(false));
                std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
            }
        }
        daemon.within("the stop ends the session, and nothing is kept", || {
            again.held().is_empty() && !folder.join(REACH).exists() && left_pending(&folder) == 0
        });
        let said = daemon.diagnosed();
        assert!(
            said.contains("the daemon lets no prompt into a session now"),
            "{off}: {said}"
        );
        let back = said.matches("is done after all").count();
        assert_eq!(back, 2, "{off}: {said}");
        assert_eq!(replays(&folder, COUNT), 0, "{off}: {said}");
        assert_eq!(between.asked().len(), usize::from(is_cut), "{off}");
    }
}

/// A stop that an earlier prompt took back is left in its file, as where an older build, which does not read it, let the
/// prompt alone go. Or the file is of the build that did not name the prompt. The person used the session since, so a
/// prompt that steer off keeps back gives no such stop back. It gives back the one that it took back itself.
#[test]
fn a_prompt_gives_no_stop_back_that_it_did_not_take_back() {
    for (case, names) in [
        ("no prompt", None),
        ("one that is gone", Some("stop")),
        ("the one behind it", Some("prompt")),
    ] {
        let home = Home::new("launched-part-acts-older").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
        left_kept(
            &daemon,
            launched,
            &[
                ("sessions.stop", session, serde_json::json!({})),
                ("sessions.prompt", session, text(COUNT)),
            ],
        );
        let files = pending_files(&folder);
        let [stop, prompt] = [0, 1].map(|at| -> serde_json::Value {
            let kept = std::fs::read(&files[at]).expect("the file");
            serde_json::from_slice(&kept).expect("it reads")
        });
        let mut back = serde_json::json!({"act": "taken_back", "event": stop["event"]});
        // No prompt has the event of the stop, as none has that of one that is gone.
        if let Some(names) = names {
            back["by"] = if names == "stop" { &stop } else { &prompt }["event"].clone();
        }
        std::fs::write(&files[0], back.to_string()).expect("the file of the stop");
        let taken = Arc::new(Taken::default());
        let letting = Letting::new(Some(false));
        let mut again = asking_first(&home, &kit, &taken, 60_000, &letting);
        daemon.start(&mut again);
        daemon.within("neither is kept", || left_pending(&folder) == 0);
        let said = daemon.diagnosed();
        let is_its_own = names == Some("prompt");
        assert_eq!(
            said.contains("is done after all"),
            is_its_own,
            "{case}: {said}"
        );
        if is_its_own {
            daemon.within("the stop ends the session", || again.held().is_empty());
        } else {
            assert_eq!(again.held(), [session], "{case}: {said}");
            assert!(folder.join(REACH).exists(), "{case}: {said}");
        }
    }
}

/// The prompt reached the session, and the daemon ended before it heard so. Steer is off at the next start. The person used
/// the session after the stop, so the stop stays taken back, and the session runs on.
#[test]
fn a_prompt_that_the_session_has_gives_no_stop_back() {
    let home = Home::new("launched-part-acts-used").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, launched, session, folder) = one_session(&home, &kit, turns(3));
    left_kept(
        &daemon,
        launched,
        &[
            ("sessions.stop", session, serde_json::json!({})),
            ("sessions.prompt", session, text(COUNT)),
        ],
    );
    let taken = Arc::new(Taken::default());
    let letting = Letting::new(Some(true));
    let own = busy_keeper(&folder);
    let mut again = asking_first(&home, &kit, &taken, 60_000, &letting);
    daemon.start(&mut again);
    daemon.within("the prompt took the stop back, and is tried", || {
        daemon.diagnosed().contains("is not sent yet")
    });
    drop(again);
    // The harness gives a prompt back under its id; the fake one draws another.
    let prompt = prompt_in(pending_files(&folder).last().expect("the prompt"));
    let line = serde_json::json!({
        "type": "user",
        "uuid": prompt.reported(),
        "message": { "role": "user", "content": COUNT },
    });
    let stream = std::fs::OpenOptions::new()
        .append(true)
        .open(folder.join(STREAM));
    writeln!(stream.expect("the stream"), "{line}").expect("the stream takes the line");
    std::fs::write(folder.join(REACH), own).expect("the keeper answers again");
    letting.says(Some(false));
    let mut last = asking_first(&home, &kit, &taken, 60_000, &letting);
    daemon.start(&mut last);
    daemon.within("neither is kept", || left_pending(&folder) == 0);
    let said = daemon.diagnosed();
    assert!(!said.contains("is done after all"), "{said}");
    assert_eq!(last.held(), [session], "{said}");
    assert!(folder.join(REACH).exists(), "{said}");
}
