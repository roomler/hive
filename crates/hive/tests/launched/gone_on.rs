//! Hive goes on with a session of which nothing runs, asked without any surface: one process starts on it in its place
//! and takes the words of the person, and its end is recorded behind the one that stood before.

use hive::daemon::hub::own::Proof;
use hive::daemon::launched::acts::Acting;
use hive::daemon::launched::commands::own::{Before, OfTheFile, Stood};
use hive_core::event::session::{Resumed, Started};

use super::*;

const PART: &str = "look at Worker::launch in crates/hive/src/daemon/launched/part.rs";
const COMMAND: &str = "look at crates/hive/src/daemon/launched/commands/own.rs";
const ENDING: &str = "look at crates/hive/src/daemon/launched/ending.rs";

/// The id that the harness gave the session of the person.
pub(super) const OWN: &str = "5b1f0e64-9a77-4c3e-8d42-71c6a2b0e9f3";

/// A session that the person started in a terminal of the folder of `home` and closed, in the log of `daemon`.
pub(super) fn closed(daemon: &Daemon, home: &Home) -> Stood {
    closed_in(daemon, home.folder())
}

/// [`closed`], in the folder `home`.
pub(super) fn closed_in(daemon: &Daemon, home: &Path) -> Stood {
    let harness_id = ExternalId::from_reported(OWN).expect("an id");
    let session = SessionId::derived(&harness(), None, &harness_id);
    let (run, agent) = (RunId::derived(session), AgentId::derived(session));
    let started = Started {
        harness: harness(),
        workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
        harness_id: Some(harness_id.clone()),
    };
    let ended = hive_core::event::session::Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    };
    let of_the_start = EventId::derived(&EventKey {
        session,
        kind: KindName::of::<Started>(),
        harness_id: harness_id.clone(),
    });
    let of_the_end = EventId::new(at(), [2; RANDOM_BYTES]);
    let texts = [
        (of_the_start, Data::SessionStarted(started)),
        (of_the_end, Data::SessionEnded(ended)),
    ]
    .map(|(id, data)| {
        let event = Event::new(EventFields {
            id,
            at: at(),
            node: NodeId::new(at(), [7; RANDOM_BYTES]),
            source: Source::Hook,
            run: Some(run),
            agent: Some(agent),
            session: Some(session),
            turn: None,
            actor: None,
            data,
        });
        serde_json::to_string(&event.expect("an event")).expect("JSON")
    });
    let wrote = (daemon.memory).run(|writing| writing.writer().append(texts.to_vec()).map(|_| ()));
    wrote.expect("the life of the session");
    Stood {
        session,
        run,
        agent,
        harness_id,
        placement: Placement::new(PlacementFields::Observed {
            harness: harness(),
            node: NodeId::new(at(), [7; RANDOM_BYTES]),
            workspace: WorkspaceId::new(at(), [4; RANDOM_BYTES]),
            model: None,
            effort: None,
            account: Some(placed_account()),
        })
        .expect("a placement"),
        workspace: home.join("workspace"),
        profile: home.join("profile"),
        file: OfTheFile {
            length: 9_000,
            written: at(),
        },
        by: Proof::ItsEnd,
        is_closed_there: false,
    }
}

/// Writes what a hook says of the session at `at`, as the ingest does.
fn hooks(daemon: &Daemon, stood: &Stood, seed: u8, at: Timestamp, data: Data) {
    let event = Event::new(EventFields {
        id: EventId::new(at, [seed; RANDOM_BYTES]),
        at,
        node: NodeId::new(at, [7; RANDOM_BYTES]),
        source: Source::Hook,
        run: Some(stood.run),
        agent: Some(stood.agent),
        session: Some(stood.session),
        turn: None,
        actor: None,
        data,
    });
    let text = serde_json::to_string(&event.expect("an event")).expect("JSON");
    let wrote = (daemon.memory).run(|writing| writing.writer().append(vec![text]).map(|_| ()));
    wrote.expect("the store takes it");
}

/// The command of `actor` to go on with it now, not yet recorded.
pub(super) fn goes_on(
    part: &Launched,
    stood: &Stood,
    actor: &Actor,
    text: Option<&str>,
) -> Result<Recording, Answer> {
    goes_on_at(part, stood, actor, text, SystemClock.now())
}

/// [`goes_on`], asked at `time`.
fn goes_on_at(
    part: &Launched,
    stood: &Stood,
    actor: &Actor,
    text: Option<&str>,
    time: Timestamp,
) -> Result<Recording, Answer> {
    let asked = Asked {
        route: "sessions.continue",
        session: Some(stood.session),
        body: b"{}",
        actor: Some(actor),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        at: time,
    };
    (part.commands()).goes_on(&asked, stood.clone(), text.map(str::to_owned))
}

pub(super) fn person() -> Actor {
    Actor::Person {
        person: PersonId::new(at(), [5; RANDOM_BYTES]),
    }
}

