//! The word of the person that a session is over (`hub/over.rs`), as the hub takes it: of which session, from whom, and
//! what comes of it for a launch.

use hive_api::contract::door::{Asked, admit};
use hive_api::server::Answer;
use hive_core::place::{Folder, Spelling, System};
use serde_json::json;

use super::super::Origin;
use super::super::over::{Ends, NotOver, Silents};
use super::super::testing::{Cutting, NOT_COMMITTED};
use super::confirmed::restarted;
use super::turned::Queue;
use super::*;
use crate::daemon::harness::Around;
use crate::daemon::holder::{Below, Told, Untold};
use crate::daemon::inbox::sender::Sender;
use crate::daemon::paths::OVER;
use crate::sanitizer::guards::HomeGuards;
use crate::sanitizer::tests::{HANDLE, guarding};

const RULES: &str = "the module doc of crates/hive/src/daemon/hub/over.rs";

const START: &str = r#","source":"startup""#;

/// A sender in a terminal that no session started.
const TERMINAL: Told = Told {
    whose: Whose::NoSession,
    below: Below::NoHarness,
};

/// What `asks` makes of `method` `path` with the credential `bearer`.
fn asked<T>(bearer: &str, (method, path): (&str, &str), asks: impl FnOnce(&Asked<'_>) -> T) -> T {
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", bearer)];
    asks(&Asked {
        method,
        path,
        headers: &headers,
    })
}

/// A session that fell silent more than a day ago holds up a launch for an hour after a start of the daemon, from the first
/// take of the spool on, and not for a day after each start. Its next hook takes its end back, and it holds up a launch
/// again: whoever really runs is heard.
#[test]
fn after_a_start_a_silent_session_holds_up_a_launch_for_an_hour_and_again_from_its_next_hook() {
    use crate::daemon::inbox::sender::{Commanded, Persons};
    const RULE: &str = "crates/hive/src/daemon/unseen.rs, After a start";
    const HOUR: u64 = 60 * 60_000;
    let in_the_way = |hubbed: &Hubbed| {
        let unheld = hubbed.hub.unheld(Persons::Command(Commanded::Launch));
        unheld.expect("a launch is about every session").len()
    };
    let ticks = |hubbed: &mut Hubbed| {
        if let Some(waiting) = hubbed.hub.lose_quiet() {
            hubbed.hub.lost_quiet(waiting.kept_now());
        }
    };
    for spool_is_taken in [false, true] {
        let (mut before, _) = hubbed(true, None);
        calls_by(&mut before, None);
        let later = ms(30 * HOUR);
        let (mut hubbed, clock) = restarted(&before, later, None, Arc::default());
        // One from before the start of the system holds up no launch, so the system of the case does not say when that was.
        hubbed.hub.watch_with(StartedAgo::of(None));
        if spool_is_taken {
            (hubbed.hub.spool_taken()).store(true, std::sync::atomic::Ordering::SeqCst);
        }
        ticks(&mut hubbed);
        clock.advance(ms(HOUR - 1));
        ticks(&mut hubbed);
        assert_eq!(in_the_way(&hubbed), 1, "within the hour: {RULE}");
        clock.advance(ms(1));
        ticks(&mut hubbed);
        let left = usize::from(!spool_is_taken);
        assert_eq!(in_the_way(&hubbed), left, "after the hour: {RULE}");

        let call = r#","tool_name":"Bash","tool_use_id":"toolu_09","tool_input":{}"#;
        post_by(&mut hubbed, 31 * HOUR, 9, "PreToolUse", call, None);
        assert_eq!(in_the_way(&hubbed), 1, "it went on: {RULE}");
        ticks(&mut hubbed);
        assert_eq!(in_the_way(&hubbed), 1, "and stands from there: {RULE}");
    }
}

/// Sends the word of `session` with the credential `bearer`, from the sender that the system `told` of, as the socket does.
fn sends(hubbed: &mut Hubbed, bearer: &str, told: Told, session: SessionId) -> Answer {
    let body = json!({ "session": session }).to_string();
    let sender = asked(bearer, ("POST", OVER), |asked| {
        let refused = hubbed
            .hub
            .not_the_persons(asked, body.as_bytes(), told.whose);
        assert_eq!(refused, None, "its sender is judged alone: {RULES}");
        hubbed.hub.sender(asked, told)
    });
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", bearer)];
    let request = Request {
        method: "POST",
        path: OVER,
        query: "",
        headers: &headers,
        body: body.as_bytes(),
    };
    hubbed.hub.handle_of(&request, &sender)
}

/// The person says it in a terminal.
pub(super) fn says(hubbed: &mut Hubbed, session: SessionId) -> (u16, String) {
    let token = hubbed.token.clone();
    read(&sends(hubbed, &token, TERMINAL, session))
}

fn read(answer: &Answer) -> (u16, String) {
    let words = String::from_utf8_lossy(&answer.body).into_owned();
    (answer.status, words)
}

/// The refusal of a launch of the person, or of a turn of steer on.
fn refused(hubbed: &Hubbed, path: &str) -> Option<String> {
    asked(&hubbed.token, ("POST", path), |asked| {
        let answer = hubbed.hub.not_the_persons(asked, b"", Whose::NoSession)?;
        Some(read(&answer).1)
    })
}

fn launch(hubbed: &Hubbed) -> Option<String> {
    refused(hubbed, "/v1/sessions")
}

/// The sessions of which the person may say it.
pub(super) fn listed(hubbed: &mut Hubbed) -> Silents {
    let token = hubbed.token.clone();
    let answer = hubbed.ask("GET", OVER, &token, &[], b"");
    assert_eq!(answer.status, 200, "{:?}", read(&answer));
    serde_json::from_slice(&answer.body).expect("a list")
}

fn session_of(event: &Value) -> SessionId {
    serde_json::from_value(event["session"].clone()).expect("a session")
}

/// A session without a process that asks for a permission, half an hour ago.
fn silent() -> (Hubbed, Arc<SimulatedClock>, SessionId) {
    let (mut hubbed, clock) = hubbed(true, None);
    asks(&mut hubbed);
    clock.advance(ms(1_800_000));
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    (hubbed, clock, session)
}

/// It is in the way of a launch and of steer until the person says that it is over. The log says who said it, in the run and
/// under the agent of the session, at its last sign of life, and what it asked asks nobody any more. A hook of that time changes
/// nothing. One of after it shows that the session goes on, also where the clock says that it was fired before the word: then the
/// session is in the way again, and the person can say it again.
#[test]
fn the_person_says_that_a_session_is_over_and_nothing_waits_for_it_any_more() {
    let (mut hubbed, clock, session) = silent();
    for path in ["/v1/sessions", crate::daemon::paths::STEER_ON] {
        let words = refused(&hubbed, path).expect("the premise: it is in the way");
        let shop = as_the_system_spells("/work/shop");
        let says = format!(
            "The session {session} in {} is silent for 29m: where it is over, say so in a terminal with hive steer over {session}.",
            shop.as_str()
        );
        let problem: Value = serde_json::from_str(&words).expect("a problem");
        let message = problem["message"].as_str().expect("its words");
        assert!(message.contains(&says), "{says}: {message}");
    }
    let item = of_kind(&hubbed, "needs_you.raised")[0]["data"]["id"].clone();
    let item: NeedsYouId = serde_json::from_value(item).expect("the item");
    let started = of_kind(&hubbed, "session.started")[0].clone();
    let list = listed(&mut hubbed);
    let [one] = list.sessions.as_slice() else {
        panic!("one session: {list:?}");
    };
    assert_eq!((one.session, list.now), (session, clock.now()), "{RULES}");
    let shop = as_the_system_spells("/work/shop");
    assert_eq!(one.folder.as_deref(), Some(shop.as_str()), "{RULES}");
    let run = started["run"].clone();
    let opened = of_kind(&hubbed, "run.started");
    let opened = opened.iter().find(|event| event["run"] == run);
    let project = &opened.expect("its run")["data"]["project"];
    assert_eq!(&json!(one.project), project, "{RULES}");
    assert!(one.last < at(1_000), "its last sign of life: {one:?}");

    let (status, body) = says(&mut hubbed, session);
    assert_eq!(status, 200, "{RULES}: {body}");
    let ends: Ends = serde_json::from_str(&body).expect("the answer");
    let written = of_kind(&hubbed, "session.ended");
    let [end] = written.as_slice() else {
        panic!("one end: {written:?}");
    };
    let person = hubbed.hub.installation.person;
    assert_eq!(end["id"], json!(ends.event), "{RULES}");
    assert_eq!(ends.session, session, "{RULES}");
    assert_eq!(end["at"], json!(one.last), "{RULES}");
    assert_eq!(end["actor"], json!(Actor::Person { person }), "{RULES}");
    assert_eq!(end["data"]["cause"], json!({"kind": "stopped"}), "{RULES}");
    for of in ["run", "agent", "session", "node"] {
        assert_eq!(end[of], started[of], "{of}: {RULES}");
    }
    assert_eq!(launch(&hubbed), None, "{RULES}");
    assert!(
        matches!(stands(&hubbed, item), State::Withdrawn { .. }),
        "{RULES}"
    );
    assert_eq!(listed(&mut hubbed).sessions, [], "{RULES}");

    let last = one.last.unix_millis() - at(0).unix_millis();
    let last = u64::try_from(last).expect("a time after the first");
    post(&mut hubbed, last, 21, "PreToolUse", &calls("before"));
    assert_eq!(launch(&hubbed), None, "a hook of that time: {RULES}");
    for (n, hook) in [(22, 1_799_991), (23, 1_860_000)] {
        assert_eq!(listed(&mut hubbed).sessions, [], "{RULES}");
        post(
            &mut hubbed,
            hook,
            n,
            "PreToolUse",
            &calls(&format!("after-{n}")),
        );
        let words = launch(&hubbed).unwrap_or_else(|| panic!("{hook}: it goes on"));
        assert!(words.contains(&session.to_string()), "{hook}: {words}");
        assert_eq!(listed(&mut hubbed).sessions.len(), 1, "{hook}: {RULES}");
        assert_eq!(says(&mut hubbed, session).0, 200, "{hook}: {RULES}");
        assert_eq!(launch(&hubbed), None, "{hook}: {RULES}");
    }
}

/// The hours in which nobody heard of the session are no time of it: its end stands at its last sign of life, in the log and on
/// the page of the sessions, and the id of the event says when the person said it.
#[test]
fn the_silence_before_the_word_is_no_time_of_the_session() {
    let (mut hubbed, clock) = hubbed(true, None);
    post(&mut hubbed, 0, 1, "SessionStart", START);
    post(&mut hubbed, 20, 2, "PreToolUse", &calls("one"));
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    clock.advance(ms(3 * 3_600_000));
    assert_eq!(says(&mut hubbed, session).0, 200, "{RULES}");
    let end = &of_kind(&hubbed, "session.ended")[0];
    assert_eq!(end["at"], json!(at(20)), "{RULES}");
    let id: EventId = serde_json::from_value(end["id"].clone()).expect("an id");
    assert_eq!(id.made_at(), Some(clock.now()), "{RULES}");
    let token = hubbed.token.clone();
    let page = read(&hubbed.ask("GET", "/v1/sessions", &token, &[], b"")).1;
    let page: Value = serde_json::from_str(&page).expect("a page");
    let shown = &page["items"][0]["session"];
    assert_eq!(shown["end"]["at"], json!(at(20)), "{page}");
}

/// A hook of the harness with this whole input, `after` milliseconds behind the first.
fn hook(hubbed: &mut Hubbed, after: u64, seed: &str, input: &Value) {
    let (token, stamp) = (hubbed.token.clone(), seed.repeat(16));
    let stamp = format!("{}.{stamp}", T0 + after);
    let headers = [(STAMP, stamp.as_str())];
    let input = input.to_string();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &headers,
        input.as_bytes(),
    );
    assert_eq!(answer.status, 200, "{:?}", read(&answer));
}

