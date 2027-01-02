//! The work of an agent goes on by the word of the person at a terminal (`hive rotate`): in the next session of a session
//! that Hive launched, and in none of one that the person started by hand.

use hive_core::id::{ExternalId, SessionId};
use hive_orch::handoff::{ask, format::Section};

use super::*;

/// The work of an agent goes on in its next session, by the word of the person: from the handoff that the session writes,
/// from a pack of its conversation, and so too once the session was stopped, and once its process was killed while the daemon
/// runs on. Each next one starts once the harness of the one before is gone, and the agent stays the same.
#[test]
fn an_agent_goes_on_in_its_next_session_from_a_handoff_from_a_pack_after_a_stop_and_after_a_loss() {
    let whole = Whole::that_rests("launched-whole-rotate");
    let agent_of = |session: &str| {
        let view = whole.asked(&format!("/v1/sessions/{session}"));
        view.expect("the daemon knows the session")["item"]["session"]["agent"].clone()
    };
    // The session that the command named in its answer goes on.
    let goes_on = |words: &[&str]| {
        let raw = whole.done(&[&["rotate"][..], words, &["--json"]].concat());
        let raw: Value = serde_json::from_str(&raw).expect("the answer of the daemon");
        let event = raw["event"].as_str().expect("the event of the command");
        let event = whole.asked(&format!("/v1/events/{event}"));
        let session = event.expect("the event is in the log")["item"]["event"]["session"].clone();
        session.as_str().expect("a session").to_owned()
    };
    // Asked once the next session took its brief.
    let left = |session: &str, harness: u32| {
        assert_eq!(whole.state(session), "ended");
        assert_eq!(
            orphan::runs(harness),
            Ok(false),
            "two harnesses of one agent"
        );
    };

    let first = whole.launch("Count the apples.", [rests(1), rests(2)].concat());
    let agent = agent_of(&first);
    let refused = whole.hive(&["rotate", &first]);
    let said = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(
        !refused.status.success() && said.contains("is at work"),
        "{said}"
    );
    whole.writes(&first, "user", "Count the apples.");
    whole.answers_with(&first, "Three baskets of apples.", (1, 1));
    whole.reads(&whole.token(), &first, "agent", "Three baskets of apples.");

    let harness = whole.harness(&first);
    assert_eq!(
        goes_on(&[&first, "--handoff", "--say", "Now the pears."]),
        first,
        "it is asked for its handoff first"
    );
    let question = ask::prompt();
    let begins = question.lines().next().expect("a line of the question");
    whole.within("the session takes the question", || {
        whole.read(&first, begins)
    });
    whole.writes(&first, "user", &question);
    // Claude Code names the turn by an id of its own, and not by the one that Hive gave its prompt.
    let id = "a7c2f1de-0b34-4c55-8d16-000000000002";
    let turn = |more: Value| {
        let mut turn = json!({ "prompt_id": id });
        let keys = turn.as_object_mut().expect("the input of a hook");
        keys.extend(more.as_object().cloned().into_iter().flatten());
        turn
    };
    whole.hooks(&first, SUBMITTED, 2, turn(json!({ "prompt": question })));
    let handoff: String = (Section::ALL.iter())
        .map(|section| {
            format!(
                "## {}\nThe orchard, {}.\n\n",
                section.heading(),
                section.heading()
            )
        })
        .collect();
    whole.writes(&first, "assistant", &handoff);
    whole.scripts([says(), says()].concat());
    whole.hooks(&first, STOPPED, 2, turn(ended()));
    let now = |before: &str| {
        let mut next = None;
        whole.within("the next session starts", || {
            let view = whole.asked(&format!(
                "/v1/agents/{}",
                agent.as_str().unwrap_or_default()
            ));
            let current = view.and_then(|view| view["item"]["current"].as_str().map(str::to_owned));
            next = current.filter(|current| current != before);
            next.as_deref()
                .is_some_and(|next| whole.folder(next).is_some())
        });
        next.expect("a session")
    };
    let second = now(&first);
    whole.takes(&second, "The orchard, Goal.", 1);
    left(&first, harness);
    assert!(
        whole.read(&second, "Now the pears."),
        "it reads what the person said"
    );
    whole.writes(&second, "user", &whole.brief(&second));
    whole.answers_with(&second, "Seven pears.", (1, 1));
    whole.reads(&whole.token(), &second, "agent", "Seven pears.");

    let harness = whole.harness(&second);
    whole.scripts(says());
    let third = goes_on(&[&second, "--pack"]);
    whole.takes(&third, "Seven pears.", 1);
    left(&second, harness);
    whole.writes(&third, "user", &whole.brief(&third));
    whole.answers_with(&third, "Five plums.", (1, 1));
    whole.knows_its_size(&third);
    whole.ends(&third);

    // Its context is small, and it goes on in the next one all the same: its budget holds that one.
    whole.scripts(says());
    let agents = agent.as_str().expect("the id of the agent");
    let fourth = goes_on(&[agents, "--continue", "--say", "Go on."]);
    whole.takes(&fourth, "Five plums.", 1);
    assert!(
        whole.read(&fourth, "Go on."),
        "it reads what the person said"
    );
    assert_eq!(whole.count(&third, "session.resumed"), 0);

    whole.writes(&fourth, "user", &whole.brief(&fourth));
    whole.answers_with(&fourth, "Six figs.", (1, 1));
    whole.reads(&whole.token(), &fourth, "agent", "Six figs.");
    let harness = whole.harness(&fourth);
    orphan::kill(harness);
    whole.within("its end is known", || whole.state(&fourth) == "ended");
    whole.scripts(says());
    // It is refused for the moment in which Hive has not finished with the process that was killed.
    whole.within("the agent goes on", || {
        let asked = whole.hive(&["rotate", agents, "--pack", "--say", "Now the nuts."]);
        let said = String::from_utf8_lossy(&asked.stderr).into_owned();
        let waits = said.contains("has not finished with its last process");
        assert!(asked.status.success() || waits, "{said}");
        asked.status.success()
    });
    let fifth = now(&fourth);
    whole.takes(&fifth, "Six figs.", 1);
    assert!(
        whole.read(&fifth, "Now the nuts."),
        "it reads what the person said"
    );
    left(&fourth, harness);
    for session in [&first, &second, &third, &fourth, &fifth] {
        assert_eq!(agent_of(session), agent, "the agent stays the same");
        assert_eq!(whole.count(session, "session.launched"), 1);
    }
    assert_eq!(whole.harnesses(), 1, "one process runs for the agent");
}