/// Records `asked` as the writer of the store does.
pub(super) fn record(daemon: &Daemon, asked: Recording) -> Result<(), String> {
    let decided = daemon.memory.run(|writing| asked.record(writing));
    match decided.expect("the store takes it") {
        Decided::Recorded { .. } => Ok(()),
        Decided::Refused(answer) => Err(words(&answer)),
    }
}

/// The person goes on with it, and is let through.
pub(super) fn on(daemon: &Daemon, part: &Launched, stood: &Stood, text: Option<&str>) {
    let asked = goes_on(part, stood, &person(), text);
    let asked = asked.unwrap_or_else(|answer| panic!("{}: {COMMAND}", words(&answer)));
    record(daemon, asked).unwrap_or_else(|why| panic!("{why}: {COMMAND}"));
}

pub(super) fn words(answer: &Answer) -> String {
    String::from_utf8_lossy(&answer.body).into_owned()
}

/// The prompts that reached the harness installed in `kit`.
fn prompts(kit: &Path) -> Vec<String> {
    let reached = Installed::at(kit.to_owned()).reached();
    (reached.iter())
        .filter_map(|line| serde_json::from_str::<Reached>(line).ok())
        .filter_map(|reached| serde_json::from_str::<serde_json::Value>(&reached.what).ok())
        .filter(|sent| sent["type"] == "user")
        .filter_map(|sent| sent["message"]["content"].as_str().map(str::to_owned))
        .collect()
}

/// How often a harness was started to go on with [`OWN`], and how often anew.
pub(super) fn starts(kit: &Path) -> (usize, usize) {
    let reached = Installed::at(kit.to_owned()).reached();
    let of = |flag: &str| {
        let has = |line: &&String| line.contains(flag);
        reached.iter().filter(has).count()
    };
    (of("--resume"), of("--session-id"))
}

/// The ends, the resumes and the prompts of the session, in the order of the log.
fn log(daemon: &Daemon) -> Vec<String> {
    let stores = daemon.memory.0.lock().expect("the store");
    (events(&stores.written.reader()).iter())
        .filter_map(|text| match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => Some(*event),
            _ => None,
        })
        .filter_map(|event| match &event.data {
            Data::SessionEnded(ended) => Some(format!("{:?}", ended.cause)),
            Data::SessionResumed(_) => Some("session.resumed".into()),
            Data::SessionPrompted(_) => Some("session.prompted".into()),
            _ => None,
        })
        .collect()
}

/// How many observations of `session` the intake took, whichever reader gave them: each process on a session has a
/// reader of its own.
fn all_of(taken: &Taken, session: SessionId) -> usize {
    let lines = taken.0.lock().expect("what was taken");
    lines.get(&session).map_or(0, Vec::len)
}

/// The script of a harness that goes on with [`OWN`] as often as `lives` says, each time for that many prompts.
pub(super) fn lives(kit: &Path, lives: &[usize]) {
    let steps = (lives.iter()).flat_map(|prompts| {
        let mut steps = vec![Step::Start {
            resumed_from: Some(OWN.into()),
        }];
        steps.extend((0..*prompts).map(|_| Step::Await(Awaited::FollowUp)));
        steps.push(Step::End { exit: 0 });
        steps
    });
    let own = ExternalId::from_reported(OWN).expect("an id");
    script(kit, &own, steps.collect());
}

/// The session keeps its ids, its process is told to resume it, and the words of the person are its next prompt. It
/// takes more of them like any session that Hive runs. Its end stands behind the one of the terminal. Then Hive goes on
/// with it once more, and nothing that the first process said is taken a second time.
#[test]
fn hive_goes_on_with_a_session_of_the_person_and_later_once_more() {
    let home = Home::new("launched-part-goes-on").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[2, 1]);
    let daemon = Daemon::new(home.folder());
    let taken = Arc::new(Taken::default());
    let mut launched = part(every_seam(home.folder()), &kit, &taken);
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let session = stood.session;

    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    assert_eq!(launched.held(), [session], "{PART}");
    assert_eq!(starts(&kit), (1, 0), "{PART}");
    let again = goes_on(&launched, &stood, &person(), None).err();
    let again = again.map(|answer| words(&answer)).unwrap_or_default();
    assert!(again.contains("Hive runs this session already"), "{again}");
    daemon
        .ask(&launched, "sessions.prompt", Some(session), &text(COUNT))
        .unwrap_or_else(|answer| panic!("{}", words(&answer)));
    daemon.within("the session ends", || {
        of_kind(&daemon, "session.ended").len() == 2
    });
    assert_eq!(prompts(&kit), ["Weigh the pears.", COUNT], "{PART}");
    let first = [
        "Closed",
        "session.prompted",
        "session.resumed",
        "session.prompted",
        "Closed",
    ];
    assert_eq!(log(&daemon), first, "look at Ender::end_of in part.rs");

    // The last of its keeper and of its stream goes a moment later, and until then the command is refused in words.
    let folder = home.folder().join(SESSIONS).join(OWN);
    let lines = stream_lines(&folder).len();
    assert!(lines > 0, "the premise");
    daemon.within("Hive goes on with it again", || {
        let asked = goes_on(&launched, &stood, &person(), None);
        asked.is_ok_and(|asked| record(&daemon, asked).is_ok())
    });
    daemon.within("a second process runs", || {
        starts(&kit) == (2, 0) && all_of(&taken, session) > lines
    });
    // What the part was told of the first process, as that its stream came to its end, is none of the second one.
    daemon.within("the part says that it runs", || {
        let runs = launched.versions().runs(&[session].into());
        runs.contains_key(&session)
    });
    daemon
        .ask(&launched, "sessions.prompt", Some(session), &text("Done?"))
        .unwrap_or_else(|answer| panic!("{}", words(&answer)));
    daemon.within("it ends as well", || {
        of_kind(&daemon, "session.ended").len() == 3
    });
    assert_eq!(starts(&kit), (2, 0), "{PART}");
    assert_eq!(prompts(&kit), ["Weigh the pears.", COUNT, "Done?"]);
    assert_eq!(
        all_of(&taken, session),
        lines + stream_lines(&folder).len(),
        "a line is taken twice or not at all: look at Shared::makes_room in part.rs"
    );
}