/// The input of the call `call` of a tool.
fn calls(call: &str) -> String {
    format!(
        r#","tool_name":"Bash","tool_use_id":"{call}","tool_input":{{"command":"ls","description":"Look"}}"#
    )
}

/// The list names a folder with the handle of a value that came into the vault since the log took the name, and names none while
/// the vault cannot be asked.
#[test]
fn the_list_names_a_folder_with_no_value_of_the_vault() {
    const VALUE: &str = "planted-as-a-folder-01";
    let (mut hubbed, _) = hubbed(true, None);
    let folder = as_the_system_spells(&format!("/work/{VALUE}/shop"));
    let folder = folder.as_str();
    let input = json!({
        "hook_event_name": "SessionStart", "session_id": "s1", "cwd": folder, "source": "startup",
    });
    hook(&mut hubbed, 0, "01", &input);
    let named = |hubbed: &mut Hubbed| listed(hubbed).sessions[0].folder.clone();
    assert_eq!(named(&mut hubbed).as_deref(), Some(folder));
    let (sanitizer, told, _) = guarding();
    let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
    hubbed.hub.guarded_by(sanitizer.clone(), guards);
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    let words = named(&mut hubbed).expect("a name");
    assert_eq!(
        words,
        folder.replace(VALUE, &format!("[{HANDLE}]")),
        "{RULES}"
    );
    told.closes(Some("the key is out of reach"));
    told.guards(&[(HANDLE, VALUE), ("vault:acme/other", "another planted 02")]);
    sanitizer.ready();
    assert_eq!(named(&mut hubbed), None, "{RULES}");
}

