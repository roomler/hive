//! One process at a time: what a rotation and the going on with a session in its place hold back of each other.

use hive::daemon::hub::own::Proof;
use hive::daemon::launched::acts::Acting;
use hive::daemon::launched::commands::own::{Before as Left, OfTheFile, Stood};

use super::*;

const GATE: &str = "look at stops in crates/hive/src/daemon/launched/commands/rotate.rs";

/// Kills the process of the session in `folder` and its keeper.
fn kill(folder: &Path) {
    let read = |name: &str| std::fs::read(folder.join(name)).expect("a record of its keeper");
    let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach reads");
    for process in [reach.keeper, harness_in(folder)] {
        hive_testkit::fake::orphan::kill(process);
        assert!(gone_within(process), "{process} runs on");
    }
}

/// The process of the session in `folder`.
fn harness_in(folder: &Path) -> u32 {
    let tree = std::fs::read(folder.join(TREE)).expect("the record of its tree");
    let tree: Record = serde_json::from_slice(&tree).expect("the record reads");
    tree.harness
}

/// Has Hive go on with the session `before` of `folder`, in its place, or gives the words of the refusal.
fn goes_on(
    daemon: &Daemon,
    part: &Launched,
    folder: &Path,
    before: Before,
    text: &str,
) -> Result<(), String> {
    let harness_id = folder.file_name().and_then(|name| name.to_str());
    let sessions = folder.parent().and_then(Path::parent);
    let home = sessions.expect("the home");
    let actor = Actor::Person { person: person() };
    let asked = Asked {
        route: "sessions.continue",
        session: Some(before.session),
        body: b"{}",
        actor: Some(&actor),
        node: before.node,
        at: SystemClock.now(),
    };
    let stood = Stood {
        session: before.session,
        run: before.run,
        agent: before.agent,
        harness_id: ExternalId::from_reported(harness_id.expect("its id")).expect("an id"),
        placement: placed_here(),
        workspace: home.join("workspace"),
        profile: home.join("profile"),
        file: OfTheFile {
            length: 9_000,
            written: at(),
        },
        by: Proof::ItsEnd,
        is_closed_there: false,
    };
    let asked = (part.commands()).goes_on(&asked, stood, Some(text.to_owned()));
    let asked = asked.map_err(|answer| words_of(&answer))?;
    let decided = daemon.memory.run(|writing| asked.record(writing));
    match decided.expect("the store takes it") {
        Decided::Recorded { .. } => Ok(()),
        Decided::Refused(answer) => Err(words_of(&answer)),
    }
}

/// The daemon lets everything go, and a session stands as it was left. The first launch that is asked for while the part
/// keeps no session waits until the test lets it go.
struct HoldsALaunch {
    home: PathBuf,
    asked: Mutex<mpsc::Sender<()>>,
    may: Mutex<Option<mpsc::Receiver<()>>>,
}

impl HoldsALaunch {
    /// Names one to `part`, and gives what tells that a launch waits and what lets it go.
    fn named(part: &Launched, home: &Home) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (asked, waits) = mpsc::channel();
        let (lets_go, may) = mpsc::channel();
        part.asks(Arc::new(Self {
            home: home.folder().to_owned(),
            asked: Mutex::new(asked),
            may: Mutex::new(Some(may)),
        }));
        (waits, lets_go)
    }
}

impl Lets for HoldsALaunch {
    fn answer(&self, _: EventId) -> Option<bool> {
        Some(true)
    }

    fn command(&self) -> bool {
        if kept_folders(&self.home).is_empty()
            && let Some(may) = self.may.lock().expect("no test panicked").take()
        {
            let asked = self.asked.lock().expect("no test panicked");
            asked.send(()).expect("the test waits");
            // An error says that the test ended.
            let _ = may.recv();
        }
        true
    }

    fn acts(&self, _: SessionId) -> Option<Acting> {
        Some(Acting::with(()))
    }

    fn stands_still(&self, _: SessionId, _: &Left) -> Result<(), String> {
        Ok(())
    }
}

