//! The inbox in the hub (`inbox.rs`): a request for a permission raises one item in the job of
//! its hook, the end of its turn or of its session withdraws it in the job of the end, an item
//! past its deadline expires on the tick at its deadline, once, also after a start again, and the
//! setting off raises nothing and lets nothing fall due. Without a sanitizer, no byte of the words
//! of an item reaches the store.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hive_adapter::Adapter;
use hive_claude::adapter::ClaudeCode;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::RANDOM_BYTES;
use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
use hive_core::time::{Duration, Timestamp};
use hive_store::blobs::clean::Clean;
use hive_store::contract::{Blobs, Sanitizer};
use serde_json::Value;

use super::asked::{Launched, WITHIN, one_rule};
use super::closer::Closer;
use super::testing::{Hubbed, hub_with};
use super::{Given, Hub};
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::harness::Role;
use crate::daemon::inbox::refused::Settled;
use crate::daemon::inbox::{WITHHELD, asked};
use crate::daemon::sources::{Process, Seen, Shown};
use crate::daemon::stamp::STAMP;
use crate::daemon::watch::{HARNESS_PROCESS, Processes};
use hive_orch::inbox::source::{PERMISSION_OPTIONS, Question};
use hive_rules::contract::Point;
use hive_rules::list::defined::Act;
use hive_testkit::runner::home::Home;

/// The time of the start of a case, in milliseconds since the epoch: the clock of `hub_with`.
const T0: u64 = 1_893_484_800_000;

/// A hub of the adapter that closes, with the setting steer as `on`, the sanitizer `sanitizer`,
/// and the clock that the case moves.
fn hubbed(on: bool, sanitizer: Option<Arc<dyn Sanitizer>>) -> (Hubbed, Arc<SimulatedClock>) {
    hubbed_of(Arc::new(Closer::new()), on, sanitizer)
}

/// A hub as [`hubbed`] makes one, of the adapter `adapter`.
fn hubbed_of(
    adapter: Arc<dyn Adapter>,
    on: bool,
    sanitizer: Option<Arc<dyn Sanitizer>>,
) -> (Hubbed, Arc<SimulatedClock>) {
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    let moved = Arc::clone(&clock);
    let hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![adapter];
        parts.clock = moved;
        parts.door.steer = on;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                sanitizer,
                ..Given::default()
            },
        )
    });
    (hubbed, clock)
}

/// Posts the hook `point` of the session `s1`, with `more` in its input, stamped `ms` after the
/// start of the case with the seed `seed`.
fn post(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str) {
    post_by(hubbed, ms, seed, point, more, None);
}

/// Posts the hook as [`post`] does, naming the process of its harness `process` where given.
fn post_by(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str, process: Option<&str>) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
    );
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let token = hubbed.token.clone();
    let mut headers = vec![(STAMP, stamp.as_str())];
    headers.extend(process.map(|id| (HARNESS_PROCESS, id)));
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &headers,
        input.as_bytes(),
    );
    assert_eq!(answer.status, 200, "{input}");
}

/// The start of the session, and a call of `Bash` whose permission it asks.
fn asks(hubbed: &mut Hubbed) {
    asks_by(hubbed, None);
}

