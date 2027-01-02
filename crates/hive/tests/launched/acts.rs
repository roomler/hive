//! The person turns steer off after the part asked whether a command or an answer may go, and right before it acts
//! (`crates/hive/src/daemon/launched/acts.rs`).

use hive::daemon::launched::acts::Acting;

use super::*;

/// What the daemon says: that everything may go, and that no act may begin once so many did.
struct Between {
    lets: AtomicUsize,
    /// The acts that asked.
    asked: AtomicUsize,
}

impl Between {
    fn after(acts: usize) -> Arc<Self> {
        Arc::new(Self {
            lets: AtomicUsize::new(acts),
            asked: AtomicUsize::new(0),
        })
    }
}

impl Lets for Between {
    fn answer(&self, _record: EventId) -> Option<bool> {
        Some(true)
    }

    fn command(&self) -> bool {
        true
    }

    fn acts(&self, _session: SessionId) -> Option<Acting> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let left = |left: usize| left.checked_sub(1);
        let lets = (self.lets).try_update(Ordering::SeqCst, Ordering::SeqCst, left);
        lets.is_ok().then(|| Acting::with(()))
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
        let folder = hive_claude::launch::folder(&home.folder().join(SESSIONS), &harness_id);
        script(&kit, &harness_id, turns(1));
        (daemon.memory.run(|writing| recording.record(writing))).expect("the record is written");
        if acts == 3 {
            daemon.within("the harness starts and takes its brief", || {
                stream_lines(&folder).len() >= 2
            });
            assert_eq!(
                lets.asked.load(Ordering::SeqCst),
                3,
                "{}",
                daemon.diagnosed()
            );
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
        assert_eq!(lets.asked.load(Ordering::SeqCst), acts + 1, "{acts}");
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
    assert_eq!(lets.asked.load(Ordering::SeqCst), 1);
    asks("sessions.interrupt", &serde_json::json!({}));
    asks("sessions.stop", &serde_json::json!({}));
    daemon.within("the stop ends the session", || {
        again.held().is_empty() && !folder.join(REACH).exists()
    });
    assert_eq!(
        lets.asked.load(Ordering::SeqCst),
        1,
        "what takes away asks nobody"
    );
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
        assert_eq!(lets.asked.load(Ordering::SeqCst), 1, "{acts}");
    }
}