/// The folder `text` as the log names it on this system.
fn as_the_system_spells(text: &str) -> Folder {
    let folder = Folder::new(text).expect("a folder");
    let spelled = Spelling::of(System::here(), &folder).folder();
    spelled.expect("its spelling here")
}

/// The list begins with the session that is silent for the longest time, whichever began first.
#[test]
fn the_longest_silent_session_comes_first() {
    let (mut hubbed, _) = hubbed(true, None);
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", START, None);
    post_of("s2", &mut hubbed, 10, 2, "SessionStart", START, None);
    let ids: Vec<SessionId> = (of_kind(&hubbed, "session.started").iter())
        .map(session_of)
        .collect();
    let shown = |hubbed: &mut Hubbed| -> Vec<SessionId> {
        let list = listed(hubbed).sessions;
        list.into_iter().map(|one| one.session).collect()
    };
    assert_eq!(shown(&mut hubbed), [ids[0], ids[1]], "{RULES}");
    post_of(
        "s1",
        &mut hubbed,
        20,
        3,
        "PreToolUse",
        &calls("later"),
        None,
    );
    assert_eq!(shown(&mut hubbed), [ids[1], ids[0]], "{RULES}");
}

/// Where the clock of the harness runs ahead, the last sign of life lies after the word. The end has that time then, so that
/// it stands.
#[test]
fn the_end_is_not_before_the_last_sign_of_life() {
    let (mut hubbed, clock) = hubbed(true, None);
    post(&mut hubbed, 60_000, 1, "SessionStart", START);
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    assert!(clock.now() < at(60_000), "the premise");
    assert_eq!(says(&mut hubbed, session).0, 200, "{RULES}");
    assert_eq!(
        of_kind(&hubbed, "session.ended")[0]["at"],
        json!(at(60_000))
    );
    assert_eq!(launch(&hubbed), None, "{RULES}");
}