/// Asks the command `route` of the session of `stood` at its own time: a stop from before its process would count for none
/// of it.
fn asks_now(
    daemon: &Daemon,
    part: &Launched,
    stood: &Stood,
    route: &str,
    body: &serde_json::Value,
) {
    let body = body.to_string();
    let asked = part.commands().asked(Asked {
        route,
        session: Some(stood.session),
        body: body.as_bytes(),
        actor: Some(&person()),
        node: NodeId::new(at(), [7; RANDOM_BYTES]),
        at: SystemClock.now(),
    });
    let asked = asked.unwrap_or_else(|answer| panic!("{route}: {}", words(&answer)));
    record(daemon, asked).unwrap_or_else(|why| panic!("{route}: {why}"));
}

/// The person goes on with it without words, and is let through or reads why not.
fn tries(daemon: &Daemon, part: &Launched, stood: &Stood) -> Result<(), String> {
    let asked = goes_on(part, stood, &person(), None);
    record(daemon, asked.map_err(|answer| words(&answer))?)
}

/// The person stopped a session in Hive and goes on with it there without a word. Its new process is killed: that is the
/// end then, and the session does not read as stopped by the person, who took that back.
#[test]
fn a_return_without_words_takes_the_stop_of_before_back() {
    let home = Home::new("launched-part-goes-on-unsaid").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[9]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    asks_now(
        &daemon,
        &launched,
        &stood,
        "sessions.stop",
        &serde_json::json!({}),
    );
    daemon.within("Hive goes on with it again", || {
        tries(&daemon, &launched, &stood).is_ok()
    });
    let tree = home.folder().join(SESSIONS).join(OWN).join(TREE);
    daemon.within("the second process runs", || {
        starts(&kit) == (2, 0) && tree.exists()
    });
    let record = std::fs::read(&tree).expect("the record of its tree");
    let record: Record = serde_json::from_slice(&record).expect("the record");
    hive_testkit::fake::orphan::kill(record.harness);
    daemon.within("its end is recorded", || ends(&daemon).len() == 3);
    let killed = if cfg!(unix) { "killed" } else { "crashed" };
    assert_eq!(
        ends(&daemon),
        ["closed", "stopped", killed],
        "look at Ender::end_of in part.rs"
    );
}

/// The log did not take a line of the last process yet. Hive starts no other one until it did, since the stream goes then.
#[test]
fn no_second_process_starts_before_each_line_of_the_first_one_is_kept() {
    let home = Home::new("launched-part-goes-on-short").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[2, 1]);
    let daemon = Daemon::new(home.folder());
    let intake = Arc::new(Short {
        taken: Arc::default(),
        full: AtomicBool::new(false),
        refused: AtomicUsize::new(0),
    });
    let taking = Arc::clone(&intake) as Arc<dyn Intake>;
    let mut launched = part_into(home.folder(), &kit, taking, 60_000);
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    intake.full.store(true, Ordering::SeqCst);
    daemon
        .ask(
            &launched,
            "sessions.prompt",
            Some(stood.session),
            &text(COUNT),
        )
        .unwrap_or_else(|answer| panic!("{}", words(&answer)));
    daemon.within("a line is not kept, and the process is gone", || {
        let folder = home.folder().join(SESSIONS).join(OWN);
        intake.refused.load(Ordering::SeqCst) > 0 && !folder.join(REACH).exists()
    });
    for _ in 0..3 {
        let refused = tries(&daemon, &launched, &stood).err().unwrap_or_default();
        assert!(
            refused.contains("has not finished with the last process"),
            "{refused}: look at Shared::makes_room in part.rs"
        );
    }
    intake.full.store(false, Ordering::SeqCst);
    let folder = home.folder().join(SESSIONS).join(OWN);
    let lines = stream_lines(&folder).len();
    daemon.within("each line is kept, and Hive goes on with it", || {
        tries(&daemon, &launched, &stood).is_ok()
    });
    assert!(
        all_of(&intake.taken, stood.session) >= lines,
        "a line is lost"
    );
}