/// The hooks of [`asks`], each naming the process of its harness `process` where given.
fn asks_by(hubbed: &mut Hubbed, process: Option<&str>) {
    let mut post = |ms, seed, point, more| post_by(hubbed, ms, seed, point, more, process);
    post(0, 1, "SessionStart", r#","source":"startup""#);
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
    post(10, 2, "PreToolUse", call);
    post(
        20,
        3,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
}

/// The processes of a hub for the tests of the socket: this process as the system names it, as one
/// that runs the program of a harness. Every other one runs such a program too until the case says
/// that it is gone, or, where the case gives none of this, is and runs what the system says.
struct OnASocket(Option<Harness>);

impl OnASocket {
    fn where_the_others_are(gone: bool) -> Arc<dyn Processes> {
        Arc::new(Self(Some(Harness(AtomicBool::new(gone)))))
    }
}

impl Processes for OnASocket {
    fn process(&self, id: u32) -> Seen {
        match &self.0 {
            Some(others) if id != std::process::id() => others.process(id),
            _ => crate::daemon::sources::seen(id),
        }
    }

    fn role(&self, process: Process) -> Role {
        match &self.0 {
            Some(others) => others.role(process),
            None if process.id == std::process::id() => Role::Harness,
            None => crate::daemon::harness::of_the_system(process),
        }
    }

    fn shown(&self, process: Process) -> Shown {
        match &self.0 {
            Some(others) => others.shown(process),
            None => crate::daemon::sources::shown(process),
        }
    }
}

/// A hub with the setting on where a session asked for a permission, for the tests of the socket:
/// its hooks name the process `process` where given, which the system says is gone where `gone`.
/// With it the item. Where the session `ended`, the hub took its end as well.
pub(crate) fn asked_on_a_socket(
    process: Option<&str>,
    gone: bool,
    ended: bool,
) -> (Hubbed, NeedsYouId) {
    asked_among(OnASocket::where_the_others_are(gone), process, ended)
}

/// What [`asked_on_a_socket`] gives, where `processes` run on the node.
fn asked_among(
    processes: Arc<dyn Processes>,
    process: Option<&str>,
    ended: bool,
) -> (Hubbed, NeedsYouId) {
    let (mut hubbed, _) = hubbed(true, None);
    hubbed.hub.watch_with(processes);
    asks_by(&mut hubbed, process);
    let raised = of_kind(&hubbed, "needs_you.raised");
    let item = serde_json::from_value(raised[0]["data"]["id"].clone()).expect("the id of an item");
    if ended {
        post_by(
            &mut hubbed,
            30,
            4,
            "SessionEnd",
            r#","reason":"other""#,
            process,
        );
    }
    (hubbed, item)
}

/// What [`asked_on_a_socket`] gives in the home `home`, where every process but this one is and runs
/// what the system says, so that a record of a keeper is held against the system. With it the
/// session that asked.
pub(crate) fn asked_in_a_home(
    process: Option<&str>,
    home: &std::path::Path,
) -> (Hubbed, hive_core::id::SessionId, NeedsYouId) {
    let (mut hubbed, item) = asked_among(Arc::new(OnASocket(None)), process, false);
    hubbed.hub.home = Some(home.to_path_buf());
    let raised = of_kind(&hubbed, "needs_you.raised");
    let session = serde_json::from_value(raised[0]["session"].clone());
    (hubbed, session.expect("the session that asked"), item)
}

/// A hub with the setting off, where the hooks of a session name the process `process`, for the
/// tests of the socket.
pub(crate) fn off_on_a_socket(process: &str) -> Hubbed {
    let (mut hubbed, _) = hubbed(false, None);
    hubbed
        .hub
        .watch_with(OnASocket::where_the_others_are(false));
    asks_by(&mut hubbed, Some(process));
    hubbed
}

/// The events of the log of the kind `kind`, as JSON.
fn of_kind(hubbed: &Hubbed, kind: &str) -> Vec<Value> {
    hubbed
        .texts()
        .iter()
        .map(|text| serde_json::from_str::<Value>(text).expect("an event reads"))
        .filter(|event| event["kind"] == kind)
        .collect()
}

/// The references of the bodies of a raised item: its question, and the text and what follows of
/// each option.
fn references(raised: &Value) -> Vec<BodyRef> {
    let data = &raised["data"];
    let mut texts = vec![data["question"].clone()];
    for option in data["options"].as_array().expect("options") {
        texts.push(option["text"].clone());
        texts.push(option["then"].clone());
    }
    texts
        .into_iter()
        .map(|text| serde_json::from_value(text).expect("a reference"))
        .collect()
}

/// The words of the item that the case raises: its question and its options.
fn words() -> Vec<String> {
    let question = asked(&Question::Permission {
        tool: hive_core::id::ExternalId::try_from("Bash".to_owned()).expect("a tool"),
        asked: None,
    });
    let mut words = vec![question];
    for (text, then) in PERMISSION_OPTIONS {
        words.push(text.to_owned());
        words.push(then.to_owned());
    }
    words
}

#[test]
fn a_request_raises_one_item_and_without_a_sanitizer_no_byte_of_its_words_is_stored() {
    let (mut held, _) = hubbed(true, None);
    asks(&mut held);
    let raised = of_kind(&held, "needs_you.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    let requested = of_kind(&held, "permission.requested");
    assert_eq!(
        raised[0]["data"]["kind"]["request"], requested[0]["id"],
        "the item is about the request"
    );
    let withheld = references(&raised[0]);
    assert_eq!(withheld.len(), 5);
    for body in &withheld {
        assert!(
            body.as_str().starts_with(&format!("{WITHHELD}:")),
            "{body:?} names no content"
        );
    }
    // No text of the log holds the words, nor a part of them that a harness did not give.
    for text in held.texts() {
        for word in ["asks for the permission", "The call runs", "is told so"] {
            assert!(!text.contains(word), "{text}");
        }
    }
    // The same case with a sanitizer that passes the words stores them, under references that the
    // store without one does not know.
    let (mut passed, _) = hubbed(true, Some(Arc::new(Clean)));
    asks(&mut passed);
    let raised = of_kind(&passed, "needs_you.raised");
    let stored = references(&raised[0]);
    let passed = passed.hub.into_store().expect("the store");
    let held = held.hub.into_store().expect("the store");
    for (body, words) in stored.iter().zip(words()) {
        assert_eq!(
            passed.get(body).expect("a body"),
            words.as_bytes(),
            "the words passed"
        );
        assert!(held.get(body).is_err(), "{words:?} was not stored");
    }
    for body in &withheld {
        assert!(
            held.get(body).is_err(),
            "a withheld reference resolves to nothing"
        );
    }
}

#[test]
fn with_the_setting_off_nothing_is_raised() {
    let (mut hubbed, _) = hubbed(false, Some(Arc::new(Clean)));
    asks(&mut hubbed);
    assert_eq!(of_kind(&hubbed, "permission.requested").len(), 1);
    for text in hubbed.texts() {
        assert!(!text.contains("needs_you."), "{text}");
    }
}

#[test]
fn the_decision_of_its_call_withdraws_its_item_in_the_job_that_writes_it() {
    let (mut hubbed, _) = hubbed(true, None);
    asks(&mut hubbed);
    // The request names no call, and the one call of its tool that stands in its turn is
    // `toolu_01`, so the decision of that call is the decision of the request.
    post(
        &mut hubbed,
        30,
        4,
        "PostToolUse",
        r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#,
    );
    let decided = of_kind(&hubbed, "permission.decided");
    let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(decided.len(), 1, "{decided:?}");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["item"], raised[0]["data"]["id"]);
    assert_eq!(withdrawn[0]["data"]["cause"], decided[0]["id"]);
    assert_eq!(
        withdrawn[0]["at"], decided[0]["at"],
        "at the time of its cause"
    );
    assert!(of_kind(&hubbed, "turn.ended").is_empty());
    assert!(hubbed.hub.fall_due().is_none());
}

#[test]
fn the_end_of_the_turn_withdraws_its_item_in_the_job_that_writes_it() {
    let (mut hubbed, _) = hubbed(true, None);
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    // Two calls of `Bash` stand side by side, so the request that names no call pairs with
    // neither, and the refusals of both at the end of the turn do not answer it.
    for (ms, seed, call) in [(10, 2, "toolu_01"), (11, 3, "toolu_02")] {
        let input = format!(r#","tool_name":"Bash","tool_use_id":"{call}","tool_input":{{}}"#);
        post(&mut hubbed, ms, seed, "PreToolUse", &input);
    }
    post(
        &mut hubbed,
        20,
        4,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
    post(&mut hubbed, 30, 5, "Stop", "");
    assert_eq!(of_kind(&hubbed, "permission.decided").len(), 2);
    let ended = of_kind(&hubbed, "turn.ended");
    let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["item"], raised[0]["data"]["id"]);
    assert_eq!(withdrawn[0]["data"]["cause"], ended[0]["id"]);
    assert_eq!(
        withdrawn[0]["at"], ended[0]["at"],
        "at the time of its cause"
    );
    assert_eq!(withdrawn[0]["source"], "hive");
    // What fell due is written once: the tick finds nothing more.
    assert!(hubbed.hub.fall_due().is_none());
}

#[test]
fn a_request_is_raised_once_across_later_hooks_and_a_start_again() {
    let (mut hubbed, _) = hubbed(true, None);
    asks(&mut hubbed);
    post(
        &mut hubbed,
        30,
        5,
        "PreToolUse",
        r#","tool_name":"Read","tool_use_id":"toolu_02","tool_input":{}"#,
    );
    assert_eq!(of_kind(&hubbed, "needs_you.raised").len(), 1);
    // A daemon that starts again over the log raises nothing more.
    let texts = hubbed.texts();
    let (mut again, _) = hubbed_over(texts);
    post(
        &mut again,
        40,
        6,
        "PreToolUse",
        r#","tool_name":"Read","tool_use_id":"toolu_03","tool_input":{}"#,
    );
    assert_eq!(of_kind(&again, "needs_you.raised").len(), 1);
}

/// A hub with the setting on over a store that holds `texts`.
fn hubbed_over(texts: Vec<String>) -> (Hubbed, Arc<SimulatedClock>) {
    use hive_store::contract::Writer as _;
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    let moved = Arc::clone(&clock);
    let hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![Arc::new(Closer::new())];
        parts.clock = moved;
        parts.store.append(texts).expect("the store takes the log");
        parts.door.steer = true;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    (hubbed, clock)
}

/// A duration of `millis` milliseconds.
fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis).expect("a duration")
}

/// An item of Hive that waits, raised at the time of `clock` with a deadline ten minutes later,
/// as the text of its event `needs_you.raised` on the node of `hubbed`, with its id and deadline.
fn with_a_deadline(hubbed: &Hubbed, clock: &SimulatedClock) -> (String, NeedsYouId, Timestamp) {
    let raised_at = clock.now();
    let deadline = raised_at.checked_add(ms(600_000)).expect("a time");
    let item = NeedsYouId::new(raised_at, [4; RANDOM_BYTES]);
    let event = Event::new(EventFields {
        id: EventId::new(raised_at, [5; RANDOM_BYTES]),
        at: raised_at,
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::NeedsYouRaised(
            RaisedItem::new(RaisedItemFields {
                id: item,
                kind: NeedsYouKind::Question {},
                question: BodyRef::try_from(format!("{WITHHELD}:{}", "ab".repeat(20)))
                    .expect("a reference"),
                options: Vec::new(),
                recommended: None,
                deadline: Some(deadline),
            })
            .expect("an item"),
        ),
    })
    .expect("an event");
    let text = serde_json::to_string(&event).expect("a text");
    (text, item, deadline)
}

/// Asserts that the log of `hubbed` holds one expiry, of `item` at `deadline`.
fn expired_once(hubbed: &Hubbed, item: NeedsYouId, deadline: Timestamp, after: &str) {
    let expired = of_kind(hubbed, "needs_you.expired");
    assert_eq!(expired.len(), 1, "{after}: {expired:?}");
    assert_eq!(
        expired[0]["data"]["item"],
        serde_json::to_value(item).expect("an id")
    );
    assert_eq!(
        expired[0]["at"],
        serde_json::to_value(deadline).expect("a time"),
        "at its deadline, whenever the tick came"
    );
}

#[test]
fn an_item_past_its_deadline_expires_on_the_tick_at_its_deadline() {
    let (mut hubbed, clock) = hubbed(true, None);
    let (text, item, deadline) = with_a_deadline(&hubbed, &clock);
    hubbed.hub.grow(vec![text]).expect("the log grows");
    clock.advance(ms(599_000));
    assert!(
        hubbed.hub.fall_due().is_none(),
        "not due before its deadline"
    );
    clock.advance(ms(61_000));
    let waiting = hubbed.hub.fall_due().expect("due at the tick");
    hubbed.hub.fell_due(waiting.kept_now());
    expired_once(&hubbed, item, deadline, "the tick");
    assert!(hubbed.hub.fall_due().is_none(), "written once");
    // The job of a hook writes what falls due at the time of its stamp too, and finds the expiry
    // written.
    post(
        &mut hubbed,
        660_000,
        1,
        "SessionStart",
        r#","source":"startup""#,
    );
    expired_once(&hubbed, item, deadline, "a hook");
    // A daemon that starts again over the log, past the deadline, writes it no more: not in the
    // job of a hook, and not on the tick.
    let (mut again, clock) = hubbed_over(hubbed.texts());
    clock.advance(ms(660_000));
    post(&mut again, 660_000, 2, "Stop", "");
    expired_once(&again, item, deadline, "a hook after a start again");
    assert!(again.hub.fall_due().is_none(), "written once");
    expired_once(&again, item, deadline, "the tick after a start again");
}

#[test]
fn an_item_in_the_log_before_a_start_again_expires_once_after_it() {
    let (before, clock) = hubbed(true, None);
    let (text, item, deadline) = with_a_deadline(&before, &clock);
    // The daemon that starts again seeds the writer's copy of the inbox from the log, so the job
    // of the tick finds the item that waits in it.
    let (mut hubbed, clock) = hubbed_over(vec![text]);
    clock.advance(ms(599_000));
    assert!(
        hubbed.hub.fall_due().is_none(),
        "not due before its deadline"
    );
    clock.advance(ms(61_000));
    let waiting = hubbed.hub.fall_due().expect("due at the tick");
    hubbed.hub.fell_due(waiting.kept_now());
    expired_once(&hubbed, item, deadline, "the tick after a start again");
    assert!(hubbed.hub.fall_due().is_none(), "written once");
}

#[test]
fn with_the_setting_off_nothing_falls_due() {
    let (mut hubbed, clock) = hubbed(false, None);
    let (text, _, _) = with_a_deadline(&hubbed, &clock);
    hubbed.hub.grow(vec![text]).expect("the log grows");
    clock.advance(ms(660_000));
    assert!(hubbed.hub.fall_due().is_none(), "the tick writes nothing");
    post(
        &mut hubbed,
        660_000,
        1,
        "SessionStart",
        r#","source":"startup""#,
    );
    assert!(
        of_kind(&hubbed, "needs_you.expired").is_empty(),
        "nor the job of a hook"
    );
}

/// The processes of a case: the harness of the process runs until the case says it is gone.
struct Harness(AtomicBool);

impl Processes for Harness {
    fn process(&self, id: u32) -> Seen {
        if self.0.load(Ordering::SeqCst) {
            Seen::Gone
        } else {
            Seen::Runs(Process { id, made: 1 })
        }
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }
}

/// The process of a harness that runs with more rights than the daemon, until the case says that it
/// is gone.
struct WithMoreRights(Harness);

impl Processes for WithMoreRights {
    fn process(&self, id: u32) -> Seen {
        self.0.process(id)
    }

    fn role(&self, process: Process) -> Role {
        self.0.role(process)
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Closed
    }
}

/// While a session runs whose environment the system refuses the daemon, a sender that was not
/// placed and that does not read either is refused an answer, a prompt and both steps on the way to a
/// page, with the session named. One that reads, and one whose climb ended below no session, are
/// taken. Once that session runs no more, a sender that does not read is taken as before.
#[test]
fn a_sender_that_does_not_read_is_refused_while_a_session_with_more_rights_runs() {
    use crate::daemon::harness::Around;
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(WithMoreRights(Harness(AtomicBool::new(false))));
    (hubbed.hub).watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
    asks_by(&mut hubbed, Some("41"));
    let raised = of_kind(&hubbed, "needs_you.raised");
    let item = raised[0]["data"]["id"].as_str().expect("an id");
    let session = raised[0]["session"].as_str().expect("the session");
    let answers = format!("/v1/inbox/{item}/answer");
    let prompts = format!("/v1/sessions/{session}/prompt");
    let host = format!("127.0.0.1:{}", super::testing::PORT);
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let unread = Whose::Unplaced(Untold::Gone, Around::Unread);
    for (runs, whose, refused) in [
        (true, unread, true),
        (true, Whose::Unplaced(Untold::Gone, Around::Silent), false),
        (true, Whose::NoSession, false),
        (false, unread, false),
    ] {
        if !runs {
            harness.0.0.store(true, Ordering::SeqCst);
            let _ = hubbed.hub.watched().look(|_| false);
        }
        for (path, status) in [
            (answers.as_str(), 422),
            (prompts.as_str(), 422),
            ("/v1/codes", 403),
            ("/v1/open", 403),
        ] {
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            let case = format!("{path} of {whose:?}, where the session runs: {runs}");
            // The session that asked holds no process once its harness is gone, so its own item and
            // a prompt into it are refused for that, and the way to a page alone shows what is left.
            if !runs && status == 422 {
                continue;
            }
            let Some(answer) = hubbed.hub.not_the_persons(&asked, whose) else {
                assert!(!refused, "{case}");
                continue;
            };
            let words = String::from_utf8_lossy(&answer.body).into_owned();
            assert!(refused, "{case}: {words}");
            assert_eq!(answer.status, status, "{case}: {words}");
            let named = format!("the session {session}, which runs as the process 41 with more");
            assert!(words.contains(&named), "{case}: {words}");
        }
    }
}

/// A command from a process that the climb did not place is taken, and the diagnostics say so. A
/// refused one and one that was placed are not said.
#[test]
fn a_command_of_a_sender_that_was_not_placed_is_taken_and_said() {
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::harness::Around;
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    let (diagnostics, said) = Diagnostics::new();
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![Arc::new(Closer::new())];
        parts.door.steer = true;
        parts.diagnostics = diagnostics;
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    asks_by(&mut hubbed, Some("41"));
    let raised = of_kind(&hubbed, "needs_you.raised");
    let item = raised[0]["data"]["id"].as_str().expect("an id").to_owned();
    let host = format!("127.0.0.1:{}", super::testing::PORT);
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let path = format!("/v1/inbox/{item}/answer");
    let asked = Asked {
        method: "POST",
        path: &path,
        headers: &headers,
    };
    let _ = said.taken();
    for (whose, status, line) in [
        (
            Whose::Unplaced(Untold::Gone, Around::Unread),
            None,
            item.as_str(),
        ),
        (Whose::NoSession, None, ""),
        (Whose::Untold(Untold::Gone), Some(422), ""),
    ] {
        let refused = hubbed.hub.not_the_persons(&asked, whose);
        assert_eq!(refused.map(|answer| answer.status), status, "{whose:?}");
        let said = said.taken();
        assert!(said.contains(line), "{whose:?}: {said}");
        assert_eq!(said.is_empty(), line.is_empty(), "{whose:?}: {said}");
    }
    // A command that is refused for another reason was not taken, and the line would say that it was.
    let (asker, _) = hubbed.hub.watched().harnesses()[0];
    hubbed.hub.watched().let_go(asker);
    let refused =
        (hubbed.hub).not_the_persons(&asked, Whose::Unplaced(Untold::Gone, Around::Silent));
    assert_eq!(refused.map(|answer| answer.status), Some(422));
    assert_eq!(
        said.taken(),
        "",
        "a refused command is not said to be taken"
    );
}

#[test]
fn the_end_of_a_session_whose_harness_is_gone_withdraws_its_item_in_the_job_of_the_end() {
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    let (mut hubbed, _) = hubbed(true, None);
    hubbed
        .hub
        .watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
    for (ms, seed, point, more) in [
        (0, 1, "SessionStart", r#","source":"startup""#),
        (
            10,
            2,
            "PreToolUse",
            r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#,
        ),
        (
            20,
            3,
            "PermissionRequest",
            r#","tool_name":"Bash","tool_input":{}"#,
        ),
    ] {
        post_by(&mut hubbed, ms, seed, point, more, Some("41"));
    }
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    harness.0.store(true, Ordering::SeqCst);
    // The first look that finds the harness gone ends nothing, and the second ends the session.
    for _ in 0..2 {
        if let Some(waiting) = hubbed.hub.lose_gone() {
            hubbed.hub.lost(waiting.kept_now());
        }
    }
    let ended = of_kind(&hubbed, "session.ended");
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(ended[0]["data"]["cause"]["kind"], "lost");
    // The job of the end wrote the withdrawal, and no tick of the inbox ran.
    let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["item"], raised[0]["data"]["id"]);
    assert_eq!(withdrawn[0]["data"]["cause"], ended[0]["id"]);
    assert_eq!(
        withdrawn[0]["at"], ended[0]["at"],
        "at the time of its cause"
    );
    assert!(hubbed.hub.fall_due().is_none(), "written once");
}

/// A request for a permission that a rule refuses raises no item: not in the job of its hook, not
/// in that of a hook after it, and not after a start of the daemon, which knows it from the log.
/// The harness has its answer and asks nobody. One that a rule holds, and one that no rule matches,
/// raise their item as before.
#[test]
fn a_request_that_a_rule_refuses_raises_no_item() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let deny = Act::Deny {
        reason: "no command runs in the test".to_owned(),
    };
    let hold = Act::Hold {
        reason: "the person says".to_owned(),
    };
    for (case, tool, act, raises) in [
        ("refused", "Bash", deny.clone(), 0),
        ("held", "Bash", hold, 1),
        ("of another tool", "Read", deny, 1),
    ] {
        let home = Home::new("inbox-refused").expect("a home of the test");
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        let rules = one_rule(&home, "ruled", Point::PermissionRequested, Some(tool), act);
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        for (ms, seed, point, more) in [
            (0, 1, "SessionStart", r#","source":"startup""#),
            (
                10,
                2,
                "PreToolUse",
                r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#,
            ),
            (
                20,
                3,
                "PermissionRequest",
                r#","tool_name":"Bash","tool_input":{}"#,
            ),
            (
                30,
                4,
                "PreToolUse",
                r#","tool_name":"Glob","tool_use_id":"toolu_02","tool_input":{}"#,
            ),
        ] {
            post_stating(&mut hubbed, ms, seed, point, more, tested);
        }
        let raised = |hubbed: &Hubbed| of_kind(hubbed, "needs_you.raised").len();
        assert_eq!(of_kind(&hubbed, "permission.requested").len(), 1, "{case}");
        assert_eq!(raised(&hubbed), raises, "{case}");
        // A start of the daemon knows nothing beside the log.
        super::lock(&hubbed.hub.viewed).settled = Settled::default();
        let more = r#","tool_name":"Glob","tool_use_id":"toolu_03","tool_input":{}"#;
        post_stating(&mut hubbed, 40, 5, "PreToolUse", more, tested);
        assert_eq!(raised(&hubbed), raises, "{case}, after a start");
    }
}

/// Posts the hook as [`post`] does, stating the version `version` of its harness.
fn post_stating(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str, version: &str) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
    );
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let token = hubbed.token.clone();
    let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, version)];
    let path = "/hooks/claude-code";
    let answer = hubbed.ask("POST", path, &token, &headers, input.as_bytes());
    assert_eq!(answer.status, 200, "{input}");
}