/// Of a session that Hive launched, of one whose process it knows, of one that ended and of one that the log does not hold
/// the word is not taken, and nothing is written. The list has none of them.
#[test]
fn of_no_other_session_is_the_word_taken() {
    let not = |hubbed: &mut Hubbed, session: SessionId, not: NotOver, says_so: &str| {
        let before = hubbed.texts();
        let (status, words) = says(hubbed, session);
        let expects = if not == NotOver::Nowhere { 404 } else { 422 };
        assert_eq!(status, expects, "{not:?}: {RULES}: {words}");
        for part in [says_so, &session.to_string()] {
            assert!(words.contains(part), "{not:?}: {part}: {words}");
        }
        assert_eq!(hubbed.texts(), before, "{not:?}: {RULES}");
        assert_eq!(listed(hubbed).sessions, [], "{not:?}: {RULES}");
        words
    };
    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed
        .hub
        .watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
    let unheard = SessionId::new(at(0), [3; RANDOM_BYTES]);
    not(&mut hubbed, unheard, NotOver::Nowhere, "holds no session");
    post_by(&mut hubbed, 0, 1, "SessionStart", START, Some("41"));
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    not(
        &mut hubbed,
        session,
        NotOver::Runs(Some(41)),
        "the process 41",
    );
    // Its process is gone, and the ticks see to it.
    harness.0.store(true, Ordering::SeqCst);
    assert!(launch(&hubbed).is_some(), "the premise: it is in the way");
    not(
        &mut hubbed,
        session,
        NotOver::Runs(Some(41)),
        "within about two minutes",
    );
    post(&mut hubbed, 10, 2, "SessionEnd", r#","reason":"other""#);
    not(&mut hubbed, session, NotOver::Ended, "ended already");

    let (mut by_hand, _, _) = silent();
    let started = of_kind(&by_hand, "session.started")[0].clone();
    let mut texts = by_hand.texts();
    assert_eq!(listed(&mut by_hand).sessions.len(), 1, "the premise");
    texts.push(launch_of(&started, at(0)));
    let (mut hubbed, _) = hubbed_over(texts);
    let session = session_of(&started);
    not(&mut hubbed, session, NotOver::Launched, "hive steer stop");
    // It ended, and somebody took it up again in a harness that names no process. Its end there is the way that the words name.
    post(&mut hubbed, 100, 40, "SessionEnd", r#","reason":"other""#);
    assert_eq!(launch(&hubbed), None, "the premise");
    post(
        &mut hubbed,
        200,
        41,
        "SessionStart",
        r#","source":"resume""#,
    );
    assert!(launch(&hubbed).is_some(), "the premise: it is in the way");
    let by_hand = "taken up again by hand since, end it there";
    not(&mut hubbed, session, NotOver::Launched, by_hand);
    // A harness that took no prompt since names none.
    let input = json!({
        "hook_event_name": "SessionEnd", "session_id": "s1", "cwd": "/work/shop", "reason": "other",
    });
    hook(&mut hubbed, 300, "42", &input);
    assert_eq!(launch(&hubbed), None, "{RULES}");
}

/// Until a tick took in what the harness keeps of its processes, the list says that the daemon still learns which sessions run, on
/// Windows, where those records tell of a process. The session stands in it all the same, and the word is taken of it.
#[test]
fn the_list_says_that_the_daemon_still_learns_which_sessions_run() {
    for looks in [false, true] {
        let (mut hubbed, _, session) = silent();
        hubbed.hub.importing("claude-code", true);
        if looks {
            let now = hubbed.hub.clock.now();
            hubbed.hub.looked(crate::daemon::quiet::Look {
                harness: "claude-code".to_owned(),
                grown: std::collections::BTreeSet::new(),
                found: std::collections::BTreeSet::new(),
                left: std::collections::BTreeSet::new(),
                began: now,
                ended: now,
                whole: true,
                is_cut: false,
                records: hive_claude::sessions::Read::default(),
            });
            if let Some(waiting) = hubbed.hub.lose_gone() {
                hubbed.hub.lost(waiting.kept_now());
            }
        }
        let list = listed(&mut hubbed);
        assert_eq!(list.learns, !looks && cfg!(windows), "{looks}: {RULES}");
        assert_eq!(list.sessions.len(), 1, "{looks}: {RULES}");
        assert_eq!(says(&mut hubbed, session).0, 200, "{looks}: {RULES}");
    }
}

/// Behind a start of the daemon the file of the home names the process of a session. While that runs, the word is not taken. Where
/// it is gone by the next start, nobody knows whether the session goes on, and the person may say it.
#[test]
fn of_a_session_that_the_home_holds_under_a_process_the_word_is_not_taken() {
    let home = Home::new("over-by-the-file").expect("a home of the test");
    let (mut hubbed, clock) = hubbed(true, None);
    let runs = Seen::Runs(Process { id: 41, made: 1 });
    let system = Arc::new(SystemSays(std::sync::Mutex::new(runs), Shown::Open));
    starts_again(&hubbed, &home, &system, &clock);
    asks_by(&mut hubbed, Some("41"));
    starts_again(&hubbed, &home, &system, &clock);
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    assert!(!hubbed.hub.watched().knows(session), "the premise");
    let (status, words) = says(&mut hubbed, session);
    assert_eq!(status, 422, "{RULES}: {words}");
    assert!(words.contains("the process 41"), "{words}");
    assert_eq!(listed(&mut hubbed).sessions, [], "{RULES}");
    system.now(Seen::Gone);
    starts_again(&hubbed, &home, &system, &clock);
    assert!(launch(&hubbed).is_some(), "the premise: it is in the way");
    assert_eq!(listed(&mut hubbed).sessions.len(), 1, "{RULES}");
    assert_eq!(says(&mut hubbed, session).0, 200, "{RULES}");
    assert_eq!(launch(&hubbed), None, "{RULES}");
}

/// A session is taken up again by a start that names no process, while the one that ran it before runs. The harness of now may
/// be that one, so the word is not taken until it is gone.
#[test]
fn of_a_session_whose_process_of_before_runs_the_word_is_not_taken() {
    let home = Home::new("over-taken-up").expect("a home of the test");
    let (mut hubbed, clock) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    starts_again(&hubbed, &home, &harness, &clock);
    post_by(&mut hubbed, 0, 1, "SessionStart", START, Some("41"));
    post(&mut hubbed, 10, 2, "SessionEnd", r#","reason":"other""#);
    post(&mut hubbed, 20, 3, "SessionStart", r#","source":"resume""#);
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    assert!(launch(&hubbed).is_some(), "the premise: it is in the way");
    let (status, words) = says(&mut hubbed, session);
    assert_eq!(status, 422, "{RULES}: {words}");
    assert!(words.contains("the process 41"), "{words}");
    assert_eq!(listed(&mut hubbed).sessions, [], "{RULES}");
    harness.0.store(true, Ordering::SeqCst);
    assert_eq!(listed(&mut hubbed).sessions.len(), 1, "{RULES}");
    assert_eq!(says(&mut hubbed, session).0, 200, "{RULES}");
}

/// The session that the word is about may be the one that sends it, and nobody knows its process. So the word is the person's
/// only where no harness stands above its sender, of a session that Hive knows or of none, and where the system says so. The
/// sessions that nobody knows are not in the way of it, or nobody could say it of them.
#[test]
fn nobody_but_the_person_says_it() {
    let (mut hubbed, _, session) = silent();
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    post_of("s2", &mut hubbed, 20, 9, "SessionStart", START, Some("41"));
    let other = session_of(&of_kind(&hubbed, "session.started")[1]);
    let before = hubbed.texts();
    let told = |whose, below| Told { whose, below };
    let none = Below::NoHarness;
    let token = hubbed.token.clone();
    for (told, part) in [
        (told(Whose::Session(other, 41), none), other.to_string()),
        (
            told(Whose::NoSession, Below::Harness(9)),
            "the process 9".into(),
        ),
        (
            told(Whose::Unplaced(Untold::Gone, Around::Names(9)), none),
            "the process 9".into(),
        ),
        // A program that hides stands below a harness, and what it hides may be the sender.
        (
            told(Whose::Untold(Untold::Hidden), Below::Harness(9)),
            "the process 9".into(),
        ),
        (
            told(Whose::Untold(Untold::Hidden), Below::Unshown),
            "cannot tell".into(),
        ),
        (told(Whose::NoSession, Below::Unshown), "cannot tell".into()),
        (
            told(Whose::Untold(Untold::Gone), none),
            "cannot tell".into(),
        ),
        (
            told(Whose::Untold(Untold::Ended), none),
            "cannot tell".into(),
        ),
        (
            told(Whose::Untold(Untold::Bare), none),
            "cannot tell".into(),
        ),
        (
            told(Whose::Untold(Untold::Hidden), none),
            "cannot tell".into(),
        ),
        (
            told(Whose::Untold(Untold::AnotherUsers), none),
            "cannot tell".into(),
        ),
    ] {
        let (status, words) = read(&sends(&mut hubbed, &token, told, session));
        assert_eq!(status, 422, "{told:?}: {RULES}: {words}");
        for part in [
            "Only the person says",
            part.as_str(),
            "in a terminal that no session",
        ] {
            assert!(words.contains(part), "{told:?}: {part}: {words}");
        }
        assert!(!words.contains("web UI"), "no page says it: {words}");
    }
    // Nobody asked who sent it, as where it did not come over the socket.
    let body = json!({ "session": session }).to_string();
    let (status, words) = read(&hubbed.ask("POST", OVER, &token, &[], body.as_bytes()));
    assert_eq!(status, 422, "{RULES}: {words}");
    assert_eq!(hubbed.texts(), before, "nothing is written: {RULES}");
    // A terminal whose starter ended is the person's.
    let silent = told(Whose::Unplaced(Untold::Gone, Around::Silent), none);
    let answer = sends(&mut hubbed, &token, silent, session);
    assert_eq!(read(&answer).0, 200, "{RULES}: {answer:?}");
}

/// A session that Hive launched does not say it of another either, whether it sent a hook yet or not: the system is asked
/// against its harness and its keeper, as for a launch.
#[test]
fn a_launched_session_does_not_say_it_of_another() {
    let home = Home::new("over-by-a-launched").expect("a home");
    let (mut hubbed, holds) = super::launched::over(&home);
    asks(&mut hubbed);
    let session = session_of(&of_kind(&hubbed, "session.started")[0]);
    let launched = SessionId::new(at(0), [3; RANDOM_BYTES]);
    let ids = super::launched::held(&home, &holds, launched);
    let against = asked(&hubbed.token, ("POST", OVER), |asked| {
        hubbed.hub.asks_whose(asked, b"")
    });
    let against = against.expect("the system is asked");
    let before = hubbed.texts();
    let token = hubbed.token.clone();
    for id in ids {
        let held = (launched, Held::Under(Process { id, made: 1 }));
        assert!(against.contains(&held), "{id}: {RULES}: {against:?}");
        let told = Told {
            whose: Whose::Session(launched, id),
            below: Below::NoHarness,
        };
        let (status, words) = read(&sends(&mut hubbed, &token, told, session));
        assert_eq!(status, 422, "{id}: {RULES}: {words}");
        assert!(words.contains(&launched.to_string()), "{words}");
    }
    assert_eq!(hubbed.texts(), before, "nothing is written: {RULES}");
}

/// What the system does not show may be that of a session with more rights than the daemon while one runs.
#[test]
fn a_session_with_more_rights_does_not_say_it() {
    let (mut hubbed, _, session) = silent();
    let harness = Arc::new(WithMoreRights(Harness(AtomicBool::new(false))));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    post_of("s2", &mut hubbed, 20, 9, "SessionStart", START, Some("41"));
    let token = hubbed.token.clone();
    let unread = Told {
        whose: Whose::Unplaced(Untold::Gone, Around::Unread),
        below: Below::NoHarness,
    };
    let (status, words) = read(&sends(&mut hubbed, &token, unread, session));
    assert_eq!(status, 422, "{RULES}: {words}");
    assert!(words.contains("41 with more rights"), "{words}");
}

/// The socket asks who sent it for the token alone, against every harness that is known, and after every hook that the spool
/// holds, with steer on and off. The list is anybody's who holds the token. A page gets neither.
#[test]
fn the_word_takes_the_token_alone_and_asks_who_sent_it() {
    for steer in [false, true] {
        let (mut hubbed, _) = hubbed(steer, None);
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        for (bearer, method, asks) in [
            (&token, "POST", true),
            (&page, "POST", false),
            (&token, "GET", false),
        ] {
            let hub = &hubbed.hub;
            asked(bearer, (method, OVER), |asked| {
                let passed = admit(hub.door(), asked).expect("the door passes it");
                let case = format!("{method}, steer {steer}: {RULES}");
                assert_eq!(hub.asks_whose(asked, b"").is_some(), asks, "{case}");
                if bearer == &token {
                    assert_eq!(hub.asks_for_a_name(asked), asks, "{case}");
                    assert_eq!(hub.comes_after_the_spool(&passed), asks, "{case}");
                    assert!(!hub.for_the_person(&passed), "{case}");
                }
            });
        }
        for method in ["GET", "POST"] {
            let body = json!({ "session": SessionId::new(at(0), [3; RANDOM_BYTES]) });
            let body = if method == "GET" {
                String::new()
            } else {
                body.to_string()
            };
            let answer = hubbed.ask(method, OVER, &page, &[], body.as_bytes());
            assert_eq!(answer.status, 403, "{method}: {RULES}");
        }
    }
}

/// The form of the request, in the order of a route.
#[test]
fn the_word_names_one_session_and_nothing_else() {
    let (mut hubbed, _, session) = silent();
    let token = hubbed.token.clone();
    let whole = json!({ "session": session }).to_string();
    let more = json!({ "session": session, "because": "it is" }).to_string();
    for (method, target, body, status) in [
        ("DELETE", OVER.to_owned(), "", 405),
        ("POST", format!("{OVER}?all=1"), whole.as_str(), 400),
        ("GET", format!("{OVER}?all=1"), "", 400),
        ("GET", OVER.to_owned(), whole.as_str(), 400),
        ("POST", OVER.to_owned(), "", 400),
        ("POST", OVER.to_owned(), "{}", 400),
        ("POST", OVER.to_owned(), more.as_str(), 400),
    ] {
        let answer = hubbed.ask(method, &target, &token, &[], body.as_bytes());
        assert_eq!(answer.status, status, "{method} {target} {body}: {RULES}");
        if status == 405 {
            let allow = (answer.headers.iter()).find(|(name, _)| *name == "Allow");
            assert_eq!(
                allow.map(|(_, methods)| methods.as_str()),
                Some("GET, POST")
            );
        }
    }
    assert_eq!(of_kind(&hubbed, "session.ended"), [] as [Value; 0]);
}

/// The word waits for the writer, and a hook that names the process of the session comes meanwhile. The job judges by what
/// stands then, and writes nothing.
#[test]
fn a_process_that_is_named_before_the_job_keeps_the_session() {
    let (mut hubbed, _, session) = silent();
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let queue = Queue::under(&mut hubbed);
    let request_body = json!({ "session": session }).to_string();
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let request = Request {
        method: "POST",
        path: OVER,
        query: "",
        headers: &headers,
        body: request_body.as_bytes(),
    };
    let since = hubbed.hub.since_now();
    let origin = Origin::Posted(since, None, None, None, &Sender::Person);
    let served = hubbed.hub.serve_from(&request, origin, None);
    let Served::Waits(waiting) = served else {
        panic!("it waits for the writer");
    };
    let watched = hubbed.hub.watched().may_run(session);
    assert_eq!(watched, None, "the premise: {RULES}");
    hubbed.hub.watched().watch(&[session], 41, at(30));
    queue.run();
    let answer = hubbed.hub.answer_kept(waiting.kept_now());
    let (status, words) = read(&answer);
    assert_eq!(status, 422, "{RULES}: {words}");
    assert!(words.contains("the process 41"), "{words}");
    queue.holds_no_more();
}

/// Where the log does not keep it, the person is told, and says it again.
#[test]
fn a_word_that_is_not_kept_leaves_the_session() {
    let (mut hubbed, _, session) = silent();
    let handed = hubbed.hub.hand_over(|store| {
        let cut = Arc::new(core::sync::atomic::AtomicU8::new(NOT_COMMITTED));
        let store = Arc::new(Mutex::new(store));
        Ok((Cutting { store, cut }, ()))
    });
    handed.expect("the keeper of the test takes the store");
    let (status, words) = says(&mut hubbed, session);
    assert!(status >= 500, "{status}: {words}");
    assert!(launch(&hubbed).is_some(), "{RULES}");
    assert_eq!(says(&mut hubbed, session).0, 200, "{RULES}");
    assert_eq!(launch(&hubbed), None, "{RULES}");
}