/// A session that ended by itself, here as its process and its keeper were killed, is held on until something goes on with
/// its work. Its agent goes on in the next session while the daemon runs, and not only behind the next start of it. While
/// a process of the session runs, no end that the log tells lets a next one begin.
#[test]
fn a_session_that_was_lost_goes_on_in_the_next_one_while_the_daemon_runs() {
    let home = Home::new("launched-rotate-lost").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, before, folder) = one_session(&home, &kit, turns(3));
    let rotates = || {
        let lost = place(&daemon, Some(EndCause::Lost {}));
        rotate(&daemon, &part, &kit, onward(&daemon, lost))
    };
    let refused = rotates().expect_err("its process runs");
    assert!(
        words_of(&refused).contains("has not finished with its last process"),
        "{}",
        words_of(&refused)
    );
    assert_eq!(part.commands().held(), [before]);

    kill(&folder);
    daemon.within("its end is recorded", || ends(&daemon) == ["lost"]);
    daemon.within("it counts for none that may run", || {
        part.commands().held().is_empty()
    });
    assert_eq!(part.held(), [before], "it is held on until then");
    let mut next = None;
    daemon.within("its agent goes on", || {
        next = rotates().ok();
        next.is_some()
    });
    let next = next.expect("a session");
    daemon.within("the next session begins", || {
        part.held() == [next] && left_launching(home.folder()) == 0
    });
    assert_eq!(ends(&daemon), ["lost"], "{GATE}");
    let kept: Vec<SessionId> = kept_folders(home.folder()).into_keys().collect();
    assert_eq!(kept, [next], "the one before is kept on");
    let launched = of_kind(&daemon, "session.launched");
    let Some(Data::SessionLaunched(launched)) = launched.last().map(|event| &event.data) else {
        panic!("no launch");
    };
    assert_eq!(launched.continues, Some(before));
    assert!(run_ends(&daemon).is_empty());
}

/// Once the next session of an agent is recorded, Hive goes on with the one before in no second process: not while the
/// next one waits to begin, when the part holds neither of the two, and not once it runs. Two processes of one agent would
/// work in one folder.
#[test]
fn hive_goes_on_with_no_session_whose_agent_went_on_in_the_next_one() {
    let home = Home::new("launched-rotate-one-of-two").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, folder) = one_session(&home, &kit, turns(3));
    let (waits, lets_go) = HoldsALaunch::named(&part, &home);
    let before = place(&daemon, None);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, before))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    daemon.within("the next session is about to begin", || {
        waits.try_recv().is_ok()
    });
    assert!(part.held().is_empty(), "the one before left its folder");
    let another = "Hive starts another session of this agent right now. Ask again in a minute.";
    let is_refused = |when: &str| {
        let asked = goes_on(&daemon, &part, &folder, before, "Weigh the pears.");
        let why = asked.expect_err(when);
        assert!(why.contains(another), "{when}: {why}");
    };
    is_refused("while it waits");
    lets_go.send(()).expect("the launch waits");
    daemon.within("the next session begins", || {
        part.held() == [next] && left_launching(home.folder()) == 0
    });
    is_refused("once it runs");
    assert_eq!(part.held(), [next]);
    assert!(of_kind(&daemon, "session.resumed").is_empty());
    assert_eq!(ends(&daemon), ["rotated"]);
}

/// Hive went on with a session in a second process, and the agent goes on in the next session from there: the rotation ends
/// that second process, once, and the end of the first one stands as it was.
#[test]
fn an_agent_goes_on_from_a_session_with_which_hive_went_on() {
    let home = Home::new("launched-rotate-second").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, session, folder) = one_session(&home, &kit, turns(4));
    let (waits, lets_go) = HoldsALaunch::named(&part, &home);
    let before = place(&daemon, None);
    let first = harness_in(&folder);
    kill(&folder);
    daemon.within("its end is recorded", || ends(&daemon) == ["lost"]);
    daemon.within("Hive goes on with it", || {
        goes_on(&daemon, &part, &folder, before, "Weigh the pears.").is_ok()
    });
    daemon.within("its second process is about to start", || {
        waits.try_recv().is_ok()
    });
    // One whose launch is under way is no session to leave yet.
    let early = rotate(&daemon, &part, &kit, onward(&daemon, before));
    let early = words_of(&early.expect_err("its process starts"));
    assert!(early.contains("is still being launched"), "{early}");
    lets_go.send(()).expect("the launch waits");
    daemon.within("its second process has the words", || {
        part.held() == [session]
            && left_launching(home.folder()) == 0
            && replays(&folder, "Weigh the pears.") == 1
    });
    let second = harness_in(&folder);
    assert_ne!(first, second);
    let next = rotate(&daemon, &part, &kit, onward(&daemon, before))
        .unwrap_or_else(|answer| panic!("the rotation is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || {
        part.held() == [next] && left_launching(home.folder()) == 0
    });
    assert!(gone_within(second), "the second process runs on");
    assert_eq!(ends(&daemon), ["lost", "rotated"]);
    assert_eq!(of_kind(&daemon, "session.resumed").len(), 1);
    assert!(run_ends(&daemon).is_empty());
}
