//! A session of Hive whose process is over, or that is not held though its process may run: no next session begins beside
//! whoever works in it.

use super::*;

/// Ends the keeper of the session in `folder` and then its harness, each at once, as a system that takes both away.
fn kill(folder: &Path) {
    let read = |name: &str| std::fs::read(folder.join(name)).expect("a record of its keeper");
    let reach: Reach = serde_json::from_slice(&read(REACH)).expect("the reach reads");
    let tree: Record = serde_json::from_slice(&read(TREE)).expect("the record reads");
    for process in [reach.keeper, tree.harness] {
        hive_testkit::fake::orphan::kill(process);
        assert!(gone_within(process), "the process runs on");
    }
}

/// The hook of `point` with `more`, `later` milliseconds from now, in the session of `folder`.
fn tells(daemon: &Daemon, versions: Versions, folder: &Path, later: u64, point: &str, more: &str) {
    let of = |time: Timestamp| u64::try_from(time.unix_millis()).expect("a time");
    let millis = of(SystemClock.now()) - of(at()) + later;
    hook_after(daemon, versions, millis, &id_in(folder), point, more);
}

/// The refusal of a rotation of the session of `folder`, whose end is `end`, in its words.
fn refuses(
    daemon: &Daemon,
    part: &Launched,
    kit: &Path,
    folder: &Path,
    end: Option<EndCause>,
) -> String {
    let rotating = Rotating {
        named: id_in(folder),
        ..onward(daemon, place(daemon, end))
    };
    let kinds = daemon.memory.kinds();
    let refused = rotate(daemon, part, kit, rotating).expect_err("no next session begins");
    assert_eq!(refused.status, 422);
    assert_eq!(daemon.memory.kinds(), kinds, "nothing is written");
    assert_eq!(left_launching(&daemon.home), 0);
    words_of(&refused)
}

/// A session whose process was lost is held on, and the person may take it up in a terminal. The log says that it goes on
/// then, and no process of Hive is there to be stopped: the next session would work beside the terminal. So the rotation is
/// refused in words that name the terminal. While the end stands, the words say until when it is so.
#[test]
fn a_session_that_the_person_took_up_in_a_terminal_is_not_rotated() {
    let home = Home::new("launched-rotate-terminal").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, session, folder) = began(&home, &kit);
    let before = place(&daemon, None);
    kill(&folder);
    daemon.within("its end is recorded", || stands(&daemon, before).is_some());
    let end = stands(&daemon, before);
    let words = refuses(&daemon, &part, &kit, &folder, end);
    assert!(words.contains("until the daemon starts anew"), "{words}");

    let (versions, resume) = (part.versions(), r#","source":"resume""#);
    tells(
        &daemon,
        versions.clone(),
        &folder,
        1_000,
        "SessionStart",
        resume,
    );
    let prompt = r#","prompt":"On in the terminal.""#;
    tells(
        &daemon,
        versions,
        &folder,
        1_500,
        "UserPromptSubmit",
        prompt,
    );
    assert_eq!(stands(&daemon, before), None, "it goes on");
    let words = refuses(&daemon, &part, &kit, &folder, None);
    assert!(words.contains("in a terminal, close it there"), "{words}");
    assert_eq!((part.held(), left_pending(&folder)), (vec![session], 0));
}

/// The log holds no end of a session whose terminal was killed. The person goes on with its work in the next one all the
/// same, once whoever asks has proof that nothing runs it: it ends as rotated by them, and nothing is stopped. A rotation
/// that is no return has no such proof, and is refused.
#[test]
fn a_return_to_a_session_that_has_no_end_ends_it() {
    let home = Home::new("launched-rotate-no-end").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, session, folder) = began(&home, &kit);
    drop(part);
    kill(&folder);
    let mut part = {
        let gone = [KEPT, REACH, TREE].map(|name| std::fs::remove_file(folder.join(name)));
        assert!(gone.iter().all(Result::is_ok), "{gone:?}");
        super::super::part(every_seam(home.folder()), &kit, &Arc::default())
    };
    daemon.start(&mut part);
    let words = refuses(&daemon, &part, &kit, &folder, None);
    assert!(words.contains("holds no session"), "{words}");
    let rotating = Rotating {
        named: id_in(&folder),
        returns: true,
        ..onward(&daemon, place(&daemon, None))
    };
    let next = rotate(&daemon, &part, &kit, rotating);
    let next = next.unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || part.held() == [next]);
    let person = Actor::Person { person: person() };
    let by_them = (EndCause::Rotated {}, Some(person));
    assert_eq!(ends_of(&daemon, session), [by_them]);
    assert_eq!(left_pending(&folder), 0, "nothing is stopped");
}

/// What was kept of a session may not read as the daemon starts. The part takes it up no more then, and its harness runs on,
/// whatever end the log holds. No next session begins beside it, until nothing of it is left.
#[test]
fn a_session_whose_last_process_may_run_has_no_next_one() {
    let home = Home::new("launched-rotate-may-run").expect("a folder");
    let _ends = Ends(home.folder().to_owned());
    let kit = installed(home.folder());
    let (daemon, part, _, folder) = began(&home, &kit);
    drop(part);
    let kept = folder.join(KEPT);
    let bytes = std::fs::read(&kept).expect("it is kept");
    let mut broken: serde_json::Value = serde_json::from_slice(&bytes).expect("it reads");
    broken["reach"] = serde_json::json!("{}");
    std::fs::write(&kept, broken.to_string()).expect("it is written");
    let mut part = super::super::part(every_seam(home.folder()), &kit, &Arc::default());
    daemon.start(&mut part);
    assert!(part.held().is_empty(), "it is not taken up");
    let tree = std::fs::read(folder.join(TREE)).expect("the record");
    let tree: Record = serde_json::from_slice(&tree).expect("the record reads");
    assert_eq!(start_of(tree.harness), tree.start, "its harness runs");
    let over = r#","reason":"other""#;
    tells(&daemon, part.versions(), &folder, 0, "SessionEnd", over);
    let end = stands(&daemon, place(&daemon, None));
    assert!(end.is_some(), "the log says that it ended");
    let words = refuses(&daemon, &part, &kit, &folder, end);
    assert!(words.contains("which may run"), "{words}");

    kill(&folder);
    for name in [KEPT, REACH, TREE] {
        let words = refuses(&daemon, &part, &kit, &folder, end);
        assert!(words.contains("which may run"), "{name}: {words}");
        std::fs::remove_file(folder.join(name)).expect("it is there");
    }
    let rotating = Rotating {
        named: id_in(&folder),
        ..onward(&daemon, place(&daemon, end))
    };
    let next = rotate(&daemon, &part, &kit, rotating);
    let next = next.unwrap_or_else(|answer| panic!("it is refused: {}", words_of(&answer)));
    daemon.within("the next session begins", || part.held() == [next]);
}