/// The log did not take the end of the last process yet. Hive starts no other one until it did: that end would stand behind
/// the record of the new process, which would read as ended while it runs. Where the command was asked before that end
/// and had to wait for its turn at the log, its record stands behind the end all the same. So the second process gets an end
/// of its own once it is killed.
#[test]
fn no_second_process_starts_before_the_end_of_the_first_one_is_written() {
    let home = Home::new("launched-part-goes-on-unended").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[2, 2]);
    let mut daemon = Daemon::new(home.folder());
    let refusing = TakesNoEvent::before(&daemon.memory);
    daemon.writer = Arc::clone(&refusing) as Arc<dyn Write>;
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let says = |words: &str| {
        let asked = daemon.ask(
            &launched,
            "sessions.prompt",
            Some(stood.session),
            &text(words),
        );
        asked.unwrap_or_else(|answer| panic!("{}", self::words(&answer)));
    };
    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    refusing.refuses.store(true, Ordering::SeqCst);
    says(COUNT);
    let folder = home.folder().join(SESSIONS).join(OWN);
    daemon.within("the process is gone, and the log refuses its end", || {
        daemon.diagnosed().contains("is not recorded yet") && !folder.join(REACH).exists()
    });
    for _ in 0..3 {
        let refused = tries(&daemon, &launched, &stood).err().unwrap_or_default();
        assert!(
            refused.contains("has not finished with the last process"),
            "{refused}: look at Running::unwritten in part.rs"
        );
    }
    refusing.refuses.store(false, Ordering::SeqCst);
    let ended = || of_kind(&daemon, "session.ended");
    daemon.within("its end is written", || ended().len() == 2);
    let before = ended()[1].at.unix_millis() - 5;
    let before = Timestamp::from_unix_millis(before).expect("a time");
    daemon.within("Hive goes on with it", || {
        let words = Some("And the plums.");
        let asked = goes_on_at(&launched, &stood, &person(), words, before);
        asked.is_ok_and(|asked| record(&daemon, asked).is_ok())
    });
    daemon.within("a second process has the words", || {
        prompts(&kit).len() == 3
    });
    assert_eq!(starts(&kit), (2, 0), "{PART}");
    killed(&home);
    daemon.within("the second one has its own end", || ended().len() == 3);
    let expected = [
        "Closed",
        "session.prompted",
        "session.resumed",
        "session.prompted",
        "Closed",
        "session.prompted",
        "session.resumed",
        "Lost",
    ];
    assert_eq!(log(&daemon), expected, "look at behind in commands/own.rs");
}

/// Kills the process of Hive on the session and its keeper.
fn killed(home: &Home) {
    let folder = home.folder().join(SESSIONS).join(OWN);
    let read = |name: &str| std::fs::read(folder.join(name)).expect("a record of its keeper");
    let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach reads");
    let tree: Record = serde_json::from_slice(&read(TREE)).expect("the record reads");
    for process in [reach.keeper, tree.harness] {
        hive_testkit::fake::orphan::kill(process);
        assert!(gone_within(process), "{process} runs on");
    }
}