/// A session that the person started in a terminal and that its harness says has ended goes on nowhere else by Hive, which
/// cannot say whether its process still runs: also by the word that it is closed.
#[test]
fn a_session_that_the_person_started_by_hand_is_not_carried_on() {
    const OWN: &str = "5b1f0e64-9a77-4c3e-8d42-71c6a2b0e9f3";
    let whole = Whole::that_rests("launched-whole-by-hand");
    let harness = HARNESS.parse().expect("the name of the harness");
    let own = ExternalId::from_reported(OWN).expect("an id");
    let session = SessionId::derived(&harness, None, &own).to_string();
    let hook = |point: &str, more: Value| {
        let mut input = json!({
            "session_id": OWN,
            "transcript_path": whole.root.folder().join("none.jsonl"),
            "cwd": whole.resolved(),
            "hook_event_name": point,
            "permission_mode": "default",
        });
        let keys = input.as_object_mut().expect("the input of a hook");
        keys.extend(more.as_object().cloned().into_iter().flatten());
        whole.runs(&whole.hook(), None, &input);
    };
    let refused = |words: &[&str]| {
        let ran = whole.hive(&[&["rotate", &session][..], words].concat());
        assert!(!ran.status.success(), "{words:?}");
        String::from_utf8_lossy(&ran.stderr).into_owned()
    };
    hook("SessionStart", json!({ "source": "startup" }));
    hook(
        SUBMITTED,
        json!({ "prompt": "Count the apples.", "prompt_id": "p-1" }),
    );
    hook(
        STOPPED,
        json!({ "stop_hook_active": false, "prompt_id": "p-1" }),
    );
    whole.within("the daemon knows the session", || {
        whole.asked(&format!("/v1/sessions/{session}")).is_some()
    });
    hook("SessionEnd", json!({ "reason": "prompt_input_exit" }));
    whole.within("its end is known", || whole.state(&session) == "ended");
    for words in [
        &["--pack"][..],
        &["--continue"],
        &["--continue", "--closed-elsewhere"],
    ] {
        let said = refused(words);
        assert!(
            said.contains("cannot say whether it still runs"),
            "{words:?}: {said}"
        );
    }
    assert_eq!(whole.kit.reached().len(), 0, "nothing was started");
    assert_eq!(whole.count(&session, "session.ended"), 1);
}