/// The process of Hive and its keeper are killed while the daemon runs. The session has its end then, and nothing is left
/// that holds the next process back.
#[test]
fn a_session_whose_keeper_was_killed_goes_on_while_the_daemon_runs() {
    let home = Home::new("launched-part-goes-on-keeper").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    // The second process goes on in the script where the first one was killed.
    lives(&kit, &[9]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    killed(&home);
    daemon.within("its end is recorded", || ends(&daemon).len() == 2);
    assert_eq!(ends(&daemon), ["closed", "lost"], "{ENDING}");
    daemon.within("Hive goes on with it again", || {
        let asked = goes_on(&launched, &stood, &person(), Some("And the plums."));
        asked.is_ok_and(|asked| record(&daemon, asked).is_ok())
    });
    daemon.within("the second process has the words", || {
        prompts(&kit).len() == 2
    });
    assert_eq!(starts(&kit), (2, 0), "{PART}");
}

/// A stop ends the process that it was meant for and nothing that Hive starts on the session later: that one takes its
/// prompts, and a stop of its own.
#[test]
fn a_session_that_was_stopped_goes_on_and_is_stopped_once_more() {
    let home = Home::new("launched-part-goes-on-stopped").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    // The second process goes on in the script where the first one was stopped.
    lives(&kit, &[9]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let asks =
        |route: &str, body: &serde_json::Value| asks_now(&daemon, &launched, &stood, route, body);
    on(&daemon, &launched, &stood, Some("Weigh the pears."));
    daemon.within("its process has the words", || prompts(&kit).len() == 1);
    asks("sessions.stop", &serde_json::json!({}));
    daemon.within("Hive goes on with it again", || {
        let asked = goes_on(&launched, &stood, &person(), Some("And the plums."));
        asked.is_ok_and(|asked| record(&daemon, asked).is_ok())
    });
    daemon.within("the second process has the words", || {
        prompts(&kit).len() == 2
    });
    asks("sessions.prompt", &text("Done?"));
    daemon.within("it takes a prompt", || prompts(&kit).len() == 3);
    asks("sessions.stop", &serde_json::json!({}));
    daemon.within("it ends as well", || launched.held().is_empty());
    assert_eq!(starts(&kit), (2, 0), "{PART}");
    assert_eq!(ends(&daemon), ["closed", "stopped", "stopped"], "{PART}");
}

/// The end that stands for the session of `stood`, or `None` where the log holds no such session. The log of these tests
/// holds no start of its agent, so the tree is asked by the agent.
fn stands(daemon: &Daemon, stood: &Stood) -> Option<Option<EndCause>> {
    let stores = daemon.memory.0.lock().expect("the store");
    let tree = tree_of(&stores);
    let sessions = tree.sessions(stood.agent);
    let record = sessions.iter().find(|record| record.id == stood.session);
    record.map(|record| record.end.as_ref().map(|end| end.cause))
}

/// The process of Hive ended while no daemon ran. Its own hook had said that it took the session up, which is no word
/// of another process, so the next daemon writes its end. Where the person took the session into a terminal after that,
/// the end stands before it, and the session goes on as theirs.
#[test]
fn a_process_that_went_while_no_daemon_ran_gets_its_end() {
    for is_taken in [false, true] {
        let home = Home::new("launched-part-goes-on-lost").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        lives(&kit, &[2]);
        let daemon = Daemon::new(home.folder());
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        Standing::named(&launched, None);
        daemon.start(&mut launched);
        let stood = closed(&daemon, &home);
        on(&daemon, &launched, &stood, Some("Weigh the pears."));
        daemon.within("its process has the words", || prompts(&kit).len() == 1);
        drop(launched);
        last_turn(&daemon, &home.folder().join(SESSIONS).join(OWN));
        let recorded = of_kind(&daemon, "session.resumed").remove(0).at;
        for (seed, millis) in [(11, 1), (12, 60_000)]
            .into_iter()
            .take(1 + usize::from(is_taken))
        {
            let later = hive_core::time::Duration::from_millis(millis);
            let at = recorded.checked_add(later.expect("a duration"));
            let took_it_up = Data::SessionResumed(Resumed {
                rotation: None,
                placement: None,
            });
            hooks(&daemon, &stood, seed, at.expect("a time"), took_it_up);
        }
        let mut again = part(every_seam(home.folder()), &kit, &Arc::default());
        Standing::named(&again, None);
        daemon.start(&mut again);
        daemon.within("the part lets the session go", || again.held().is_empty());
        let case = format!("taken: {is_taken}, look at Ender::end in part.rs");
        assert_eq!(ends(&daemon), ["closed", "lost"], "{case}");
        let stands = stands(&daemon, &stood);
        let lost = (!is_taken).then_some(EndCause::Lost {});
        assert_eq!(stands, Some(lost), "{case}");
    }
}

/// The process of Hive ended while no daemon ran, and the person asks as soon as the next daemon runs. That start owes the
/// end of the process, and the log may refuse it at first. Nothing starts before that end is written. The process that Hive
/// starts behind it is held, its files are there and no end stands behind its record, whatever the start does late. So
/// it has the session alone.
#[test]
fn no_process_starts_before_the_end_that_a_start_of_the_daemon_owes() {
    for (round, is_refused) in [true, false, false, false].into_iter().enumerate() {
        let home = Home::new("launched-part-goes-on-owed").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        lives(&kit, &[9, 9]);
        let mut daemon = Daemon::new(home.folder());
        let refusing = TakesNoEvent::before(&daemon.memory);
        daemon.writer = Arc::clone(&refusing) as Arc<dyn Write>;
        let anew = || {
            let taken = Arc::new(Taken::default());
            let mut launched = part(every_seam(home.folder()), &kit, &taken);
            Standing::named(&launched, None);
            daemon.start(&mut launched);
            launched
        };
        let case =
            format!("round {round}, look at Shared::still and Running::unwritten in part.rs");
        let folder = home.folder().join(SESSIONS).join(OWN);
        let launched = anew();
        let stood = closed(&daemon, &home);
        on(&daemon, &launched, &stood, Some("Weigh the pears."));
        daemon.within("its process has the words", || prompts(&kit).len() == 1);
        drop(launched);
        let record = || {
            let read = std::fs::read(folder.join(TREE)).expect("the record of its tree");
            serde_json::from_slice::<Record>(&read).expect("it reads")
        };
        hive_testkit::fake::orphan::kill(record().harness);
        daemon.within("its keeper ends", || !folder.join(REACH).exists());
        refusing.refuses.store(is_refused, Ordering::SeqCst);
        let launched = anew();
        if is_refused {
            daemon.within("the log refuses its end", || {
                daemon.diagnosed().contains("is not recorded yet")
            });
            for _ in 0..3 {
                let refused = tries(&daemon, &launched, &stood).err().unwrap_or_default();
                let why = "has not finished with the last process";
                assert!(refused.contains(why), "{case}: {refused}");
            }
            refusing.refuses.store(false, Ordering::SeqCst);
        }
        daemon.within("Hive goes on with it", || {
            tries(&daemon, &launched, &stood).is_ok()
        });
        assert_eq!(ends(&daemon), ["closed", "lost"], "{case}");
        daemon.within("the second process runs", || {
            starts(&kit) == (2, 0) && folder.join(TREE).exists()
        });
        // A prompt goes in, so the part and its keeper know it.
        daemon
            .ask(
                &launched,
                "sessions.prompt",
                Some(stood.session),
                &text("And the plums."),
            )
            .unwrap_or_else(|answer| panic!("{case}: {}", words(&answer)));
        daemon.within("it has the words", || prompts(&kit).len() == 2);
        let third = tries(&daemon, &launched, &stood).err().unwrap_or_default();
        assert!(
            third.contains("runs this session already"),
            "{case}: {third}"
        );
        assert_eq!(stands(&daemon, &stood), Some(None), "{case}");
        assert_eq!(launched.held(), [stood.session], "{case}");
        for name in [KEPT, REACH, TREE] {
            assert!(folder.join(name).exists(), "{case}: {name}");
        }
        hive_testkit::fake::orphan::kill(record().harness);
        daemon.within("the second one has its own end", || {
            ends(&daemon).len() == 3
        });
    }
}

/// A terminal took the session up while the command waited for its turn at the log. The record stands at the time of the
/// command and before that terminal, so the look right before the process starts finds it behind the record.
#[test]
fn a_terminal_that_came_while_the_command_waited_stands_behind_the_record() {
    let home = Home::new("launched-part-goes-on-waited").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[1]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    let standing = Standing::named(&launched, Some("the person took it up in a terminal"));
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let asked_at = SystemClock.now();
    let asked = goes_on_at(&launched, &stood, &person(), None, asked_at);
    let asked = asked.unwrap_or_else(|answer| panic!("{}: {COMMAND}", words(&answer)));
    let took_it_up = Data::SessionResumed(Resumed {
        rotation: None,
        placement: None,
    });
    hooks(&daemon, &stood, 11, after(asked_at, 5), took_it_up);
    record(&daemon, asked).expect("it is recorded");
    daemon.within("the part asks once more", || {
        !standing.asked.lock().expect("the looks").is_empty()
    });
    let left = standing.asked.lock().expect("the looks")[0];
    assert_eq!(left.at, asked_at, "look at behind in commands/own.rs");
}

/// Nobody but a person goes on with a session of theirs.
#[test]
fn no_agent_and_no_rule_goes_on_with_a_session() {
    let home = Home::new("launched-part-goes-on-who").expect("a folder");
    let kit = installed(home.folder());
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    for actor in [
        serde_json::json!({"kind": "agent", "agent": stood.agent}),
        serde_json::json!({"kind": "rule", "rule": "take-recommendation", "project": null}),
    ] {
        let actor: Actor = serde_json::from_value(actor).expect("an actor");
        let refused = goes_on(&launched, &stood, &actor, None).err();
        let refused = refused.map(|answer| words(&answer)).unwrap_or_default();
        assert!(refused.contains("Only the person"), "{refused}: {COMMAND}");
    }
}

/// What may be left of an earlier process keeps a second one away, and so do a stop that is not done and a launch that
/// is under way, also that of another session of the agent. Of two commands that the door let through at once one starts a process.
#[test]
fn a_session_gets_no_second_process() {
    let home = Home::new("launched-part-goes-on-twice").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[1]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let folder = home.folder().join(SESSIONS).join(OWN);
    std::fs::create_dir_all(&folder).expect("the folder of the session");
    let asks = || goes_on(&launched, &stood, &person(), None);
    let let_through = || asks().unwrap_or_else(|answer| panic!("{}", words(&answer)));
    let event = EventId::new(at(), [9; RANDOM_BYTES]);
    let stop = serde_json::to_string(&Pending::Stop { event }).expect("JSON");
    std::fs::create_dir_all(folder.join(PENDING)).expect("the folder of the commands");
    let undone = format!("{PENDING}/00000000000000000001-stop.json");
    let kept = serde_json::json!({
        "session": stood.session, "run": stood.run, "agent": stood.agent, "reach": "{}"
    });
    let (not_over, unread) = (
        "has not finished with the last process",
        "cannot read what it kept of the last process",
    );
    for (left, text, says) in [
        (KEPT, &*kept.to_string(), not_over),
        (KEPT, "{}", unread),
        (REACH, "{}", not_over),
        (TREE, "{}", not_over),
        (&*undone, &*stop, not_over),
    ] {
        std::fs::write(folder.join(left), text).expect("what is left");
        let refused = record(&daemon, let_through()).err().unwrap_or_default();
        assert!(
            refused.contains(says),
            "{left}, {text}: {refused}: look at Shared::makes_room in part.rs"
        );
        std::fs::remove_file(folder.join(left)).expect("it goes");
    }
    let under_way = home.folder().join(LAUNCHING);
    std::fs::create_dir_all(&under_way).expect("the folder of the launches");
    let under_way = under_way.join("left.json");
    // One that is under way, and one that an earlier daemon left of the session itself and that nobody settled yet.
    for (session, says) in [
        (
            SessionId::new(at(), [11; RANDOM_BYTES]),
            "another session of this agent",
        ),
        (stood.session, "is still starting a process"),
    ] {
        let left = Launching {
            event,
            end: EventId::new(at(), [10; RANDOM_BYTES]),
            run_end: None,
            node: NodeId::new(at(), [7; RANDOM_BYTES]),
            session,
            run: stood.run,
            agent: stood.agent,
            harness_id: None,
        };
        let left = serde_json::to_vec(&left).expect("JSON");
        std::fs::write(&under_way, left).expect("the launch");
        let refused = record(&daemon, let_through()).err().unwrap_or_default();
        assert!(refused.contains(says), "{refused}: {COMMAND}");
        std::fs::remove_file(&under_way).expect("it is over");
    }
    let (first, second) = (let_through(), let_through());
    assert_eq!(record(&daemon, first), Ok(()));
    let refused = record(&daemon, second).err().unwrap_or_default();
    assert!(refused.contains("already"), "{refused}: {COMMAND}");
    daemon.within("it runs", || launched.held() == [stood.session]);
    daemon.within("its harness starts", || starts(&kit) == (1, 0));
    let resumed = of_kind(&daemon, "session.resumed").len();
    assert_eq!(resumed, 1, "a refusal is no record");
}

/// The daemon says right before the start whether the session stands as it was left.
pub(super) struct Standing {
    /// What happened to it, if anything did.
    happened: Option<&'static str>,
    /// Whether steer went off after that question and before the process starts.
    is_off: bool,
    /// Of which looks it was asked.
    asked: Mutex<Vec<Before>>,
}

impl Standing {
    /// Names one to `part`, which says that `happened`.
    pub(super) fn named(part: &Launched, happened: Option<&'static str>) -> Arc<Self> {
        Self::told(part, happened, false)
    }

    fn told(part: &Launched, happened: Option<&'static str>, is_off: bool) -> Arc<Self> {
        let asked = Mutex::new(Vec::new());
        let standing = Arc::new(Self {
            happened,
            is_off,
            asked,
        });
        part.asks(Arc::clone(&standing) as Arc<dyn Lets>);
        standing
    }
}

impl Lets for Standing {
    fn answer(&self, _: EventId) -> Option<bool> {
        Some(true)
    }

    fn command(&self) -> bool {
        true
    }

    fn acts(&self, _: SessionId) -> Option<Acting> {
        (!self.is_off).then(|| Acting::with(()))
    }

    fn stands_still(&self, _: SessionId, left: &Before) -> Result<(), String> {
        self.asked.lock().expect("the looks").push(*left);
        self.happened.map_or(Ok(()), |what| Err(what.into()))
    }
}

/// The part asks once more right before the process starts. Where the answer is no, or steer went off behind it, nothing
/// starts, and the record gets its end though one stands from before.
#[test]
fn a_session_that_was_taken_up_meanwhile_gets_no_process() {
    let taken = "the person took it up in a terminal";
    for (happened, is_off, why) in [
        (Some(taken), false, taken),
        (None, true, "the daemon lets no launch begin now"),
    ] {
        let home = Home::new("launched-part-goes-on-taken").expect("a folder");
        let _ends = Ends(home.folder().to_owned());
        let kit = installed(home.folder());
        lives(&kit, &[1]);
        let daemon = Daemon::new(home.folder());
        let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
        let standing = Standing::told(&launched, happened, is_off);
        daemon.start(&mut launched);
        let stood = closed(&daemon, &home);
        on(&daemon, &launched, &stood, Some("Weigh the pears."));
        daemon.within("the end is recorded", || {
            of_kind(&daemon, "session.ended").len() == 2
        });
        let recorded = of_kind(&daemon, "session.resumed").remove(0);
        let left = Before {
            at: recorded.at,
            file: stood.file,
            by: stood.by,
            is_closed_there: false,
        };
        let asked = standing.asked.lock().expect("the looks").clone();
        assert_eq!(asked, [left], "it is asked once, by what was left: {PART}");
        assert_eq!((starts(&kit), launched.held().len()), ((0, 0), 0), "{PART}");
        let expected = ["Closed", "session.prompted", "session.resumed", "Lost"];
        assert_eq!(log(&daemon), expected, "look at ends_launch in part.rs");
        let of_the_launch = of_kind(&daemon, "session.ended").remove(1).at;
        assert_eq!(of_the_launch, after(recorded.at, 1), "{ENDING}");
        daemon.within("the log of the daemon says why", || {
            daemon.diagnosed().contains(why)
        });
    }
}

/// Something of a process is in the folder of the session, though the command found nothing there. Nothing starts beside it.
#[test]
fn no_process_starts_in_a_folder_that_holds_something_of_another_one() {
    let home = Home::new("launched-part-goes-on-left").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[1]);
    let daemon = Daemon::new(home.folder());
    let mut launched = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&launched, None);
    daemon.start(&mut launched);
    let stood = closed(&daemon, &home);
    let folder = home.folder().join(SESSIONS).join(OWN);
    let asked = goes_on(&launched, &stood, &person(), Some("Weigh the pears."));
    let asked = asked.unwrap_or_else(|answer| panic!("{}: {COMMAND}", words(&answer)));
    // The part does nothing before the record is kept, and so before this job is over.
    let decided = daemon.memory.run(|writing| {
        let decided = asked.record(writing);
        std::fs::create_dir_all(&folder).expect("the folder of the session");
        std::fs::write(folder.join(STREAM), "{}\n").expect("a line of another process");
        decided
    });
    let decided = decided.expect("the store takes it");
    assert!(matches!(decided, Decided::Recorded { .. }), "{COMMAND}");
    daemon.within("the end is recorded", || ends(&daemon).len() == 2);
    assert_eq!((starts(&kit), launched.held().len()), ((0, 0), 0), "{PART}");
    assert!(daemon.diagnosed().contains("is there already"), "{PART}");
}

/// A daemon that is killed right after the record leaves it to its next start, which ends it, though the log holds an
/// end of the session from before. It starts nothing late.
#[test]
fn a_return_that_a_killed_daemon_left_gets_its_end() {
    let (daemon, stood) = killed_behind_the_record(None);
    assert_eq!(stands(&daemon, &stood), Some(Some(EndCause::Lost {})));
}

/// No process of Hive was in the session, and the person opened it in a terminal before the next start of the daemon, or
/// in the moment of the record. So its end is no end of what runs there, and the log says that the person runs it.
#[test]
fn a_return_that_never_began_ends_nothing_of_a_terminal_that_came_since() {
    for came in [1, 60_000] {
        let (daemon, stood) = killed_behind_the_record(Some(came));
        assert_eq!(stands(&daemon, &stood), Some(None), "{came}: {ENDING}");
        let stores = daemon.memory.0.lock().expect("the store");
        let tree = tree_of(&stores);
        let last = tree.processes(stood.session).expect("it ended before");
        assert!(!last.is_hives(), "{came}: {ENDING}");
    }
}

/// The log and the session after the next start of a daemon that was killed right behind the record that it goes on with
/// that session. A hook said this many milliseconds behind the record that a terminal took it up, if one did.
fn killed_behind_the_record(came: Option<u64>) -> (Daemon, Stood) {
    let home = Home::new("launched-part-goes-on-killed").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    lives(&kit, &[1]);
    let daemon = Daemon::new(home.folder());
    let stood = closed(&daemon, &home);
    let ended = of_kind(&daemon, "session.ended").remove(0);
    let record = Event::new(EventFields {
        id: EventId::new(at(), [77; RANDOM_BYTES]),
        source: Source::Hive,
        actor: Some(person()),
        data: Resumed {
            rotation: None,
            placement: None,
        }
        .into(),
        ..(*ended).clone()
    });
    let record = record.expect("the record of the return");
    let left = Launching {
        event: record.id,
        end: EventId::new(at(), [78; RANDOM_BYTES]),
        run_end: None,
        node: record.node,
        session: stood.session,
        run: stood.run,
        agent: stood.agent,
        harness_id: Some(stood.harness_id.clone()),
    };
    let record = serde_json::to_string(&record).expect("JSON");
    daemon.memory.run(|writing| {
        let taken = writing.writer().append(vec![record]);
        taken.expect("the store takes it");
    });
    if let Some(came) = came {
        let took_it_up = Data::SessionResumed(Resumed {
            rotation: None,
            placement: None,
        });
        hooks(&daemon, &stood, 79, after(at(), came), took_it_up);
    }
    // The next start reads what is committed, which the next job does.
    daemon.memory.run(|_| ());
    let folder = home.folder().join(LAUNCHING);
    std::fs::create_dir_all(&folder).expect("the folder");
    let left = serde_json::to_vec(&left).expect("JSON");
    std::fs::write(folder.join("left.json"), left).expect("the file");
    let mut again = part(every_seam(home.folder()), &kit, &Arc::new(Taken::default()));
    Standing::named(&again, None);
    daemon.start(&mut again);
    daemon.within("its end is recorded", || {
        of_kind(&daemon, "session.ended").len() == 2
    });
    let taken = came.map(|_| "session.resumed");
    let expected = ["Closed", "session.resumed"].into_iter().chain(taken);
    let expected: Vec<_> = expected.chain(["Lost"]).collect();
    assert_eq!(log(&daemon), expected, "look at ran_and_ended in part.rs");
    assert_eq!(starts(&kit), (0, 0), "it starts late");
    drop(again);
    (daemon, stood)
}

/// So many milliseconds after `at`.
fn after(at: Timestamp, millis: u64) -> Timestamp {
    let later = hive_core::time::Duration::from_millis(millis).expect("a duration");
    at.checked_add(later).expect("a time")
}
