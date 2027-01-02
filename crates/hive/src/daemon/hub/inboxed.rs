//! The inbox in the hub (`inbox.rs`): a request for a permission raises one item in the job of its
//! hook, the end of its turn or of its session withdraws it in the job of the end, an item past its
//! deadline expires on the tick at its deadline, once, also after a start again, a standing rule
//! takes the recommendation of an item after its wait and leaves the item in the inbox, and the
//! setting off raises nothing, lets nothing fall due and takes nothing. Without a sanitizer, no
//! byte of the words of an item reaches the store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use hive_adapter::{Adapter, Asked, Cx, HarnessVersion, Input, Observed, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock};
use hive_core::cost::Count;
use hive_core::event::log::{LossAccepted, LossMark, LostRow};
use hive_core::event::needs::Answered;
use hive_core::event::permission::Requested;
use hive_core::event::placement::{Chosen, Decided, Level};
use hive_core::event::session::Started;
use hive_core::event::tool::ToolClass;
use hive_core::event::{Data, Event, EventFields, EventId, EventKey, KindName, Source};
use hive_core::id::{AgentId, ExternalId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::placement::{DialSetting, Reason, Tier, TierSource};
use hive_core::spine::{Project, ProjectFields};
use hive_core::time::{Duration, Timestamp};
use hive_store::blobs::clean::{Clean, Says};
use hive_store::contract::{Blobs, Checked, Sanitizer, StoreError};
use hive_store::projections::tree::activity::{self, Activity};
use serde_json::Value;

use super::asked::{Launched, WHY, WITHIN, one_rule};
use super::closer::Closer;
use super::testing::{Hubbed, Orders, PORT, hub_with};
use super::{Given, Hub, InOrder, Request, Served};
use crate::cli::hook::{ANSWER_WAIT, HARNESS_VERSION};
use crate::daemon::harness::Role;
use crate::daemon::holder::Whose;
use crate::daemon::inbox::held::Holds;
use crate::daemon::inbox::refused::Settled;
use crate::daemon::inbox::{InForce, Raised, WITHHELD, asked, given, reports};
use crate::daemon::launched::part::Begins;
use crate::daemon::placing::accepted::AcceptedLosses;
use crate::daemon::placing::lost::Lost;
use crate::daemon::ruled::{Launches, Since};
use crate::daemon::served::Handing;
use crate::daemon::sources::{Process, Seen, Shown};
use crate::daemon::spool::Note;
use crate::daemon::stamp::STAMP;
use crate::daemon::steered;
use crate::daemon::watch::{HARNESS_PROCESS, Held, Processes};
use hive_orch::inbox::item::State;
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::rules::{Consequence, Form, Scope, StandingRule};
use hive_orch::inbox::source::{PERMISSION_OPTIONS, Question};
use hive_registry::kinds::inbox::DeclaredRule;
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
    post_of("s1", hubbed, ms, seed, point, more, process);
}

/// Posts the hook as [`post_by`] does, in the session that the harness calls `session`.
fn post_of(
    session: &str,
    hubbed: &mut Hubbed,
    ms: u64,
    seed: u8,
    point: &str,
    more: &str,
    process: Option<&str>,
) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"{session}","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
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

/// The start of the session, and a call of `Bash` whose permission it asks, in a request that does
/// not say what the call would do.
fn asks(hubbed: &mut Hubbed) {
    asks_as(hubbed, "", None);
}

/// [`asks`], with `more` in the input of the request.
fn asks_for(hubbed: &mut Hubbed, more: &str) {
    asks_as(hubbed, more, None);
}

/// The hooks of [`asks`], each naming the process of its harness `process` where given.
fn asks_by(hubbed: &mut Hubbed, process: Option<&str>) {
    asks_as(hubbed, "", process);
}

/// The hooks of [`asks`], with `more` in the input of the request, each naming the process of its
/// harness `process` where given.
fn asks_as(hubbed: &mut Hubbed, more: &str, process: Option<&str>) {
    calls_by(hubbed, process);
    let request = format!(r#","tool_name":"Bash"{more}"#);
    post_by(hubbed, 20, 3, "PermissionRequest", &request, process);
}

/// The start of the session and a call of `Bash`, as the hooks tell of them, each naming the process of its
/// harness `process` where given.
fn calls_by(hubbed: &mut Hubbed, process: Option<&str>) {
    let mut post = |ms, seed, point, more: &str| post_by(hubbed, ms, seed, point, more, process);
    post(0, 1, "SessionStart", r#","source":"startup""#);
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
    post(10, 2, "PreToolUse", call);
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

/// A hub with the setting on where a session that Hive launched asked for a permission, for the tests of
/// the socket: its hooks name the process `process` where given, which the system says is gone where `gone`.
/// With it the item. Where the session `ended`, the hub took its end as well.
pub(crate) fn asked_on_a_socket(
    process: Option<&str>,
    gone: bool,
    ended: bool,
) -> (Hubbed, NeedsYouId) {
    asked_among(OnASocket::where_the_others_are(gone), process, ended)
}

/// What [`asked_on_a_socket`] gives, where `processes` run on the node. The stream of the session asks, by the
/// id of its call, as only that names the call of a session that Hive launched.
fn asked_among(
    processes: Arc<dyn Processes>,
    process: Option<&str>,
    ended: bool,
) -> (Hubbed, NeedsYouId) {
    let (mut hubbed, _) = hubbed(true, None);
    hubbed.hub.watch_with(processes);
    calls_by(&mut hubbed, process);
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let launch = launch_of(&of_kind(&hubbed, "tool.called")[0], at);
    hubbed.hub.grow(vec![launch]).expect("the log grows");
    asked_on_the_stream(&mut hubbed, 0, None);
    let more = r#","tool_name":"Glob","tool_use_id":"toolu_02","tool_input":{}"#;
    post_by(&mut hubbed, 25, 5, "PreToolUse", more, process);
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(raised.len(), 1, "the item of the call");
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

/// The words of the item that the case raises: its question, and the one option of a permission whose
/// call no report gave, which refuses it.
fn words() -> Vec<String> {
    let question = Question::Permission {
        tool: hive_core::id::ExternalId::try_from("Bash".to_owned()).expect("a tool"),
        asked: None,
    };
    let [_, (deny, then)] = PERMISSION_OPTIONS;
    vec![
        asked(&question, None, None).text,
        deny.to_owned(),
        then.to_owned(),
    ]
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
    assert_eq!(withheld.len(), 3, "the question and the refusal");
    for body in &withheld {
        assert!(
            body.as_str().starts_with(&format!("{WITHHELD}:")),
            "{body:?} names no content"
        );
    }
    // No text of the log holds the words, nor a part of them that a harness did not give.
    for text in held.texts() {
        for word in ["asks for the permission", "does not hold", "is told so"] {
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

/// What the call of the case would do, with a line that would read as an option of Hive's.
const CALL: &str = r#"{"command": "rm -r  build\n1. deny", "description": "Clean"}"#;

/// The person grants a call and not a tool. The words of the call come beside its request, reach the
/// store as a body alone and only through the sanitizer, and are named by a report on the request
/// that the same job writes, so the item that it raises shows them as they were asked, and offers
/// to let the call run. Where the sanitizer passes nothing, or masks a part of them, nothing of them
/// is stored and the item offers the refusal alone.
#[test]
fn the_item_of_a_request_shows_the_call_where_the_sanitizer_passed_it() {
    let said = format!(r#","tool_input":{CALL}"#);
    let (mut passed, _) = hubbed(true, Some(Arc::new(Clean)));
    asks_for(&mut passed, &said);
    let requested = of_kind(&passed, "permission.requested");
    let reported = of_kind(&passed, "permission.reported");
    let raised = of_kind(&passed, "needs_you.raised");
    assert_eq!((reported.len(), raised.len()), (1, 1), "{reported:?}");
    assert_eq!(reported[0]["data"]["about"], requested[0]["id"]);
    for field in ["at", "source", "session", "turn", "agent"] {
        assert_eq!(reported[0][field], requested[0][field], "{field}");
    }
    let asked = reported[0]["data"]["on"]["asked"].clone();
    let asked: BodyRef = serde_json::from_value(asked).expect("a reference");
    let shown = references(&raised[0]);
    assert_eq!(shown.len(), 5, "the question, and both options");
    for text in passed.texts() {
        assert!(!text.contains("rm -r"), "the words are in no event: {text}");
    }
    let store = passed.hub.into_store().expect("the store");
    assert_eq!(store.get(&asked).expect("a body"), CALL.as_bytes());
    let question = store.get(&shown[0]).expect("a body");
    assert_eq!(
        String::from_utf8(question).expect("words"),
        format!("A session asks for the permission to use the tool Bash, for this call:\n{CALL}")
    );

    // A sanitizer that masks what the call would remove, and passes all else.
    let masks = Says(|body| {
        let words = String::from_utf8_lossy(body);
        if words.contains("build") {
            Checked::Rewritten(words.replace("build", "[masked]").into_bytes())
        } else {
            Checked::Clean
        }
    });
    for (on, sanitizer) in [
        (true, None),
        (true, Some(Arc::new(masks) as Arc<dyn Sanitizer>)),
        (false, Some(Arc::new(Clean) as Arc<dyn Sanitizer>)),
    ] {
        let (mut held, _) = hubbed(on, sanitizer);
        asks_for(&mut held, &said);
        assert!(of_kind(&held, "permission.reported").is_empty(), "{on}");
        let raised = of_kind(&held, "needs_you.raised");
        assert_eq!(raised.len(), usize::from(on));
        for raised in &raised {
            assert_eq!(references(raised).len(), 3, "the question and the refusal");
        }
        for text in held.texts() {
            assert!(!text.contains("rm -r"), "{text}");
        }
    }
}

/// Two calls of one tool wait at once, the later one is asked for first, and one is asked for twice.
/// Each item shows the call of its own request, so a yes to it is a yes to that call.
#[test]
fn each_item_shows_the_call_of_its_own_request() {
    let (mut hubbed, _) = hubbed(true, Some(Arc::new(Clean)));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let bash = |command: &str, id: &str| {
        format!(r#","tool_name":"Bash"{id},"tool_input":{{"command":"{command}"}}"#)
    };
    let first = bash("just one", r#","tool_use_id":"toolu_01""#);
    let second = bash("just two", r#","tool_use_id":"toolu_02""#);
    post(&mut hubbed, 10, 2, "PreToolUse", &first);
    post(&mut hubbed, 11, 3, "PreToolUse", &second);
    let asked = ["just two", "just one", "just one"];
    for (ms, command) in (20_u8..).zip(asked) {
        let request = bash(command, "");
        post(&mut hubbed, ms.into(), ms, "PermissionRequest", &request);
    }

    let requested = of_kind(&hubbed, "permission.requested");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!((requested.len(), raised.len()), (3, 3), "{raised:?}");
    let store = hubbed.hub.into_store().expect("the store");
    for (request, command) in requested.iter().zip(asked) {
        let of: Vec<&Value> = (raised.iter())
            .filter(|raised| raised["data"]["kind"]["request"] == request["id"])
            .collect();
        assert_eq!(of.len(), 1, "one item of each request");
        let shown = references(of[0]);
        assert_eq!(shown.len(), 5, "the question, and both options");
        let question = store.get(&shown[0]).expect("a body");
        assert_eq!(
            String::from_utf8(question).expect("words"),
            format!(
                "A session asks for the permission to use the tool Bash, for this call:\n{{\"command\":\"{command}\"}}"
            )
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
    hubbed_later(ms(0), texts, InForce::default())
}

/// [`hubbed_over`], for a daemon that starts `later` than the others, with the standing rules
/// `standing` in force from its start.
fn hubbed_later(
    later: Duration,
    texts: Vec<String>,
    standing: InForce,
) -> (Hubbed, Arc<SimulatedClock>) {
    use hive_store::contract::Writer as _;
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    clock.advance(later);
    let moved = Arc::clone(&clock);
    let mut hubbed = hub_with(7, move |mut parts, token| {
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
    hubbed.hub.put_in_force(Arc::new(standing));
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

/// A question of a session of the run `run`, or of a run that the log does not hold, that waits, raised at
/// the time of `clock` with three options of which the third is recommended, and with a deadline
/// `deadline` later where given: the text of its event on the node of `hubbed`, and its id.
fn recommending(
    hubbed: &Hubbed,
    clock: &SimulatedClock,
    run: Option<RunId>,
    deadline: Option<Duration>,
) -> (String, NeedsYouId) {
    recommending_as(NeedsYouKind::Question {}, hubbed, clock, run, deadline, 6)
}

/// [`recommending`], of an item of the kind `kind`, with the ids of the item and its event drawn
/// from `seed`.
fn recommending_as(
    kind: NeedsYouKind,
    hubbed: &Hubbed,
    clock: &SimulatedClock,
    run: Option<RunId>,
    deadline: Option<Duration>,
    seed: u8,
) -> (String, NeedsYouId) {
    let raised_at = clock.now();
    let item = NeedsYouId::new(raised_at, [seed; RANDOM_BYTES]);
    let words =
        || BodyRef::try_from(format!("{WITHHELD}:{}", "cd".repeat(20))).expect("a reference");
    let option = || NeedsYouOption {
        text: words(),
        then: words(),
    };
    let event = Event::new(EventFields {
        id: EventId::new(raised_at, [seed + 100; RANDOM_BYTES]),
        at: raised_at,
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: Some(run.unwrap_or_else(given::run)),
        agent: Some(AgentId::new(Timestamp::MIN, [0x78; RANDOM_BYTES])),
        session: Some(SessionId::new(Timestamp::MIN, [0x79; RANDOM_BYTES])),
        turn: None,
        actor: None,
        data: Data::NeedsYouRaised(
            RaisedItem::new(RaisedItemFields {
                id: item,
                kind,
                question: words(),
                options: vec![option(), option(), option()],
                recommended: Some(2),
                deadline: deadline.and_then(|deadline| raised_at.checked_add(deadline)),
            })
            .expect("an item"),
        ),
    })
    .expect("an event");
    (serde_json::to_string(&event).expect("a text"), item)
}

/// The rule that takes the recommendation of a question after `minutes`, everywhere, alone in force.
fn after_minutes(minutes: u64) -> InForce {
    let rule = StandingRule {
        form: Form::Recommended {
            kinds: vec!["question".to_owned()],
            after: ms(minutes * 60_000),
        },
        ..after_half_an_hour(Scope::Everywhere)
    };
    in_force(vec![rule], &[])
}

/// The rule that takes the recommendation of a question after thirty minutes, holding in `scope`.
fn after_half_an_hour(scope: Scope) -> StandingRule {
    StandingRule {
        name: "questions-after-half-an-hour".parse().expect("a name"),
        project: None,
        scope,
        form: Form::Recommended {
            kinds: vec!["question".to_owned()],
            after: ms(30 * 60_000),
        },
    }
}

/// `rules` in force over the project tree `tree`, as one file declares them.
fn in_force(rules: Vec<StandingRule>, tree: &[Project]) -> InForce {
    let declared = (1..).zip(rules).map(|(line, rule)| DeclaredRule {
        rule,
        file: "inbox.toml".to_owned(),
        line,
    });
    InForce::new(declared.collect(), tree)
}

/// Where the item `item` stands in the inbox of the hub.
fn stands(hubbed: &Hubbed, item: NeedsYouId) -> State {
    super::one_of::<Inbox>(&hubbed.hub.projections())
        .entry(item)
        .expect("the inbox holds the item")
        .state()
}

/// Runs the tick of the inbox, which has something to write.
fn ticks(hubbed: &mut Hubbed) {
    let waiting = hubbed.hub.fall_due().expect("due at the tick");
    hubbed.hub.fell_due(waiting.kept_now());
}

#[test]
fn a_rule_takes_the_recommendation_on_the_tick_after_thirty_minutes_and_the_item_stays() {
    let (mut hubbed, clock) = hubbed(true, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(29 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "not before its wait");
    clock.advance(ms(90_000));
    ticks(&mut hubbed);
    let answered = of_kind(&hubbed, "needs_you.answered");
    assert_eq!(answered.len(), 1, "{answered:?}");
    assert_eq!(
        answered[0]["data"],
        serde_json::json!({"item": item, "choice": 2, "text": null})
    );
    assert_eq!(
        answered[0]["actor"],
        serde_json::json!({
            "kind": "rule",
            "rule": "questions-after-half-an-hour",
            "project": null
        })
    );
    assert_eq!(
        answered[0]["at"],
        serde_json::to_value(clock.now()).expect("a time"),
        "at the time of the tick that wrote it"
    );
    let State::Taken(given) = stands(&hubbed, item) else {
        panic!("the item is taken, and stays in the inbox");
    };
    assert_eq!(given.answer.choice, Some(2));
    // It is taken once: not on the next tick, and not in the job of a hook.
    clock.advance(ms(60 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "taken once");
    let start = r#","source":"startup""#;
    post(&mut hubbed, 91 * 60_000, 1, "SessionStart", start);
    assert_eq!(of_kind(&hubbed, "needs_you.answered").len(), 1);
}

/// One of the lost events may have been a word of the person that no rule goes past. A surface shows no rule then either.
#[test]
fn no_rule_takes_anything_while_an_event_of_the_log_is_lost() {
    let (mut hubbed, clock) = hubbed(true, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let many = Arc::new(AtomicU64::new(1));
    let lost = {
        let many = Arc::clone(&many);
        Lost::counted(move || many.load(Ordering::SeqCst))
    };
    let here = steered::Here::of(std::path::Path::new("no-such-home"));
    // The log holds no turn of steer, so it is not on by the log, and that is said.
    assert!(hubbed.hub.steer_is_on());
    let said = hubbed.hub.counts_lost(lost, &here);
    assert_eq!(
        said, None,
        "nobody ever turned it, so there is nothing to say"
    );
    assert!(!hubbed.hub.steer_is_on());
    hubbed.hub.steers();
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(31 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "the tick writes nothing");
    assert_eq!(stands(&hubbed, item), State::Open);
    // The installation says how many they are, and nothing of them once each is known.
    let unknown = |hubbed: &mut Hubbed| {
        let token = hubbed.token.clone();
        let answer = hubbed.ask("GET", "/v1/installation", &token, &[], b"");
        let installation: Value = serde_json::from_slice(&answer.body).expect("JSON");
        installation.get("unknown_events").and_then(Value::as_u64)
    };
    // A part is told the same number (`served.rs`, `Write::unknown_events`).
    let told = |hubbed: &Hubbed| {
        hubbed
            .hub
            .unknown_events()
            .map(|many| u64::from(many.get()))
    };
    assert_eq!((unknown(&mut hubbed), told(&hubbed)), (Some(1), Some(1)));
    many.store(0, Ordering::SeqCst);
    assert_eq!((unknown(&mut hubbed), told(&hubbed)), (None, None));
    ticks(&mut hubbed);
    assert_eq!(of_kind(&hubbed, "needs_you.answered").len(), 1);
}

/// The word of the person that they know of what the log lost, said at `at`, as the text of its event on the node of
/// `hubbed`.
fn accepted(hubbed: &Hubbed, at: Timestamp) -> String {
    let row = LostRow {
        change: Count::new(3).expect("a change"),
        id: None,
        shown: LossMark::of(b"what is left of it"),
    };
    let event = Event::new(EventFields {
        id: EventId::new(at, [0x7A; RANDOM_BYTES]),
        at,
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person {
            person: PersonId::new(Timestamp::MIN, [0x7B; RANDOM_BYTES]),
        }),
        data: Data::LogLossAccepted(LossAccepted {
            rows: vec![row],
            indexes: None,
        }),
    })
    .expect("an event");
    serde_json::to_string(&event).expect("a text")
}

/// What the store gives in the place of the row that held an answer of the person.
const A_LOST_ANSWER: &str = r#"{"row_damaged":{"change":3,"why":"its text is no JSON"},"id":"01b8dcb4-2238-7a58-92da-b52002710287","at":"2030-01-07T10:00:00.000Z","source":"hive","kind":"needs_you.answered","version":1}"#;

/// The person answered an item against what is recommended, and the log lost that answer, so the item is open again. Once
/// they accept what is lost, nothing holds the rules any more. The one that takes the recommendation would say the
/// contrary of what they said, at the next tick. So whatever was raised before their word waits for them alone, no surface
/// says that a rule will answer it, and it is so after a start as well, by the log. What is raised after the
/// word is taken as ever.
#[test]
fn what_was_raised_before_the_person_accepted_a_loss_is_answered_by_them_alone() {
    let rules = || in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    let (mut hubbed, clock) = hubbed(true, None);
    hubbed.hub.put_in_force(Arc::new(rules()));
    let many = Arc::new(AtomicU64::new(1));
    let lost = {
        let many = Arc::clone(&many);
        Lost::counted(move || many.load(Ordering::SeqCst))
    };
    let _ = (hubbed.hub).counts_lost(lost, &steered::Here::of(Path::new("no-such-home")));
    hubbed.hub.steers();
    let (before, first) = recommending(&hubbed, &clock, None, None);
    let mut texts = launched(before);
    texts.push(A_LOST_ANSWER.to_owned());
    clock.advance(ms(8 * 60 * 60_000));
    texts.push(accepted(&hubbed, clock.now()));
    hubbed.hub.grow(texts.clone()).expect("the log grows");
    many.store(0, Ordering::SeqCst);

    // What the list of the items says of the rule that takes each.
    let taken_by = |hubbed: &mut Hubbed| -> Vec<(Value, bool)> {
        let token = hubbed.token.clone();
        let answer = hubbed.ask("GET", "/v1/inbox", &token, &[], b"");
        let list: Value = serde_json::from_slice(&answer.body).expect("JSON");
        let items = list["items"].as_array().expect("a list").iter();
        let of = |item: &Value| (item["item"].clone(), item["rule_takes"].is_object());
        items.map(of).collect()
    };
    let id = |item: NeedsYouId| serde_json::to_value(item).expect("an id");
    let holds = |hubbed: &mut Hubbed, clock: &SimulatedClock, when: &str| {
        assert_eq!(taken_by(hubbed), [(id(first), false)], "{when}");
        clock.advance(ms(8 * 60 * 60_000));
        assert!(hubbed.hub.fall_due().is_none(), "{when}");
        assert_eq!(stands(hubbed, first), State::Open, "{when}");
    };
    holds(&mut hubbed, &clock, "after the word");
    let started = clock.now();
    let (mut again, clock) = hubbed_later(ms(24 * 60 * 60_000), texts, rules());
    assert!(clock.now() > started);
    holds(&mut again, &clock, "after a start");

    let (after, second) = recommending_as(NeedsYouKind::Question {}, &again, &clock, None, None, 7);
    again.hub.grow(vec![after]).expect("the log grows");
    assert_eq!(
        taken_by(&mut again),
        [(id(first), false), (id(second), true)]
    );
    clock.advance(ms(31 * 60_000));
    ticks(&mut again);
    assert_eq!(stands(&again, first), State::Open);
    assert!(matches!(stands(&again, second), State::Taken(_)));
}

/// Whether an item was raised before the person accepted lost events is what the order of the log says, and no time says it:
/// the clock of the machine may be set back or ahead between the two, and a hook dates a raise by its own. Of several words
/// the last one in the log decides. A start holds nothing else of it.
#[test]
fn the_order_of_the_log_says_what_was_raised_before_the_word() {
    let of = |minutes: i64| {
        Timestamp::from_unix_millis(i64::try_from(T0).expect("a time") + minutes * 60_000)
    };
    // When the item was raised, how many of the words stand before that in the log, when the words were said, and whether a
    // rule takes the item.
    for (what, raised, first, words, taken) in [
        ("an hour before", 60, 0, &[120][..], false),
        ("in the same moment", 60, 0, &[60], false),
        ("the clock was set back", 60, 0, &[50], false),
        ("after it in the same moment", 60, 1, &[60], true),
        ("after it, and dated back", 60, 1, &[120], true),
        ("the clock was set back after it", 60, 1, &[70], true),
        (
            "before two words, the last with a clock behind",
            120,
            0,
            &[180, 60],
            false,
        ),
        (
            "before two words, both with a clock behind",
            120,
            0,
            &[60, 30],
            false,
        ),
        ("between two words", 120, 1, &[60, 180], false),
        ("between two, the clock set back", 120, 1, &[60, 30], false),
        ("after two words", 120, 2, &[60, 180], true),
    ] {
        let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
        let (hubbed, clock) = hubbed(true, None);
        clock.advance(ms(raised * 60_000));
        let (raise, item) = recommending(&hubbed, &clock, None, None);
        let words = (1..).zip(words).map(|(number, minutes)| {
            let word = accepted(&hubbed, of(*minutes).expect("a time"));
            let mut word: Value = serde_json::from_str(&word).expect("JSON");
            word["data"]["rows"][0]["change"] = Value::from(number);
            word.to_string()
        });
        let words: Vec<String> = words.collect();
        let (before, after) = words.split_at(first);
        let mut texts = launched(raise);
        texts.extend_from_slice(after);
        let at = texts.len() - 1 - after.len();
        texts.splice(at..at, before.iter().cloned());
        let (mut again, clock) = hubbed_later(ms(24 * 60 * 60_000), texts, rules);
        clock.advance(ms(8 * 60 * 60_000));
        if let Some(waiting) = again.hub.fall_due() {
            again.hub.fell_due(waiting.kept_now());
        }
        let state = stands(&again, item);
        assert_eq!(matches!(state, State::Taken(_)), taken, "{what}: {state:?}");
        // One whose raise the log does not hold has no place in it that comes after the words.
        let unraised = NeedsYouId::new(Timestamp::MIN, [0x77; RANDOM_BYTES]);
        assert!(again.hub.accepted.is_the_persons_alone(unraised), "{what}");
        let none = AcceptedLosses::default();
        assert!(!none.is_the_persons_alone(unraised), "without a word");
    }
}

/// The log holds an item as raised a second time after the word. The answer that the person gave to the first raise may be
/// what it lost, so the first one counts, and no rule takes the item.
#[test]
fn an_item_that_is_raised_again_after_the_word_stays_the_persons() {
    let (hubbed, clock) = hubbed(true, None);
    let (raise, item) = recommending(&hubbed, &clock, None, None);
    let mut again: Value = serde_json::from_str(&raise).expect("JSON");
    let id = EventId::new(clock.now(), [0x7C; RANDOM_BYTES]);
    again["id"] = serde_json::to_value(id).expect("an id");
    let mut texts = launched(raise);
    texts.push(A_LOST_ANSWER.to_owned());
    texts.push(accepted(&hubbed, clock.now()));
    texts.push(again.to_string());
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    let (mut later, clock) = hubbed_later(ms(24 * 60 * 60_000), texts, rules);
    clock.advance(ms(8 * 60 * 60_000));
    assert!(later.hub.fall_due().is_none());
    assert_eq!(stands(&later, item), State::Open);
}

/// A rule goes by what was read for the tick, and the answer of a hook waits for its job, so the job of a hook leaves what a
/// rule takes to the tick.
#[test]
fn the_job_of_a_hook_leaves_what_a_rule_takes_to_the_tick() {
    let (mut hubbed, clock) = hubbed(true, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(31 * 60_000));
    let start = r#","source":"startup""#;
    post(&mut hubbed, 31 * 60_000, 1, "SessionStart", start);
    assert_eq!(stands(&hubbed, item), State::Open, "the job of a hook");
    ticks(&mut hubbed);
    assert!(matches!(stands(&hubbed, item), State::Taken(_)));
}

/// The time that a hook states dates its events and decides nothing: a hook that states a time ahead
/// has no rule take a recommendation before its wait has passed on the clock of the daemon, and no
/// item expire before its deadline, and what a hook that states a time long gone brings about, as
/// one out of the spool, is dated at the time at which the daemon writes it.
#[test]
fn the_time_that_a_hook_states_brings_nothing_forward_and_dates_no_answer_back() {
    let start = r#","source":"startup""#;
    let (mut hubbed, clock) = hubbed(true, None);
    hubbed.hub.put_in_force(Arc::new(after_minutes(30)));
    let (text, item) = recommending(&hubbed, &clock, None, None);
    let (expiring, expires, _) = with_a_deadline(&hubbed, &clock);
    let mut texts = launched(text);
    texts.push(expiring);
    hubbed.hub.grow(texts).expect("the log grows");
    clock.advance(ms(60_000));
    post(&mut hubbed, 45 * 60_000, 1, "SessionStart", start);
    assert_eq!(stands(&hubbed, item), State::Open, "29 minutes are left");
    assert_eq!(stands(&hubbed, expires), State::Open, "9 minutes are left");
    assert!(
        hubbed.hub.fall_due().is_none(),
        "nor is one due at the tick"
    );
    clock.advance(ms(5 * 60 * 60_000));
    post(&mut hubbed, 31 * 60_000, 2, "Stop", "");
    assert!(matches!(stands(&hubbed, expires), State::Expired { .. }));
    ticks(&mut hubbed);
    let State::Taken(given) = stands(&hubbed, item) else {
        panic!("the wait has passed");
    };
    assert_eq!(
        given.answer.at,
        clock.now(),
        "and not at the time of the hook"
    );
}

/// An item whose cause went away is withdrawn in the job of the hook that says so, also where the
/// hook states a time past the deadline of the item, which has not passed on the clock of the
/// daemon: it neither expires early nor waits on for what is gone.
#[test]
fn an_item_whose_cause_went_away_is_withdrawn_whatever_time_the_hook_states() {
    let (mut hubbed, clock) = hubbed(true, None);
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let (text, item) = recommending(&hubbed, &clock, None, Some(ms(600_000)));
    let started = of_kind(&hubbed, "session.started").remove(0);
    let mut raised: Value = serde_json::from_str(&text).expect("an event");
    for place in ["run", "agent", "session"] {
        if let Some(of) = started.get(place) {
            raised[place] = of.clone();
        }
    }
    assert!(raised["session"].is_string(), "{started}");
    hubbed
        .hub
        .grow(vec![raised.to_string()])
        .expect("the log grows");
    clock.advance(ms(60_000));
    post(&mut hubbed, 45 * 60_000, 2, "Stop", "");
    assert_eq!(stands(&hubbed, item), State::Open, "its session runs");
    post(
        &mut hubbed,
        46 * 60_000,
        3,
        "SessionEnd",
        r#","reason":"exit""#,
    );
    let ended = of_kind(&hubbed, "session.ended");
    let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["cause"], ended[0]["id"]);
    assert!(of_kind(&hubbed, "needs_you.expired").is_empty());
}

/// An item whose raise the job of a hook wrote is dated by the hook, so the clock of the daemon
/// says beside it when it was raised, and the wait passes from there: a hook that states a time long
/// gone raises nothing whose wait is over. It is kept for as long as the item is open.
#[test]
fn an_item_that_a_hook_dates_back_waits_from_when_the_daemon_saw_it_raised() {
    let (mut hubbed, clock) = hubbed(true, None);
    hubbed.hub.put_in_force(Arc::new(after_minutes(30)));
    let long_gone = SimulatedClock::new(clock.now());
    clock.advance(ms(5 * 60 * 60_000));
    asks(&mut hubbed);
    let raised = of_kind(&hubbed, "needs_you.raised");
    let permission: NeedsYouId = raised[0]["data"]["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("the id of the item");
    let seen = |hubbed: &Hubbed, item| hubbed.hub.standing.saw_raised(item);
    assert_eq!(seen(&hubbed, permission), Some(clock.now()));
    // No hook of this build raises an item that a rule may take, so the case says that one did.
    let (text, item) = recommending(&hubbed, &long_gone, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    let saw = |hubbed: &Hubbed, item: Option<NeedsYouId>| {
        let followers = hubbed.hub.projections();
        let inbox = super::one_of::<Inbox>(&followers);
        let raised = item.map(|item| Raised {
            item,
            at: clock.now(),
            folder: None,
        });
        hubbed
            .hub
            .standing
            .raised(raised.into_iter().collect(), inbox);
    };
    saw(&hubbed, Some(item));
    clock.advance(ms(30 * 60_000 - 1));
    assert!(hubbed.hub.fall_due().is_none(), "raised five hours ago");
    clock.advance(ms(1));
    ticks(&mut hubbed);
    assert!(matches!(stands(&hubbed, item), State::Taken(_)));
    saw(&hubbed, None);
    assert_eq!(seen(&hubbed, item), None, "it is open no more");
    assert!(seen(&hubbed, permission).is_some(), "it waits still");
}

/// The rules of a folder answer in it alone, so the daemon keeps with an item the folder that the hook of
/// its request named, which no event holds.
#[test]
fn the_folder_in_which_a_session_asks_is_the_one_that_its_hook_names() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
    let start = r#","source":"startup""#;
    post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
    let more = r#","tool_name":"Bash","tool_input":{}"#;
    post_stating(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(raised.len(), 1, "{raised:?}");
    let item = serde_json::from_value(raised[0]["data"]["id"].clone()).expect("the id of the item");
    let folder = hubbed.hub.standing.saw_asked_in(item);
    assert_eq!(folder, Some("/work/shop".into()));
}

/// After a start of the daemon no rule takes what waits before the person had time to see it: its
/// wait once more, or a quarter of an hour where that is less.
#[test]
fn a_start_of_the_daemon_leaves_the_person_time_before_a_rule_takes_what_waits() {
    let (before, clock) = hubbed(true, None);
    let (text, item) = recommending(&before, &clock, None, None);
    let ten_days = ms(10 * 24 * 60 * 60_000);
    for (wait, first) in [(30, 15), (24 * 60, 15), (15, 15), (5, 5), (0, 0)] {
        let texts = launched(text.clone());
        let (mut hubbed, clock) = hubbed_later(ten_days, texts, after_minutes(wait));
        if first > 0 {
            clock.advance(ms(first * 60_000 - 1));
            let too_soon = hubbed.hub.fall_due().is_none();
            assert!(too_soon, "a wait of {wait}, just before {first} minutes");
            clock.advance(ms(1));
        }
        ticks(&mut hubbed);
        assert!(
            matches!(stands(&hubbed, item), State::Taken(_)),
            "a wait of {wait}, after {first} minutes"
        );
    }
}

/// Rules that a scan gives take nothing that waited before the person had time to see it either. The
/// same rules given again, as by a scan that changed another file, begin no new time, and rules that
/// differ in anything do.
#[test]
fn rules_that_come_into_force_leave_the_person_time_as_well() {
    let (mut hubbed, clock) = hubbed(true, None);
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(5 * 60 * 60_000));
    hubbed.hub.put_in_force(Arc::new(after_minutes(30)));
    assert!(hubbed.hub.fall_due().is_none(), "five hours old");
    clock.advance(ms(14 * 60_000));
    hubbed.hub.put_in_force(Arc::new(after_minutes(20)));
    clock.advance(ms(14 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "the wait changed");
    hubbed.hub.put_in_force(Arc::new(after_minutes(20)));
    clock.advance(ms(60_000));
    ticks(&mut hubbed);
    assert!(matches!(stands(&hubbed, item), State::Taken(_)));
}

/// The launch by Hive of the session in which `event` stands, so that an answer reaches it.
fn launch_of(event: &Value, at: Timestamp) -> String {
    use hive_core::event::session::Launched;
    let launched = Event::new(EventFields {
        id: EventId::new(at, [9; RANDOM_BYTES]),
        at,
        node: serde_json::from_value(event["node"].clone()).expect("a node"),
        source: Source::Hive,
        run: serde_json::from_value(event["run"].clone()).expect("a run"),
        agent: serde_json::from_value(event["agent"].clone()).expect("an agent"),
        session: serde_json::from_value(event["session"].clone()).expect("a session"),
        turn: None,
        actor: None,
        data: Data::SessionLaunched(Launched {
            rotation: None,
            carry: None,
            continues: None,
        }),
    })
    .expect("an event");
    serde_json::to_string(&launched).expect("a text")
}

/// What the router decided at `level` for the launch of the session in which `event` stands.
fn placed_of(event: &Value, at: Timestamp, level: Level) -> String {
    let read = |what: &str| event[what].clone();
    let start: Started = serde_json::from_value(read("data")).expect("the start of a session");
    let node = serde_json::from_value(read("node")).expect("a node");
    let chosen = Chosen {
        harness: start.harness,
        node,
        workspace: start.workspace,
        tier: Tier::Deep,
        model: DialSetting::from_reported("sample-model").expect("a model"),
        effort: None,
        account: None,
        reason: Reason {
            harness: None,
            tier: TierSource::Default {},
            downgraded_from: None,
            account: None,
            node: None,
            workspace: None,
        },
    };
    let placed = Event::new(EventFields {
        id: EventId::new(at, [10; RANDOM_BYTES]),
        at,
        node,
        source: Source::Hive,
        run: serde_json::from_value(read("run")).expect("a run"),
        agent: serde_json::from_value(read("agent")).expect("an agent"),
        session: serde_json::from_value(read("session")).expect("a session"),
        turn: None,
        actor: None,
        data: Decided::by_the_router(chosen, level).into(),
    })
    .expect("an event");
    serde_json::to_string(&placed).expect("a text")
}

/// The text `raised` of an item, behind the launch by Hive of the session in which it stands.
fn launched(raised: String) -> Vec<String> {
    let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
    let event = serde_json::from_str(&raised).expect("an event reads");
    vec![launch_of(&event, at), raised]
}

/// The answer of a rule stands where the item stands, and names the project whose file declares the
/// rule.
#[test]
fn the_answer_of_a_rule_is_at_the_place_of_its_item_and_by_the_rule_of_its_project() {
    let (mut hubbed, clock) = hubbed(true, None);
    let mut rule = after_half_an_hour(Scope::Everywhere);
    let shop = ProjectId::new(clock.now(), [8; RANDOM_BYTES]);
    rule.project = Some(shop);
    let rules = in_force(vec![rule], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
    let turn = of_kind(&hubbed, "turn.started").pop().expect("a turn");
    // The session is one that Hive launched, so an answer reaches it.
    let (text, _) = recommending(&hubbed, &clock, None, None);
    let mut asked: Value = serde_json::from_str(&text).expect("an event reads");
    let launched = launch_of(&turn, clock.now());
    let place = ["run", "agent", "session", "turn"];
    for id in place {
        asked[id] = turn[id].clone();
    }
    hubbed
        .hub
        .grow(vec![launched, asked.to_string()])
        .expect("the log grows");
    clock.advance(ms(31 * 60_000));
    ticks(&mut hubbed);
    let answered = of_kind(&hubbed, "needs_you.answered");
    assert_eq!(answered.len(), 1, "{answered:?}");
    for id in place {
        assert!(turn[id].is_string(), "the turn has its {id}");
        assert_eq!(answered[0][id], turn[id], "{id}");
    }
    assert_eq!(answered[0]["actor"]["project"], serde_json::json!(shop));
}

/// An item of a run that the tree does not hold, as one whose run was folded, is left to the person,
/// also by a rule that holds everywhere: its project is not known, and a rule of it may ask.
#[test]
fn no_rule_takes_an_item_of_a_run_whose_project_is_not_known() {
    let (mut hubbed, clock) = hubbed(true, None);
    hubbed.hub.put_in_force(Arc::new(after_minutes(30)));
    let run = RunId::new(clock.now(), [8; RANDOM_BYTES]);
    let (text, item) = recommending(&hubbed, &clock, Some(run), None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(24 * 60 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "the tick");
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    assert_eq!(stands(&hubbed, item), State::Open, "the job of a hook");
}

/// The job of the tick asks the writer's own copy of the inbox, and not the projections: an answer
/// that the person gave just before, which the projections do not hold yet, stands, and no rule
/// answers after it.
#[test]
fn no_rule_answers_after_the_person_whose_answer_the_projections_do_not_hold_yet() {
    use hive_store::contract::Writer as _;
    let (mut hubbed, clock) = hubbed(true, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    // The job of a hook reads the item into the writer's own copy.
    let start = r#","source":"startup""#;
    post(&mut hubbed, 0, 1, "SessionStart", start);
    clock.advance(ms(31 * 60_000));
    let answer = Event::new(EventFields {
        id: EventId::new(clock.now(), [40; RANDOM_BYTES]),
        at: clock.now(),
        node: hubbed.hub.installation.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person {
            person: hubbed.hub.installation.person,
        }),
        data: Data::NeedsYouAnswered(Answered::new(item, Some(0), None)),
    })
    .expect("an event");
    let answer = serde_json::to_string(&answer).expect("a text");
    hubbed
        .hub
        .on_the_writer(move |writer| writer.append(vec![answer]).map(|_| ()))
        .expect("the writer takes the answer");
    assert_eq!(
        stands(&hubbed, item),
        State::Open,
        "the projections do not hold the answer yet"
    );
    ticks(&mut hubbed);
    let answered = of_kind(&hubbed, "needs_you.answered");
    assert_eq!(answered.len(), 1, "{answered:?}");
    assert_eq!(answered[0]["actor"]["kind"], "person");
    let State::Answered(given) = stands(&hubbed, item) else {
        panic!("the person's answer closed the item");
    };
    assert_eq!(given.answer.choice, Some(0));
}

#[test]
fn an_item_whose_deadline_passed_expires_and_no_rule_takes_it() {
    let (mut hubbed, clock) = hubbed(true, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    // The machine slept past the time of the take and the deadline after it.
    let (text, item) = recommending(&hubbed, &clock, None, Some(ms(40 * 60_000)));
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(50 * 60_000));
    ticks(&mut hubbed);
    assert!(matches!(stands(&hubbed, item), State::Expired { .. }));
    assert!(of_kind(&hubbed, "needs_you.answered").is_empty());
}

#[test]
fn a_rule_holds_in_its_projects_and_below_them_by_the_project_of_the_run() {
    let (mut hubbed, clock) = hubbed(true, None);
    let start = r#","source":"startup""#;
    post(&mut hubbed, 0, 1, "SessionStart", start);
    let (run, project) = {
        let followers = hubbed.hub.projections();
        let runs = super::tree_of(&followers).runs();
        (runs[0].id, runs[0].project)
    };
    let above = ProjectId::new(clock.now(), [8; RANDOM_BYTES]);
    let beside = ProjectId::new(clock.now(), [9; RANDOM_BYTES]);
    let named = |id, name: &str, parent| {
        Project::new(ProjectFields {
            id,
            name: name.parse().expect("a name"),
            parent,
            sealed: false,
        })
        .expect("a project")
    };
    let tree = [
        named(above, "clients", None),
        named(beside, "media", None),
        named(project, "shop", Some(above)),
    ];
    let (text, item) = recommending(&hubbed, &clock, Some(run), None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    let holding = |scope| Arc::new(in_force(vec![after_half_an_hour(scope)], &tree));
    hubbed
        .hub
        .put_in_force(holding(Scope::Projects(vec![beside])));
    clock.advance(ms(31 * 60_000));
    assert!(
        hubbed.hub.fall_due().is_none(),
        "a rule of another project does not take it"
    );
    hubbed
        .hub
        .put_in_force(holding(Scope::Projects(vec![above])));
    clock.advance(ms(15 * 60_000));
    ticks(&mut hubbed);
    assert!(
        matches!(stands(&hubbed, item), State::Taken(_)),
        "a rule of the project above it takes it"
    );
}

/// The rules that would answer every permission: one that says yes to every class with every
/// consequence, and one that takes its recommendation at once.
fn for_every_permission() -> [Form; 2] {
    let yes = Form::Yes {
        classes: vec![ToolClass::Read, ToolClass::Write, ToolClass::Execute],
        patterns: Vec::new(),
        also: vec![
            Consequence::Publishes,
            Consequence::Merges,
            Consequence::Deletes,
        ],
    };
    let recommended = Form::Recommended {
        kinds: vec!["permission".to_owned()],
        after: ms(0),
    };
    [yes, recommended]
}

/// A definition file lies where a session can write it, so a rule in it grants nothing by itself. No
/// rule answers a permission: not one that says yes to every call of every class with every
/// consequence, and not one that would take a recommendation of a permission at once. The item is
/// one that no agent asked, so an answer to it has a way. Two things hold the rules back, and each is
/// enough: they are given no call, and the daemon takes only what a rule with a wait gives. The case
/// fails where both are gone.
#[test]
fn no_rule_answers_a_permission_whatever_it_says() {
    for form in for_every_permission() {
        let (mut hubbed, clock) = hubbed(true, None);
        let rule = StandingRule {
            form: form.clone(),
            ..after_half_an_hour(Scope::Everywhere)
        };
        let rules = in_force(vec![rule], &[]);
        hubbed.hub.put_in_force(Arc::new(rules));
        let kind = NeedsYouKind::Permission {
            request: EventId::new(clock.now(), [8; RANDOM_BYTES]),
        };
        let (text, item) = recommending_as(kind, &hubbed, &clock, None, None, 6);
        hubbed.hub.grow(launched(text)).expect("the log grows");
        clock.advance(ms(31 * 60_000));
        assert!(hubbed.hub.fall_due().is_none(), "the tick: {form:?}");
        let start = r#","source":"startup""#;
        post(&mut hubbed, 31 * 60_000, 1, "SessionStart", start);
        assert_eq!(stands(&hubbed, item), State::Open, "a hook: {form:?}");
        assert!(of_kind(&hubbed, "needs_you.answered").is_empty());
    }
}

/// The interceptor decides on a request in the job of its hook, and no standing rule answers it, in
/// that job, in a later one or on the tick, whatever it says: one that the interceptor refused has
/// its answer and raises no item, and the item of one that it holds stays the person's. The session
/// is one that Hive launched, so an answer would reach it.
#[test]
fn no_standing_rule_answers_a_request_that_the_interceptor_refused_or_holds() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let reason = || WHY.to_owned();
    let deny = Act::Deny { reason: reason() };
    let hold = Act::Hold { reason: reason() };
    for (form, act, by, items) in for_every_permission().into_iter().flat_map(|form| {
        [
            (form.clone(), deny.clone(), "deny", 0),
            (form, hold.clone(), "hold", 1),
        ]
    }) {
        let home = Home::new("inboxed-refused").expect("a home of the test");
        let at = Point::PermissionRequested;
        let (mut hubbed, clock) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        hubbed
            .hub
            .ruled_by(one_rule(&home, "no-bash", at, Some("Bash"), act), WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let rule = StandingRule {
            form: form.clone(),
            ..after_half_an_hour(Scope::Everywhere)
        };
        hubbed.hub.put_in_force(Arc::new(in_force(vec![rule], &[])));
        clock.advance(ms(60 * 60_000));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        let started = of_kind(&hubbed, "session.started")
            .pop()
            .expect("a session");
        let launched = launch_of(&started, clock.now());
        hubbed.hub.grow(vec![launched]).expect("the log grows");
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        post(&mut hubbed, 10, 2, "PreToolUse", call);
        let token = hubbed.token.clone();
        let stamp = format!("{}.{}", T0 + 60 * 60_000, "04".repeat(16));
        let input = r#"{"hook_event_name":"PermissionRequest","session_id":"s1","prompt_id":"p1","cwd":"/work/shop","tool_name":"Bash","tool_input":{"command":"just test"}}"#;
        let answer = hubbed.ask(
            "POST",
            "/hooks/claude-code",
            &token,
            &[(STAMP, &stamp), (HARNESS_VERSION, tested)],
            input.as_bytes(),
        );
        let said = String::from_utf8_lossy(&answer.body).into_owned();
        assert_eq!(answer.status, 200, "{answer:?}");
        assert_eq!(said.contains(WHY), by == "deny", "{answer:?}");
        let decided = of_kind(&hubbed, "rule.decided");
        assert_eq!(decided.len(), 1, "{decided:?}");
        let said = &decided[0]["data"];
        assert_eq!(
            (&said["asked"], &said["done"]),
            (&by.into(), &"applied".into())
        );
        if by == "hold" {
            // The harness has no answer yet, so it asks on the stream of the session as well.
            let mut asked = of_kind(&hubbed, "permission.requested").remove(0);
            asked["source"] = "launch_stream".into();
            let asked = vec![asked.to_string()];
            hubbed.hub.grow(asked).expect("the log grows");
        }
        clock.advance(ms(31 * 60_000));
        assert!(hubbed.hub.fall_due().is_none(), "the tick: {by} {form:?}");
        post(
            &mut hubbed,
            91 * 60_000,
            5,
            "PreToolUse",
            r#","tool_name":"Read","tool_use_id":"toolu_09","tool_input":{}"#,
        );
        assert_eq!(
            [
                of_kind(&hubbed, "needs_you.raised").len(),
                of_kind(&hubbed, "needs_you.answered").len(),
            ],
            [items, 0],
            "{by} {form:?}"
        );
    }
}

#[test]
fn with_the_setting_off_no_rule_takes_anything() {
    let (mut hubbed, clock) = hubbed(false, None);
    let rules = in_force(vec![after_half_an_hour(Scope::Everywhere)], &[]);
    hubbed.hub.put_in_force(Arc::new(rules));
    let (text, item) = recommending(&hubbed, &clock, None, None);
    hubbed.hub.grow(launched(text)).expect("the log grows");
    clock.advance(ms(31 * 60_000));
    assert!(hubbed.hub.fall_due().is_none(), "the tick writes nothing");
    let start = r#","source":"startup""#;
    post(&mut hubbed, 31 * 60_000, 1, "SessionStart", start);
    assert_eq!(stands(&hubbed, item), State::Open);
}

/// An input that a part hands, as the stream of a launched session is handed, raises its item in
/// the job that records the request.
#[test]
fn a_request_in_an_input_that_a_part_hands_raises_its_item_in_the_same_job() {
    for on in [true, false] {
        let (mut hubbed, _) = hubbed(on, Some(Arc::new(Clean)));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        let input = r#"{"hook_event_name":"PermissionRequest","session_id":"s1","prompt_id":"p1","cwd":"/work/shop","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
        let handing = Handing {
            harness: "claude-code".to_owned(),
            source: Source::Hook,
            bytes: input.as_bytes().to_vec(),
            file: None,
            resume: None,
            adding: Box::new(|_| Ok(Vec::new())),
        };
        let reading = hubbed.hub.doors().read(&handing.bytes);
        let (waiting, _) = (hubbed.hub.hand(handing, reading)).expect("the input is taken");
        hubbed
            .hub
            .written(waiting.kept_now())
            .expect("the input is kept");
        let requested = of_kind(&hubbed, "permission.requested");
        assert_eq!(requested.len(), 1, "steer {on}");
        let raised = of_kind(&hubbed, "needs_you.raised");
        assert_eq!(raised.len(), usize::from(on), "steer {on}: {raised:?}");
        if on {
            assert_eq!(raised[0]["data"]["kind"]["request"], requested[0]["id"]);
            assert_eq!(references(&raised[0]).len(), 5, "it shows its call");
        }
        let reported = of_kind(&hubbed, "permission.reported");
        assert_eq!(reported.len(), usize::from(on), "steer {on}: {reported:?}");
    }
}

/// The words by which the daemon refuses the person's answer from a terminal to the item that the session asked,
/// or `None` where it takes the answer.
fn refused_in_a_terminal(hubbed: &mut Hubbed) -> Option<String> {
    let raised = of_kind(hubbed, "needs_you.raised");
    let item = raised[0]["data"]["id"].as_str().expect("an id");
    let host = format!("127.0.0.1:{PORT}");
    let asked = hive_api::contract::door::Asked {
        method: "POST",
        path: &format!("/v1/inbox/{item}/answer"),
        headers: &[
            ("Host", &host),
            ("Authorization", &hubbed.token),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ],
    };
    hubbed
        .hub
        .asks_whose(&asked, b"")
        .expect("it is the person's");
    let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
    refused.map(|answer| String::from_utf8_lossy(&answer.body).into_owned())
}

/// The status line of an ordinary session, and a hook that its harness posts itself in the form `http`, name no
/// process, whichever harness it is. After them the person still answers in a terminal, and the ticks still find
/// that the harness was killed, with the setting steer and without it.
#[test]
fn what_names_no_process_in_any_session_takes_no_terminal_and_hides_no_end() {
    let status =
        r#"{"profile":null,"status":{"session_id":"s1","cwd":"/work/shop","version":"2.1.300"}}"#;
    let call = r#"{"hook_event_name":"PostToolUse","session_id":"s1","prompt_id":"p1","cwd":"/work/shop","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{},"tool_response":{}}"#;
    for on in [true, false] {
        for (path, input) in [
            ("/statusline/claude-code", status),
            ("/hooks/claude-code", call),
        ] {
            let case = format!("steer {on}, {path}");
            let (mut hubbed, clock) = hubbed_of(Arc::new(ClaudeCode::observing()), on, None);
            let harness = Arc::new(Harness(AtomicBool::new(false)));
            (hubbed.hub).watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
            asks_by(&mut hubbed, Some("41"));
            clock.advance(ms(1_000));
            let token = hubbed.token.clone();
            let bearer = if input == status {
                token
            } else {
                let given = hubbed.ask("POST", "/daemon/hook-key", &token, &[], b"{}");
                let given: Value = serde_json::from_slice(&given.body).expect("a key");
                format!("Bearer {}", given["key"].as_str().expect("a key"))
            };
            let answer = hubbed.ask("POST", path, &bearer, &[], input.as_bytes());
            assert_eq!(answer.status, 200, "{case}");
            if on {
                assert_eq!(refused_in_a_terminal(&mut hubbed), None, "{case}");
            }
            harness.0.store(true, Ordering::SeqCst);
            for _ in 0..2 {
                if let Some(waiting) = hubbed.hub.lose_gone() {
                    hubbed.hub.lost(waiting.kept_now());
                }
            }
            let ended = of_kind(&hubbed, "session.ended");
            assert_eq!(ended.len(), 1, "{case}: {ended:?}");
        }
    }
}

/// A second harness runs a session that Hive launched beside the one that Hive started, and names no process. Its
/// answer to what the session asks climbs to no harness that is named, so it is refused from its first hook on,
/// though the record of the keeper names the first one all the while. A start of the spool that names no process
/// may be of the first one, as after a restart, and refuses nothing.
#[test]
fn a_second_harness_that_names_no_process_answers_nothing_in_a_launched_session() {
    let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    (hubbed.hub).watch_with(harness as Arc<dyn Processes>);
    let home = Home::new("beside").expect("a home of the test");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    asks_by(&mut hubbed, Some("41"));
    let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
    let session = serde_json::from_value(session).expect("the session");
    let record = crate::daemon::watch::record_of(41, Some(1));
    crate::daemon::watch::write_record(home.folder(), session, &record);
    let start = r#","source":"resume""#;
    spool(&mut hubbed, 30, 4, "SessionStart", start, &Note::default());
    assert_eq!(
        refused_in_a_terminal(&mut hubbed),
        None,
        "a start of the spool"
    );
    post_by(&mut hubbed, 40, 5, "SessionStart", start, None);
    let refused = refused_in_a_terminal(&mut hubbed);
    let says = "Where you start that session again";
    assert!(
        refused.as_ref().is_some_and(|words| words.contains(says)),
        "{refused:?}"
    );
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_02","tool_input":{}"#;
    post_by(&mut hubbed, 50, 6, "PreToolUse", call, Some("41"));
    assert!(
        refused_in_a_terminal(&mut hubbed).is_some(),
        "the first one acts"
    );
    post_by(&mut hubbed, 60, 7, "SessionStart", start, Some("43"));
    assert_eq!(
        refused_in_a_terminal(&mut hubbed),
        None,
        "a start names its harness"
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
    let stops = format!("/v1/sessions/{session}/stop");
    let host = format!("127.0.0.1:{}", super::testing::PORT);
    let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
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
        for (path, status, credential) in [
            (answers.as_str(), 422, &token),
            (prompts.as_str(), 422, &token),
            (stops.as_str(), 422, &token),
            (stops.as_str(), 422, &page),
            ("/v1/inbox/rules/confirm", 422, &token),
            (answers.as_str(), 422, &page),
            ("/v1/inbox/rules/confirm", 422, &page),
            (prompts.as_str(), 422, &page),
            ("/v1/project-moves", 422, &token),
            ("/v1/project-moves", 422, &page),
            ("/v1/unknown-events/accept", 422, &token),
            ("/v1/codes", 403, &token),
            ("/v1/open", 403, &token),
        ] {
            let headers = [
                ("Host", host.as_str()),
                ("Authorization", credential.as_str()),
                ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
            ];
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
            let Some(answer) = hubbed.hub.not_the_persons(&asked, b"", whose) else {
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

/// The yes to lost events takes the token of `api.json` alone. The credential of a page, which a session can have made itself,
/// is refused by the door whoever sent it, before anybody is asked whose it is, and nothing is recorded.
#[test]
fn a_page_says_no_yes_to_lost_events() {
    let (mut hubbed, _) = hubbed(true, None);
    let body = serde_json::json!({ "shown": LossMark::of(b"a list") }).to_string();
    let before = hubbed.texts();
    let page = hubbed.page.clone();
    let command = ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1");
    let answer = hubbed.ask(
        "POST",
        "/v1/unknown-events/accept",
        &page,
        &[command],
        body.as_bytes(),
    );
    let refusal: Value = serde_json::from_slice(&answer.body).expect("a problem");
    assert_eq!(
        (answer.status, &refusal["error"]),
        (403, &serde_json::json!("token_needed"))
    );
    assert_eq!(hubbed.texts(), before, "nothing is recorded");
}

/// A launch, an interrupt and a stop that carry the token of `api.json` are refused to the processes of
/// every session, and to a sender that the system does not name. A launch waits until each session that
/// runs is known, since any of them may have sent it, and an interrupt and a stop do not. The credential
/// of a page changes nothing of it for the processes of a session, which can have made itself a page while
/// it was not known. With it an interrupt and a stop of a sender that is gone are refused with the word to
/// send them again, and those that come through a program of another user are taken. While the setting
/// steer is off nothing is asked, as the door refuses all of them.
#[test]
fn a_launch_an_interrupt_and_a_stop_of_a_process_of_a_session_are_refused() {
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    let host = format!("127.0.0.1:{}", super::testing::PORT);
    for on in [true, false] {
        let (mut hubbed, _) = hubbed(on, None);
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        hubbed.hub.watch_with(harness as Arc<dyn Processes>);
        // Its hooks name no process, so nothing tells its processes from the person's.
        asks_by(&mut hubbed, None);
        let started = of_kind(&hubbed, "session.started");
        let session = started[0]["session"]
            .as_str()
            .expect("the session")
            .to_owned();
        let of = |command: &str| format!("/v1/sessions/{session}/{command}");
        let paths = [
            ("launch", "/v1/sessions".to_owned()),
            ("interrupt", of("interrupt")),
            ("stop", of("stop")),
        ];
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        let judged = |hubbed: &Hubbed, credential: &str, path: &str, whose| {
            let headers = [
                ("Host", host.as_str()),
                ("Authorization", credential),
                ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
            ];
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            let harnesses = hubbed.hub.asks_whose(&asked, b"")?;
            let answer = hubbed.hub.not_the_persons(&asked, b"", whose);
            Some((
                harnesses.len(),
                answer.map(|answer| {
                    assert_eq!(answer.status, 422, "{path}");
                    String::from_utf8_lossy(&answer.body).into_owned()
                }),
            ))
        };
        if !on {
            for (command, path) in &paths {
                let asked = judged(&hubbed, &token, path, Whose::NoSession);
                assert_eq!(asked, None, "{command}: the door refuses it");
            }
            continue;
        }
        for (command, path) in &paths {
            for credential in [&token, &page] {
                let asked = judged(&hubbed, credential, path, Whose::NoSession);
                let waits = asked.expect("it is asked").1.is_some_and(|words| {
                    let named = format!("does not know which process runs the session {session}");
                    words.contains(&named)
                });
                assert_eq!(
                    waits,
                    *command == "launch",
                    "{command}, while the session is not known"
                );
            }
        }
        // The next hook names the harness, and the person launches.
        post_by(
            &mut hubbed,
            30,
            4,
            "PostToolUse",
            r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{},"tool_response":{}"#,
            Some("41"),
        );
        let (known, _) = hubbed.hub.watched().harnesses()[0];
        assert_eq!(known.to_string(), session, "the premise");
        for (command, path) in &paths {
            for (whose, says) in [
                (Whose::NoSession, None),
                (
                    Whose::Untold(Untold::Gone),
                    Some("The system names no process that sent the "),
                ),
                (
                    Whose::Untold(Untold::Ended),
                    Some("The system names no process that sent the "),
                ),
                (
                    Whose::Untold(Untold::Bare),
                    Some("with the command hive in a terminal that no session started"),
                ),
                (
                    Whose::Untold(Untold::AnotherUsers),
                    Some("The system names no process that sent the "),
                ),
                (
                    Whose::Session(known, 41),
                    Some("comes from a process of a session, and only the person "),
                ),
            ] {
                for by_a_page in [false, true] {
                    let case = format!("{command} of {whose:?}, by a page: {by_a_page}");
                    let credential = if by_a_page { &page } else { &token };
                    let (harnesses, refused) =
                        judged(&hubbed, credential, path, whose).expect("it is asked");
                    assert_eq!(harnesses, 1, "{case}");
                    // A browser on another machine, whose stop is taken and whose launch is not.
                    let says = match whose {
                        Whose::Untold(why) if by_a_page && *command != "launch" => match why {
                            Untold::Gone | Untold::Ended => Some("Send it again."),
                            Untold::Bare => says,
                            _ => None,
                        },
                        _ => says,
                    };
                    match (says, refused) {
                        (None, None) => {}
                        (Some(says), Some(words)) => {
                            assert!(words.contains(says), "{case}: {words}");
                            assert!(words.contains(*command), "{case}: {words}");
                        }
                        (_, refused) => panic!("{case}: {refused:?}"),
                    }
                }
            }
        }
    }
}

/// A launch that waits for sessions that are not known names all of them in one answer. A hook that
/// names a harness after the system was asked whose a request is makes what it said old, and nothing
/// else that a session says does.
#[test]
fn a_launch_names_every_session_in_its_way_and_a_harness_named_since_the_question_is_seen() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let post = |hubbed: &mut Hubbed, seed: u8, session: &str, process: Option<&str>| {
        let (point, more) = if seed > 5 {
            let used =
                r#""tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{},"tool_response":{}"#;
            ("PostToolUse", used)
        } else {
            ("SessionStart", r#""source":"startup""#)
        };
        let input = format!(
            r#"{{"hook_event_name":"{point}","session_id":"{session}","prompt_id":"p-{session}","cwd":"/work/shop",{more}}}"#
        );
        let stamp = format!(
            "{}.{}",
            T0 + u64::from(seed),
            format!("{seed:02x}").repeat(16)
        );
        let token = hubbed.token.clone();
        let mut headers = vec![(STAMP, stamp.as_str())];
        headers.extend(process.map(|id| (HARNESS_PROCESS, id)));
        let input = input.as_bytes();
        let answer = hubbed.ask("POST", "/hooks/claude-code", &token, &headers, input);
        assert_eq!(answer.status, 200, "{session}");
    };
    for (seed, session, process) in [
        (1, "s1", None),
        (2, "s2", Some("42")),
        (3, "s3", None),
        (4, "s4", None),
    ] {
        post(&mut hubbed, seed, session, process);
    }
    let started: Vec<_> = (of_kind(&hubbed, "session.started").iter())
        .map(|started| started["session"].as_str().expect("a session").to_owned())
        .collect();
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let asked = Asked {
        method: "POST",
        path: "/v1/sessions",
        headers: &headers,
    };
    let against = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
    let refused = (hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession)).expect("a refusal");
    let words = String::from_utf8_lossy(&refused.body).into_owned();
    for (session, stands) in started.iter().zip([true, false, true, true]) {
        assert_eq!(words.contains(session), stands, "{session}: {words}");
    }
    assert!(!hubbed.hub.named_since(&asked, &against));
    post(&mut hubbed, 5, "s5", None);
    assert!(
        !hubbed.hub.named_since(&asked, &against),
        "a hook that names none"
    );
    post(&mut hubbed, 6, "s2", Some("42"));
    assert!(
        !hubbed.hub.named_since(&asked, &against),
        "a harness that was asked about"
    );
    post(&mut hubbed, 7, "s1", Some("41"));
    assert!(hubbed.hub.named_since(&asked, &against));
}

/// A session that Hive launches may begin after the system was asked whose a launch is. The record of its keeper
/// is read again before the launch is judged, so the system is asked once more, with the process of that session,
/// and the launch of the person is not refused for a session whose process is known.
#[test]
fn a_session_that_begins_after_the_question_holds_up_no_launch() {
    use crate::daemon::watch::{record_of, write_record};
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let home = Home::new("between").expect("a home of the test");
    hubbed.hub.home = Some(home.folder().to_path_buf());
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let asked = Asked {
        method: "POST",
        path: "/v1/sessions",
        headers: &headers,
    };
    let against = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
    assert!(against.is_empty(), "the premise");
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    assert!(
        !hubbed.hub.named_since(&asked, &against),
        "nothing names its process yet"
    );
    let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
    assert!(refused.is_some(), "a session that is not known");
    let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
    let session = serde_json::from_value(session).expect("the session");
    write_record(home.folder(), session, &record_of(41, Some(1)));
    assert!(hubbed.hub.named_since(&asked, &against));
    let again = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
    assert!(!hubbed.hub.named_since(&asked, &again));
    for (whose, goes) in [
        (Whose::NoSession, true),
        (Whose::Session(session, 41), false),
    ] {
        let refused = hubbed.hub.not_the_persons(&asked, b"", whose);
        assert_eq!(refused.is_none(), goes, "{whose:?}");
    }
}

/// The launches under way, as the test says them.
#[derive(Default)]
struct Beginning(Mutex<BTreeMap<SessionId, Begins>>);

impl Launches for Beginning {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn beginning(&self) -> BTreeMap<SessionId, Begins> {
        self.0.lock().expect("the launches of the test").clone()
    }
}

/// The person launches a second session while the launch of the first is under way. Before a keeper was handed what it
/// starts the first cannot have sent it. From then on the system is asked against that keeper too, so the launch of the
/// person goes and one from below the keeper is refused. Where the keeper is gone, and where the launch is over and
/// nothing named the harness, the first stands in the way as before.
#[test]
fn a_launch_under_way_holds_up_no_other_launch_and_sends_none() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed
        .hub
        .watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
    let launches = Arc::new(Beginning::default());
    hubbed
        .hub
        .launched_by(Arc::clone(&launches) as Arc<dyn Launches>);
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
    let session: SessionId = serde_json::from_value(session).expect("the session");
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
    let asked = Asked {
        method: "POST",
        path: "/v1/sessions",
        headers: &headers,
    };
    let begins = |begins: Option<Begins>| {
        let begins = begins.map(|begins| (session, begins));
        *launches.0.lock().expect("the launches of the test") = begins.into_iter().collect();
    };
    let is_refused = |whose| hubbed.hub.not_the_persons(&asked, b"", whose).is_some();
    let against = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
    assert!(
        against.is_empty() && is_refused(Whose::NoSession),
        "the premise"
    );
    begins(Some(Begins::NotYet));
    assert!(
        !hubbed.hub.named_since(&asked, &against),
        "nothing runs of it"
    );
    assert!(!is_refused(Whose::NoSession), "before its keeper");
    begins(Some(Begins::Under { id: 77, start: 1 }));
    assert!(
        hubbed.hub.named_since(&asked, &against),
        "its keeper is new"
    );
    let against = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
    let keeper = Held::Under(Process { id: 77, made: 1 });
    assert_eq!(against, [(session, keeper)]);
    assert!(!hubbed.hub.named_since(&asked, &against));
    assert!(!is_refused(Whose::NoSession), "under its keeper");
    assert!(
        is_refused(Whose::Session(session, 77)),
        "from below its keeper"
    );
    harness.0.store(true, Ordering::SeqCst);
    assert!(!hubbed.hub.named_since(&asked, &against));
    assert!(is_refused(Whose::NoSession), "its keeper is gone");
    harness.0.store(false, Ordering::SeqCst);
    begins(None);
    assert!(!hubbed.hub.named_since(&asked, &against));
    assert!(is_refused(Whose::NoSession), "its launch is over");
}

/// What the refusal of a launch says to do lets the launch through, in each case in which a session stands in its
/// way: one that nobody used since the daemon started is used once; one that went on while the daemon was down
/// stays unknown after its use, and is ended; one that is open nowhere any more is taken up again.
#[test]
fn what_a_refused_launch_says_to_do_lets_it_through() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let used = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{},"tool_response":{}"#;
    let (new, again) = (r#","source":"startup""#, r#","source":"resume""#);
    let ends = r#","reason":"prompt_input_exit""#;
    // The hooks of the one session, the process of its harness that each names, and whether it stands in the way
    // of a launch after it.
    type Hook<'a> = (&'a str, &'a str, Option<&'a str>, bool);
    let cases: [&[Hook<'_>]; 3] = [
        &[
            ("SessionStart", new, None, true),
            ("PostToolUse", used, Some("41"), false),
        ],
        &[
            ("SessionStart", new, Some("41"), false),
            ("SessionStart", again, None, true),
            ("PostToolUse", used, Some("41"), true),
            ("SessionEnd", ends, Some("41"), false),
        ],
        &[
            ("SessionStart", new, None, true),
            ("SessionStart", again, Some("42"), false),
        ],
    ];
    for (case, hooks) in cases.into_iter().enumerate() {
        let (mut hubbed, _) = hubbed(true, None);
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        hubbed.hub.watch_with(harness as Arc<dyn Processes>);
        let host = format!("127.0.0.1:{PORT}");
        let token = hubbed.token.clone();
        let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
        let asked = Asked {
            method: "POST",
            path: "/v1/sessions",
            headers: &headers,
        };
        for (n, (point, more, process, stands)) in (1_u8..).zip(hooks) {
            post_by(&mut hubbed, u64::from(n) * 10, n, point, more, *process);
            let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
            assert_eq!(refused.is_some(), *stands, "case {case}, the hook {n}");
        }
    }
}

/// After its start the daemon says of a refused launch that it still learns which sessions run, until a tick of
/// the ends took in what the harness keeps of its processes. From then on it says that a session has to be used,
/// and so it does from the start on where those records tell of no process, as on Linux and on macOS, and where
/// no importer reads them.
#[test]
fn a_refused_launch_says_whether_the_daemon_still_learns_which_sessions_run() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    for imports in [true, false] {
        let (mut hubbed, _) = hubbed(true, None);
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        hubbed.hub.watch_with(harness as Arc<dyn Processes>);
        hubbed.hub.importing("claude-code", imports);
        asks_by(&mut hubbed, None);
        let learns = |hubbed: &Hubbed| {
            let host = format!("127.0.0.1:{PORT}");
            let headers = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
            let asked = Asked {
                method: "POST",
                path: "/v1/sessions",
                headers: &headers,
            };
            let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
            let words = String::from_utf8_lossy(&refused.expect("a refusal").body).into_owned();
            let (soon, by_use) = (
                words.contains("it knows within two minutes"),
                words.contains("by its next hook: use it once"),
            );
            assert_ne!(soon, by_use, "{words}");
            soon
        };
        // The records are read on every system, and tell of a process on Windows alone.
        let soon = imports && cfg!(windows);
        assert_eq!(learns(&hubbed), soon, "imports: {imports}");
        let tick = |hubbed: &mut Hubbed| {
            if let Some(waiting) = hubbed.hub.lose_gone() {
                hubbed.hub.lost(waiting.kept_now());
            }
        };
        tick(&mut hubbed);
        assert_eq!(learns(&hubbed), soon, "a tick before the first look");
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
        assert_eq!(learns(&hubbed), soon, "a look that no tick took in");
        tick(&mut hubbed);
        assert!(!learns(&hubbed), "the records are taken in");
    }
}

/// Any live session may have written the file that declares the standing rules, so a confirmation of
/// them is refused while the watch knows no process of one of them, also where it knows the one that
/// asked and an answer to its item is taken. It is taken once each live one is known or ended.
#[test]
fn a_confirmation_is_refused_while_the_process_of_any_live_session_is_not_known() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let start = r#","source":"startup""#;
    for ends in [false, true] {
        let (mut hubbed, _) = hubbed(true, None);
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        hubbed.hub.watch_with(harness as Arc<dyn Processes>);
        asks_by(&mut hubbed, Some("41"));
        let raised = of_kind(&hubbed, "needs_you.raised");
        let item = raised[0]["data"]["id"].as_str().expect("an id");
        let answers = format!("/v1/inbox/{item}/answer");
        let host = format!("127.0.0.1:{}", super::testing::PORT);
        let token = hubbed.token.clone();
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ];
        let refused = |hubbed: &Hubbed, path: &str| {
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            let answer = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession)?;
            Some((
                answer.status,
                String::from_utf8_lossy(&answer.body).into_owned(),
            ))
        };
        let confirms = "/v1/inbox/rules/confirm";
        let moves = "/v1/project-moves";
        for path in [confirms, moves] {
            assert_eq!(refused(&hubbed, path), None, "the one session is known");
        }

        post_of("s2", &mut hubbed, 30, 4, "SessionStart", start, None);
        let started = of_kind(&hubbed, "session.started");
        let second = started[1]["session"].as_str().expect("the second session");
        for path in [confirms, moves] {
            let (status, words) = refused(&hubbed, path).expect("a refusal");
            assert_eq!(status, 422, "{words}");
            let named = format!("does not know which process runs the session {second}");
            assert!(words.contains(&named), "{words}");
        }
        assert_eq!(refused(&hubbed, &answers), None, "an answer to the first");

        if ends {
            let end = r#","reason":"other""#;
            post_of("s2", &mut hubbed, 40, 5, "SessionEnd", end, None);
        } else {
            let call = r#","tool_name":"Read","tool_use_id":"toolu_02","tool_input":{}"#;
            post_of("s2", &mut hubbed, 40, 5, "PreToolUse", call, Some("42"));
        }
        assert_eq!(refused(&hubbed, confirms), None, "the second ended: {ends}");
    }
}

/// The refusal of a decision names every session whose process is not known, so that the person sees to all of them
/// at once, and the web UI, which takes the decision meanwhile.
#[test]
fn the_refusal_of_a_decision_names_every_session_that_is_not_known_and_the_way_that_is_open() {
    use crate::daemon::holder::Whose;
    use crate::daemon::inbox::sender::{Commanded, Confirms, Persons, not_the_persons};
    use hive_core::finding::ProposalId;

    let (mut hubbed, _) = hubbed(false, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    let start = r#","source":"startup""#;
    post_of("s1", &mut hubbed, 0, 1, "SessionStart", start, Some("41"));
    post_of("s2", &mut hubbed, 30, 4, "SessionStart", start, None);
    post_of("s3", &mut hubbed, 35, 6, "SessionStart", start, None);
    let started = of_kind(&hubbed, "session.started");
    let of = |n: usize| started[n]["session"].as_str().expect("a session");

    let proposal = ProposalId::new(Timestamp::MIN, [5; RANDOM_BYTES]);
    let decides = Persons::Command(Commanded::Decide(proposal));
    let unheld = hubbed.hub.unheld(decides).expect("it is about sessions");
    let first = unheld.first().copied();
    let not = not_the_persons(Whose::NoSession, decides, first, None).expect("it is refused");
    let words = hubbed.hub.refusal_of(not, &decides, &unheld).message;
    for named in [
        of(1),
        of(2),
        "Only the person decides a proposal",
        "which process runs 2 sessions, ",
        "in the web UI, which hive open opens",
        "use it once, and then send it again",
    ] {
        assert!(words.contains(named), "{named}: {words}");
    }
    assert!(!words.contains(of(0)), "its process is known: {words}");

    // So does the refusal of a yes to what the log lost.
    let confirms = Persons::Confirms(Confirms::Losses);
    let not = not_the_persons(Whose::NoSession, confirms, first, None).expect("it is refused");
    let words = hubbed.hub.refusal_of(not, &confirms, &unheld).message;
    for named in [
        of(1),
        of(2),
        "Only the person accepts what is lost",
        "which process runs 2 sessions, ",
    ] {
        assert!(words.contains(named), "{named}: {words}");
    }
}

/// The processes of a system that started as long ago as the case says, whose harnesses all run.
struct StartedAgo(std::sync::Mutex<Option<std::time::Duration>>);

impl StartedAgo {
    /// The system that started `ago` milliseconds ago, or that does not say.
    fn of(ago: Option<u64>) -> Arc<Self> {
        let system = Self(std::sync::Mutex::new(None));
        system.now(ago);
        Arc::new(system)
    }

    /// From now on it started `ago` milliseconds ago.
    fn now(&self, ago: Option<u64>) {
        *self.0.lock().expect("the time of the case") = ago.map(std::time::Duration::from_millis);
    }
}

impl Processes for StartedAgo {
    fn process(&self, id: u32) -> Seen {
        Seen::Runs(Process { id, made: 1 })
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        Shown::Open
    }

    fn up_for(&self) -> Option<std::time::Duration> {
        *self.0.lock().expect("the time of the case")
    }
}

/// The process of a harness of which the system says what the case says.
struct SystemSays(std::sync::Mutex<Seen>, Shown);

impl SystemSays {
    /// From now on the system says `seen`.
    fn now(&self, seen: Seen) {
        *self.0.lock().expect("the word of the case") = seen;
    }
}

impl Processes for SystemSays {
    fn process(&self, _: u32) -> Seen {
        *self.0.lock().expect("the word of the case")
    }

    fn role(&self, _: Process) -> Role {
        Role::Harness
    }

    fn shown(&self, _: Process) -> Shown {
        self.1
    }
}

/// The time `ms` after the start of the case.
fn at(ms: u64) -> Timestamp {
    Timestamp::from_unix_millis((T0 + ms).try_into().expect("a time")).expect("a time")
}

/// Starts the daemon again: the watch of `hubbed` holds what the file of `home` says, and asks
/// `system`.
fn starts_again(
    hubbed: &Hubbed,
    home: &Home,
    system: &Arc<impl Processes + 'static>,
    clock: &SimulatedClock,
) {
    let (said, _lines) = crate::daemon::diagnostics::Diagnostics::new();
    let system = (
        Arc::clone(system) as Arc<dyn Processes>,
        Some(uuid::Uuid::from_u128(0x5a)),
    );
    *hubbed.hub.watched() =
        crate::daemon::watch::Watched::kept_in(home.folder(), system, clock, &said);
}

/// Whether a launch by a program that belongs to no session is refused now, and a prompt into the
/// one session. A rotation and the return to a session start one as well, and are judged as a launch is, and so
/// are the decision of a proposal, which any session may have sent, and a budget of the run of that session.
fn refused_to_nobody(hubbed: &Hubbed) -> (bool, bool) {
    use crate::daemon::holder::Whose;
    use crate::daemon::inbox::sender::{Commanded, Persons};
    use hive_api::contract::budgets::BudgetOf;
    use hive_api::contract::door::Asked;
    use hive_core::finding::ProposalId;
    use hive_core::id::AgentId;

    let started = of_kind(hubbed, "session.started");
    let session = started[0]["session"].as_str().expect("the session");
    let host = format!("127.0.0.1:{PORT}");
    let headers = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
    let refused = |path: &str| {
        let asked = Asked {
            method: "POST",
            path,
            headers: &headers,
        };
        // As the socket does, which has the records of the keepers read.
        hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
        let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
        refused.is_some()
    };
    let launch = refused("/v1/sessions");
    let one = session.parse().expect("an id");
    let agent = AgentId::new(Timestamp::MIN, [8; RANDOM_BYTES]);
    let proposal = ProposalId::new(Timestamp::MIN, [5; RANDOM_BYTES]);
    let holds_up = |persons| {
        let unheld = hubbed.hub.unheld(persons);
        unheld.is_some_and(|unheld| !unheld.is_empty())
    };
    for command in [
        Commanded::Launch,
        Commanded::Rotate(agent),
        Commanded::Continue(one),
        Commanded::Decide(proposal),
        Commanded::SkipAccount,
        Commanded::OrderAccounts,
    ] {
        assert_eq!(holds_up(Persons::Command(command)), launch, "{command:?}");
    }
    let run = started[0]["run"].as_str().expect("the run").parse();
    let place = BudgetOf::Run {
        run: run.expect("an id"),
    };
    assert_eq!(holds_up(Persons::Budget(Some(place))), launch, "a budget");
    (launch, refused(&format!("/v1/sessions/{session}/prompt")))
}

/// A session whose last event lies before the start of the system runs no more, so it holds up no
/// launch, whatever nobody knows of its process. One of a later event does, and so does each where
/// the system does not say when it started. A prompt into that session is refused in each case, as
/// before. The list of the sessions of which the person can say that they are over names it in each case, since it is in
/// the way of steer, and says whether it is in that of a launch.
#[test]
fn a_session_of_before_the_start_of_the_system_holds_up_no_launch() {
    let (mut hubbed, clock) = hubbed(true, None);
    // Its last event is 20 ms after the start of the case.
    asks_by(&mut hubbed, None);
    clock.set(at(600_000));
    // The daemon started a moment ago, so its watch heard of no session yet.
    let mut started = |ago: Option<u64>| {
        hubbed.hub.watch_with(StartedAgo::of(ago));
        let refused = refused_to_nobody(&hubbed);
        let token = hubbed.token.clone();
        let answer = hubbed.ask("GET", crate::daemon::paths::OVER, &token, &[], b"");
        let list: crate::daemon::hub::over::Listed =
            serde_json::from_slice(&answer.body).expect("a list");
        let held = list.hold_a_launch.map(|held| held.len());
        let said = (list.silents.sessions.len(), held);
        assert_eq!(said, (1, Some(refused.0.into())), "{ago:?}");
        refused
    };
    assert_eq!(started(None), (true, true), "the system does not say");
    assert_eq!(
        started(Some(700_000)),
        (true, true),
        "long before the session"
    );
    assert_eq!(started(Some(599_980)), (true, true), "at its last event");
    assert_eq!(
        started(Some(599_979)),
        (false, true),
        "after its last event"
    );
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_02","tool_input":{}"#;
    post_by(&mut hubbed, 599_990, 4, "PreToolUse", call, None);
    assert_eq!(refused_to_nobody(&hubbed), (true, true), "it went on since");
}

/// Some hooks write no event by which a session goes on, as the start of one under an id that the log
/// holds. The session runs all the same, so from such a hook on it holds up a launch, also where the
/// hook waited in the spool. One that was fired before the start of the system says nothing of now.
#[test]
fn a_session_that_a_hook_named_since_the_start_of_the_system_holds_up_a_launch() {
    let worker = r#","agent_id":"w1","agent_type":"Explore""#;
    for (point, more) in [
        ("SessionStart", r#","source":"startup""#),
        ("SessionStart", r#","source":"clear""#),
        ("SessionStart", r#","source":"compact""#),
        ("SubagentStart", worker),
        ("SubagentStop", worker),
    ] {
        for (fired, spooled, counts) in [
            (599_990, false, true),
            (599_990, true, true),
            (599_980, true, true),
            (599_979, true, false),
        ] {
            let case = format!("{point}{more}, fired at {fired}, of the spool: {spooled}");
            let (mut hubbed, clock) = hubbed(true, None);
            asks_by(&mut hubbed, None);
            clock.set(at(600_000));
            hubbed.hub.watch_with(StartedAgo::of(Some(20)));
            assert_eq!(refused_to_nobody(&hubbed), (false, true), "{case}: before");
            if spooled {
                spool(&mut hubbed, fired, 4, point, more, &Note::default());
            } else {
                post_by(&mut hubbed, fired, 4, point, more, None);
            }
            assert_eq!(refused_to_nobody(&hubbed), (counts, true), "{case}");
            // A tick forgets the hooks of the sessions that ended, and of no other.
            if let Some(waiting) = hubbed.hub.lose_gone() {
                hubbed.hub.lost(waiting.kept_now());
            }
            assert_eq!(refused_to_nobody(&hubbed), (counts, true), "{case}: a tick");
        }
    }
}

/// The start of the system that the daemon goes by is the earliest that it was told. A virtual machine
/// that was paused says that it ran for less than it did, and so does a system whose clock was set
/// forward. A session that ran before that and after it is none that ended with the system, so it holds
/// up a launch still. The daemon asks as it starts. What it was not told is lost: a pause before it
/// started leaves that session out until its next hook.
#[test]
fn a_pause_of_the_system_takes_no_session_for_one_that_ended_with_it() {
    let home = Home::new("launch-after-a-pause").expect("a home of the test");
    let (mut hubbed, clock) = hubbed(true, None);
    asks_by(&mut hubbed, None);
    clock.set(at(600_000));
    let system = StartedAgo::of(Some(600_000));
    starts_again(&hubbed, &home, &system, &clock);
    // It stood still for ten minutes but for a second.
    clock.set(at(1_200_000));
    system.now(Some(601_000));
    assert_eq!(refused_to_nobody(&hubbed), (true, true), "it runs still");
    assert_eq!(
        refused_to_nobody(&hubbed),
        (true, true),
        "at each question after it"
    );
    system.now(Some(1_300_000));
    assert_eq!(refused_to_nobody(&hubbed), (true, true), "an earlier start");
    system.now(Some(601_000));
    starts_again(&hubbed, &home, &system, &clock);
    assert_eq!(
        refused_to_nobody(&hubbed),
        (false, true),
        "a daemon that started after the pause"
    );
}

/// A session that Hive launched is told by the record of its keeper where the log takes it for one that
/// ended with the system, as after a pause that the daemon was not told of: what comes from there is
/// refused as the session's. So it is for a route that asks who sent a request.
#[test]
fn a_launched_session_that_counts_as_ended_with_the_system_is_told_by_its_keeper() {
    use hive_api::contract::door::Asked;
    use hive_api::contract::resource::Resource;
    use hive_api::server::Asking;

    use crate::daemon::parts::Serve;
    use crate::daemon::served::{Reply, Serving};

    /// Answers the routes of the findings by who sent the request.
    struct Asks;

    impl Serve for Asks {
        fn resources(&self) -> &'static [Resource] {
            &[Resource::Findings]
        }

        fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
            unreachable!("the test sends no request")
        }

        fn asks_sender(&self, _: &str) -> bool {
            true
        }
    }

    for (method, path) in [
        ("POST", "/v1/sessions"),
        ("POST", "/v1/account-order/skips"),
        ("POST", "/v1/account-order"),
        ("GET", "/v1/findings"),
    ] {
        let (mut hubbed, clock) = hubbed(true, None);
        let home = Home::new("launch-by-a-keeper").expect("a home of the test");
        hubbed.hub.home = Some(home.folder().to_path_buf());
        asks_by(&mut hubbed, None);
        clock.set(at(600_000));
        hubbed.hub.watch_with(StartedAgo::of(Some(10)));
        let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
        let session = serde_json::from_value(session).expect("the session");
        let record = crate::daemon::watch::record_of(41, Some(1));
        crate::daemon::watch::write_record(home.folder(), session, &record);
        let host = format!("127.0.0.1:{PORT}");
        let headers = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
        let asked = Asked {
            method,
            path,
            headers: &headers,
        };
        (hubbed.hub).serving_in_place_of_the_server(Box::new(Asks));
        hubbed.hub.serving_resource(Box::new(Orders));
        let harnesses = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
        let named: Vec<_> = harnesses.iter().map(|(session, _)| *session).collect();
        assert_eq!(named, [session], "{path}: the climb looks for its process");
    }
}

/// After a start of the daemon a session that Hive launched is told by the record of its keeper, whatever a
/// request is for that only the person makes: what it left running gets no code, no page and no conversation, and
/// answers for no other session. Each question is the first of its hub, as one look at the records is kept.
#[test]
fn every_question_of_whose_a_request_is_asks_the_records_of_the_keepers() {
    use hive_api::contract::door::Asked;

    let home = Home::new("asked-by-a-keeper").expect("a home of the test");
    let another = SessionId::new(at(0), [7; RANDOM_BYTES]);
    let record = crate::daemon::watch::record_of(41, Some(1));
    for (method, path) in [
        ("POST", "/v1/codes".to_owned()),
        ("POST", "/v1/open".to_owned()),
        ("GET", "/v1/titles".to_owned()),
        ("GET", format!("/v1/transcripts/{another}")),
        ("POST", "/v1/inbox/rules/confirm".to_owned()),
        ("POST", "/v1/sessions".to_owned()),
        ("POST", "/v1/budgets".to_owned()),
        ("POST", "/v1/unknown-events/accept".to_owned()),
        ("POST", format!("/v1/sessions/{another}/interrupt")),
        ("POST", format!("/v1/sessions/{another}/stop")),
        ("POST", format!("/v1/sessions/{another}/prompt")),
    ] {
        let (mut hubbed, _) = hubbed(true, None);
        let runs = Seen::Runs(Process { id: 41, made: 1 });
        let system = SystemSays(std::sync::Mutex::new(runs), Shown::Open);
        hubbed.hub.watch_with(Arc::new(system));
        hubbed.hub.home = Some(home.folder().to_path_buf());
        asks_by(&mut hubbed, None);
        let session = of_kind(&hubbed, "session.started")[0]["session"].clone();
        let run = of_kind(&hubbed, "session.started")[0]["run"].clone();
        let session = serde_json::from_value(session).expect("the session");
        crate::daemon::watch::write_record(home.folder(), session, &record);
        let token = hubbed.token.clone();
        let body = if path == "/v1/open" {
            let made = hubbed.ask("POST", "/v1/codes", &token, &[], b"");
            assert_eq!(made.status, 201, "a code of the person");
            let made: Value = serde_json::from_slice(&made.body).expect("the code");
            serde_json::json!({ "code": made["code"] })
                .to_string()
                .into_bytes()
        } else if path == "/v1/budgets" {
            let place = serde_json::json!({ "kind": "run", "run": run });
            serde_json::json!({ "place": place, "cap": 1, "unit": "money" })
                .to_string()
                .into_bytes()
        } else {
            Vec::new()
        };
        let host = format!("127.0.0.1:{PORT}");
        let asked = Asked {
            method,
            path: &path,
            headers: &[("Host", host.as_str()), ("Authorization", token.as_str())],
        };
        let against = hubbed.hub.asks_whose(&asked, &body);
        let against = against.unwrap_or_else(|| panic!("{path}: it is asked"));
        let named: Vec<_> = against.iter().map(|(session, _)| *session).collect();
        assert_eq!(named, [session], "{path}: the climb looks for its process");
    }
}

/// After a start of the daemon a session that the file of the home holds under a process that runs
/// holds up no launch before its next hook, since a launch from there is found and refused. A
/// prompt into it is refused until then. It holds up a launch where that process is gone, where its id
/// names another one by now, and where the system does not say.
#[test]
fn a_session_that_the_home_holds_under_a_process_that_runs_holds_up_no_launch() {
    let home = Home::new("launch-by-the-file").expect("a home of the test");
    let (mut hubbed, clock) = hubbed(true, None);
    let runs = |made| Seen::Runs(Process { id: 41, made });
    let system = Arc::new(SystemSays(std::sync::Mutex::new(runs(1)), Shown::Open));
    starts_again(&hubbed, &home, &system, &clock);
    asks_by(&mut hubbed, Some("41"));
    assert_eq!(
        refused_to_nobody(&hubbed),
        (false, false),
        "a hook named it"
    );
    starts_again(&hubbed, &home, &system, &clock);
    assert_eq!(refused_to_nobody(&hubbed), (false, true), "the file alone");
    let held = hubbed.hub.watched().harnesses();
    assert_eq!(held.len(), 1, "what comes from there is told: {held:?}");
    for (case, seen) in [
        ("its process is gone", Seen::Gone),
        ("another process has its id", runs(2)),
        ("the system does not answer", Seen::Unanswered),
        ("the system refuses the question", Seen::Refused),
    ] {
        system.now(seen);
        assert_eq!(refused_to_nobody(&hubbed), (true, true), "{case}");
        system.now(runs(1));
        assert_eq!(refused_to_nobody(&hubbed), (false, true), "{case}: before");
    }
}

/// A confirmation of the standing rules waits for the two kinds of session that hold up no launch as well:
/// one that the file of the home holds under a process that runs, and one whose last event lies before the
/// start of the system. A launch goes through meanwhile, and is held up only by one that may have sent it.
/// The confirmation is taken once a hook named the process of each, whichever comes first.
#[test]
fn a_confirmation_waits_for_the_sessions_that_hold_up_no_launch_too() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let refused = |hubbed: &Hubbed, path: &str| {
        let host = format!("127.0.0.1:{PORT}");
        let headers = [("Host", host.as_str()), ("Authorization", &hubbed.token)];
        let asked = Asked {
            method: "POST",
            path,
            headers: &headers,
        };
        // As the socket does, which has the records of the keepers read.
        hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
        let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession)?;
        Some(String::from_utf8(refused.body).expect("a problem is text"))
    };
    let (launch, confirms) = ("/v1/sessions", "/v1/inbox/rules/confirm");
    let start = r#","source":"startup""#;
    let call = r#","tool_name":"Read","tool_use_id":"toolu_02","tool_input":{}"#;
    for order in [[0, 1], [1, 0]] {
        let home = Home::new("confirm-by-the-file").expect("a home of the test");
        let (mut hubbed, clock) = hubbed(true, None);
        let system = StartedAgo::of(None);
        starts_again(&hubbed, &home, &system, &clock);
        // No hook names a process of the first, and the file of the home holds the other.
        post_of("s2", &mut hubbed, 0, 1, "SessionStart", start, None);
        post_of("s1", &mut hubbed, 20, 2, "SessionStart", start, Some("41"));
        let started = of_kind(&hubbed, "session.started");
        let unknown = [0, 1].map(|n: usize| {
            let session = started[n]["session"].as_str().expect("a session");
            format!("does not know which process runs the session {session}")
        });
        let named = |said: Option<String>, of: &str| said.is_some_and(|said| said.contains(of));
        // The daemon starts again. The system does not say when it started, and then that it started between
        // the last events of the two.
        clock.set(at(600_000));
        starts_again(&hubbed, &home, &system, &clock);
        assert!(
            named(refused(&hubbed, launch), &unknown[0]),
            "it may run still"
        );
        system.now(Some(599_990));
        starts_again(&hubbed, &home, &system, &clock);
        assert_eq!(refused(&hubbed, launch), None, "neither may have sent it");
        assert!(refused(&hubbed, confirms).is_some(), "neither is known");

        let hooks = [("s2", 3, "42"), ("s1", 4, "41")];
        for n in order {
            let (session, seed, process) = hooks[n];
            let by = Some(process);
            post_of(session, &mut hubbed, 599_995, seed, "PreToolUse", call, by);
            let said = refused(&hubbed, confirms);
            if n == order[0] {
                assert!(named(said, &unknown[order[1]]), "{order:?}: one is left");
            } else {
                assert_eq!(said, None, "{order:?}: each is known");
            }
            assert_eq!(refused(&hubbed, launch), None, "{order:?}: a launch");
        }
    }
}

/// A session with more rights than the daemon, which the file of the home holds, launches nothing: what
/// it sends reads as nobody's, and is refused as the session's as long as the watch says that one with
/// more rights runs. The watch learns that from the answer of the system after a start. Where the
/// system did not answer then, or did not say whether it shows the environment, the session holds up the
/// launch itself, until the next tick asked.
#[test]
fn a_session_with_more_rights_launches_nothing_while_the_system_did_not_answer_of_it() {
    use crate::daemon::harness::Around;
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    let home = Home::new("launch-with-more-rights").expect("a home of the test");
    let (mut hubbed, clock) = hubbed(true, None);
    let runs = Seen::Runs(Process { id: 41, made: 1 });
    let system = Arc::new(SystemSays(std::sync::Mutex::new(runs), Shown::Closed));
    starts_again(&hubbed, &home, &system, &clock);
    asks_by(&mut hubbed, Some("41"));
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let refused = |hubbed: &Hubbed| {
        let headers = [("Host", host.as_str()), ("Authorization", token.as_str())];
        let asked = Asked {
            method: "POST",
            path: "/v1/sessions",
            headers: &headers,
        };
        let whose = Whose::Unplaced(Untold::Gone, Around::Unread);
        let refused = hubbed.hub.not_the_persons(&asked, b"", whose);
        refused.map(|answer| String::from_utf8(answer.body).expect("a problem is text"))
    };
    let not_known = |words: &str| words.contains("does not know which process runs the session");
    assert!(
        refused(&hubbed).is_some_and(|words| !not_known(&words)),
        "a hook named it"
    );
    starts_again(&hubbed, &home, &system, &clock);
    assert!(
        refused(&hubbed).is_some_and(|words| !not_known(&words)),
        "the system answered at the start"
    );
    system.now(Seen::Unanswered);
    starts_again(&hubbed, &home, &system, &clock);
    system.now(runs);
    let words = refused(&hubbed);
    assert!(
        words.as_deref().is_some_and(not_known),
        "it did not answer at the start: {words:?}"
    );
    hubbed.hub.watched().look(|_| false);
    assert!(
        refused(&hubbed).is_some_and(|words| !not_known(&words)),
        "a tick asked"
    );
    // It answers of the process, and the question of its environment fails.
    let unsaid = Arc::new(SystemSays(std::sync::Mutex::new(runs), Shown::Unsaid));
    starts_again(&hubbed, &home, &unsaid, &clock);
    let words = refused(&hubbed);
    assert!(words.as_deref().is_some_and(not_known), "{words:?}");
}

/// A session can write the file that declares the standing rules, and can have made itself a page while
/// it was not known. So its own confirmation of them is refused with the credential of that page too,
/// and one of a sender that is gone is to be sent again. The person's page confirms them, also while
/// the process of a live session is not known, as the refusal of the command line sends them there.
#[test]
fn a_session_confirms_no_rules_of_its_own_with_the_credential_of_a_page() {
    use crate::daemon::holder::{Untold, Whose};
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    hubbed.hub.watch_with(harness as Arc<dyn Processes>);
    asks_by(&mut hubbed, Some("41"));
    let (known, _) = hubbed.hub.watched().harnesses()[0];
    let start = r#","source":"startup""#;
    post_of("s2", &mut hubbed, 30, 4, "SessionStart", start, None);
    let host = format!("127.0.0.1:{PORT}");
    let judged = |credential: &str, whose| {
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", credential),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ];
        let asked = Asked {
            method: "POST",
            path: "/v1/inbox/rules/confirm",
            headers: &headers,
        };
        let against = hubbed.hub.asks_whose(&asked, b"").expect("it is asked");
        assert_eq!(against.len(), 1, "the one harness that is known");
        let refused = hubbed.hub.not_the_persons(&asked, b"", whose)?;
        assert_eq!(refused.status, 422);
        Some(String::from_utf8_lossy(&refused.body).into_owned())
    };
    let own = judged(&hubbed.page, Whose::Session(known, 41)).expect("a refusal");
    assert!(
        own.contains("a process of a session, and only the person confirms"),
        "{own}"
    );
    let gone = judged(&hubbed.page, Whose::Untold(Untold::Gone)).expect("a refusal");
    assert!(
        gone.contains("confirmation") && gone.contains("Send it again."),
        "{gone}"
    );
    let typed = judged(&hubbed.token, Whose::NoSession).expect("a refusal");
    assert!(
        typed.contains("in the web UI, which hive open opens"),
        "{typed}"
    );
    assert_eq!(
        judged(&hubbed.page, Whose::NoSession),
        None,
        "the way that it names"
    );
}

/// An agent runs as the person's user and can read the token of `api.json`. With it a process of a session
/// rotates no agent and goes on with no session, its own or another, since both can give the next session a
/// prompt. The person does both, but where the watch knows no process of the session that the rotation ends:
/// then nothing tells that session from the person.
#[test]
fn a_process_of_a_session_rotates_no_agent_and_goes_on_with_no_session() {
    use crate::daemon::holder::Whose;
    use hive_api::contract::door::Asked;

    let (mut hubbed, _) = hubbed(true, None);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    (hubbed.hub).watch_with(harness as Arc<dyn Processes>);
    asks_by(&mut hubbed, Some("41"));
    let raised = of_kind(&hubbed, "needs_you.raised");
    let id = |of: &str| raised[0][of].as_str().expect("an id").to_owned();
    let host = format!("127.0.0.1:{}", super::testing::PORT);
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.token.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let rotates = format!("/v1/agents/{}/rotate", id("agent"));
    let continues = format!("/v1/sessions/{}/continue", id("session"));
    let asked = |path| Asked {
        method: "POST",
        path,
        headers: &headers,
    };
    let (session, _) = hubbed.hub.watched().harnesses()[0];
    for path in [&rotates, &continues] {
        let asks = hubbed.hub.asks_whose(&asked(path), b"{}");
        assert!(asks.is_some(), "{path}: the system is asked whose it is");
        let refused = (hubbed.hub)
            .not_the_persons(&asked(path), b"{}", Whose::Session(session, 41))
            .expect("a session is refused");
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert_eq!(refused.status, 422, "{path}: {words}");
        let named = format!("the process 41, which runs the session {session}");
        assert!(words.contains(&named), "{path}: {words}");
        let persons = (hubbed.hub).not_the_persons(&asked(path), b"{}", Whose::NoSession);
        assert!(persons.is_none(), "{path}: the person is refused");
    }
    hubbed.hub.watched().let_go(session);
    for path in [&rotates, &continues] {
        let refused = (hubbed.hub).not_the_persons(&asked(path), b"{}", Whose::NoSession);
        let refused = refused.expect("nothing tells the session from the person");
        let words = String::from_utf8_lossy(&refused.body).into_owned();
        assert!(
            words.contains("does not know which process"),
            "{path}: {words}"
        );
    }
}

/// The processes of a session that the person takes up again: the harness of the process 41 runs until
/// the case says that it is gone, and every other process runs a program that is no harness.
struct TakenUpAgain(Harness);

impl Processes for TakenUpAgain {
    fn process(&self, id: u32) -> Seen {
        if id == 41 {
            self.0.process(id)
        } else {
            Seen::Runs(Process { id, made: 2 })
        }
    }

    fn role(&self, process: Process) -> Role {
        if process.id == 41 {
            Role::Harness
        } else {
            Role::Other
        }
    }

    fn shown(&self, process: Process) -> Shown {
        self.0.shown(process)
    }
}

/// A session that a harness ran whose process the watch knew goes on in another process, of which no hook says
/// that it is a harness: one that names no process, or one that `node` runs. Nothing tells that process from the
/// person's, so its answer and its prompt are refused, at once and after any number of ticks, whether the first
/// harness reported the end of the session, just went, or still runs. So it is where the second harness starts
/// the session that ended anew, under its old id. The record of the first one names the session all the while,
/// as Claude Code leaves it where the process was killed.
#[test]
fn a_session_taken_up_again_by_a_process_that_no_hook_knows_answers_nothing_as_the_person() {
    use hive_api::contract::door::Asked;

    let post = |hubbed: &mut Hubbed,
                ms: u64,
                prompt: &str,
                (point, more): (&str, &str),
                process: Option<&str>| {
        let input = format!(
            r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"{prompt}","cwd":"/work/shop"{more}}}"#
        );
        let stamp = format!("{}.{}", T0 + ms, format!("{ms:02x}").repeat(16));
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
    };
    for ((ended, runs, again), second) in [
        (true, false, "resume"),
        (false, false, "resume"),
        (true, true, "resume"),
        (false, true, "resume"),
        (true, false, "startup"),
        (true, true, "startup"),
    ]
    .into_iter()
    .flat_map(|first| [(first, None), (first, Some("42"))])
    {
        let case = format!("ended: {ended}, the first runs: {runs}, {again} in {second:?}");
        let (mut hubbed, clock) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        let processes = Arc::new(TakenUpAgain(Harness(AtomicBool::new(false))));
        (hubbed.hub).watch_with(Arc::clone(&processes) as Arc<dyn Processes>);
        clock.advance(ms(1_000));
        let start = |source: &str| format!(r#","source":"{source}""#);
        post(
            &mut hubbed,
            0,
            "p1",
            ("SessionStart", &start("startup")),
            Some("41"),
        );
        let (first, _) = hubbed.hub.watched().harnesses()[0];
        assert!(hubbed.hub.watched().knows(first), "{case}: the premise");
        if ended {
            let reason = r#","reason":"other""#;
            post(&mut hubbed, 10, "p1", ("SessionEnd", reason), Some("41"));
        }
        processes.0.0.store(!runs, Ordering::SeqCst);
        post(
            &mut hubbed,
            20,
            "p2",
            ("SessionStart", &start(again)),
            second,
        );
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        post(&mut hubbed, 30, "p2", ("PreToolUse", call), second);
        let request = r#","tool_name":"Bash","tool_input":{}"#;
        post(
            &mut hubbed,
            40,
            "p2",
            ("PermissionRequest", request),
            second,
        );
        let raised = of_kind(&hubbed, "needs_you.raised");
        // The inbox raises no item of a session whose end was reported, also where it goes on.
        assert!(ended || raised.len() == 1, "{case}");
        let items = raised
            .iter()
            .map(|item| item["data"]["id"].as_str().expect("an id"));
        let started = of_kind(&hubbed, "session.started");
        let session = started[0]["session"].as_str().expect("the session");
        let commands: Vec<String> = items
            .map(|item| format!("/v1/inbox/{item}/answer"))
            .chain([format!("/v1/sessions/{session}/prompt")])
            .collect();
        let host = format!("127.0.0.1:{}", super::testing::PORT);
        let token = hubbed.token.clone();
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", token.as_str()),
            ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
        ];
        for ticks in 0..4 {
            for path in commands
                .iter()
                .chain(&["/v1/inbox/rules/confirm", "/v1/project-moves"].map(str::to_owned))
            {
                let asked = Asked {
                    method: "POST",
                    path,
                    headers: &headers,
                };
                let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
                let words =
                    refused.map(|answer| String::from_utf8_lossy(&answer.body).into_owned());
                let named = format!("does not know which process runs the session {session}");
                assert!(
                    words.as_ref().is_some_and(|words| words.contains(&named)),
                    "{path}, {case}, after {ticks} ticks: {words:?}"
                );
            }
            let record = hive_claude::sessions::Record {
                pid: 41,
                session: hive_core::id::ExternalId::from_reported("s1").expect("an id"),
                proc_start: 1,
                domain: format!("{}:sample-node", hive_claude::sessions::SYSTEM),
                folder: None,
                version: None,
                updated_ms: Some(i64::try_from(T0 + 45).expect("a time")),
            };
            hubbed.hub.looked(crate::daemon::quiet::Look {
                harness: "claude-code".to_owned(),
                grown: BTreeSet::new(),
                found: BTreeSet::new(),
                left: BTreeSet::new(),
                began: clock.now(),
                ended: clock.now(),
                whole: true,
                is_cut: false,
                records: hive_claude::sessions::Read {
                    records: vec![record],
                    ..hive_claude::sessions::Read::default()
                },
            });
            if let Some(waiting) = hubbed.hub.lose_gone() {
                hubbed.hub.lost(waiting.kept_now());
            }
        }
        let lost = of_kind(&hubbed, "session.ended")
            .iter()
            .any(|end| end["data"]["cause"]["kind"] == "lost");
        assert!(
            !lost,
            "{case}: the end of the first process is taken for that of the session"
        );
        // The person takes it up in a harness that is known, and is asked of nothing more.
        processes.0.0.store(false, Ordering::SeqCst);
        post(
            &mut hubbed,
            50,
            "p2",
            ("SessionStart", &start("resume")),
            Some("41"),
        );
        for path in &commands {
            let asked = Asked {
                method: "POST",
                path,
                headers: &headers,
            };
            let refused = hubbed.hub.not_the_persons(&asked, b"", Whose::NoSession);
            assert!(refused.is_none(), "{path}, {case}: the person is asked");
        }
    }
}

/// A command from a process that the climb did not place is taken, and the diagnostics say so, and so is
/// one of a page whose sender the system does not name. A refused one and one that was placed are not said.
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
        let refused = hubbed.hub.not_the_persons(&asked, b"", whose);
        assert_eq!(refused.map(|answer| answer.status), status, "{whose:?}");
        let said = said.taken();
        assert!(said.contains(line), "{whose:?}: {said}");
        assert_eq!(said.is_empty(), line.is_empty(), "{whose:?}: {said}");
    }
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", hubbed.page.as_str()),
        ("Hive-Command", "019af463-8f9b-7000-8000-0000000000a1"),
    ];
    let by_a_page = Asked {
        headers: &headers,
        ..asked
    };
    for (whose, status, line) in [
        (Whose::Untold(Untold::AnotherUsers), None, item.as_str()),
        (Whose::Untold(Untold::Hidden), None, item.as_str()),
        (Whose::Unplaced(Untold::Gone, Around::Unread), None, ""),
        (Whose::NoSession, None, ""),
        (Whose::Untold(Untold::Gone), Some(422), ""),
    ] {
        let refused = hubbed.hub.not_the_persons(&by_a_page, b"", whose);
        assert_eq!(refused.map(|answer| answer.status), status, "{whose:?}");
        let said = said.taken();
        assert!(said.contains(line), "by a page, {whose:?}: {said}");
        assert_eq!(
            said.is_empty(),
            line.is_empty(),
            "by a page, {whose:?}: {said}"
        );
    }
    // A program of another user is taken with a page and said, but while a session runs with more rights than
    // the daemon: it is refused then, and the line would say that it was taken.
    let (asker, _) = hubbed.hub.watched().harnesses()[0];
    let more = Arc::new(WithMoreRights(Harness(AtomicBool::new(false))));
    *hubbed.hub.watched() = crate::daemon::watch::Watched::new(more);
    (hubbed.hub.watched()).watch(&[asker], 41, Timestamp::MIN);
    let refused =
        (hubbed.hub).not_the_persons(&by_a_page, b"", Whose::Untold(Untold::AnotherUsers));
    assert_eq!(refused.map(|answer| answer.status), Some(422));
    assert_eq!(said.taken(), "", "a refused one of a page");
    // A command that is refused for another reason was not taken, and the line would say that it was.
    hubbed.hub.watched().let_go(asker);
    let refused =
        (hubbed.hub).not_the_persons(&asked, b"", Whose::Unplaced(Untold::Gone, Around::Silent));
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
    let (mut hubbed, clock) = hubbed(true, None);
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
    // The harness goes after it asked.
    clock.advance(ms(30));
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

/// The person took a session up again while the daemon was down, so the start waited in the spool and named no
/// process. Its harness asks for a permission and the person is away. An hour without a word ends no such
/// session and takes no item out of the inbox while the harness runs, in a new process or in the one that ran the
/// session before. Once it runs no more, the silence ends the session and withdraws the item with it.
#[test]
fn an_hour_without_a_word_withdraws_no_item_of_a_harness_that_runs() {
    for process in ["43", "41"] {
        let harness = Arc::new(Harness(AtomicBool::new(false)));
        let (mut hubbed, clock) = hubbed(true, None);
        hubbed
            .hub
            .watch_with(Arc::clone(&harness) as Arc<dyn Processes>);
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        let request = r#","tool_name":"Bash","tool_input":{}"#;
        for (seed, point, more, process) in [
            (1, "SessionStart", r#","source":"startup""#, Some("41")),
            (2, "SessionStart", r#","source":"resume""#, None),
            (3, "PreToolUse", call, Some(process)),
            (4, "PermissionRequest", request, Some(process)),
        ] {
            let at = u64::from(seed) * 10;
            post_by(&mut hubbed, at, seed, point, more, process);
        }
        assert_eq!(of_kind(&hubbed, "needs_you.raised").len(), 1, "{process}");
        let look = |grown: &[&str], clock: &SimulatedClock| crate::daemon::quiet::Look {
            harness: "claude-code".to_owned(),
            left: BTreeSet::new(),
            grown: grown.iter().map(|id| (*id).to_owned()).collect(),
            found: BTreeSet::new(),
            began: clock.now(),
            ended: clock.now(),
            whole: true,
            is_cut: false,
            records: hive_claude::sessions::Read::default(),
        };
        let ticks = |hubbed: &mut Hubbed| {
            if let Some(waiting) = hubbed.hub.lose_gone() {
                hubbed.hub.lost(waiting.kept_now());
            }
            if let Some(waiting) = hubbed.hub.lose_quiet() {
                hubbed.hub.lost_quiet(waiting.kept_now());
            }
        };
        hubbed.hub.looked(look(&["s1"], &clock));
        for hour in 1..4 {
            clock.advance(ms(61 * 60_000));
            hubbed.hub.looked(look(&[], &clock));
            ticks(&mut hubbed);
            for kind in ["session.ended", "needs_you.withdrawn"] {
                let written = of_kind(&hubbed, kind);
                assert!(
                    written.is_empty(),
                    "the harness {process} runs and waits, hour {hour}: {written:?}"
                );
            }
        }
        let (session, _) = hubbed.hub.watched().harnesses()[0];
        assert!(!hubbed.hub.watched().knows(session), "{process}: a silence");
        harness.0.store(true, Ordering::SeqCst);
        ticks(&mut hubbed);
        let ended = of_kind(&hubbed, "session.ended");
        assert_eq!(ended.len(), 1, "{process}: {ended:?}");
        assert_eq!(ended[0]["data"]["cause"]["kind"], "lost");
        let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
        assert_eq!(withdrawn.len(), 1, "{process}: {withdrawn:?}");
        assert_eq!(withdrawn[0]["data"]["cause"], ended[0]["id"]);
    }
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
        // The harness asks nobody for what a rule refused, so the session waits only where an item asks.
        let requested = of_kind(&hubbed, "permission.requested").swap_remove(0);
        let session = requested["session"].as_str().expect("a session");
        let session = session.parse().expect("the id of a session");
        let projections = hubbed.hub.projections();
        let state = super::one_of::<Activity>(&projections)
            .moved(session)
            .map(|state| state.state);
        assert_eq!(
            state == Some(activity::State::Waiting),
            raises == 1,
            "{case}: {state:?}"
        );
    }
}

/// The item of a request says which rule holds the call and why, whether the rule held the call as it
/// was about to run or the request itself. A call that no rule holds has no such words, and neither
/// has one that a daemon held before its start, which knows no reason. The log holds the reason of
/// none.
#[test]
fn the_item_of_a_held_call_says_which_rule_holds_it_and_why() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let why = "the person looks at each command";
    let asks = "A session asks for the permission to use the tool";
    let held = format!("The rule ruled leaves the call to you, for this reason: {why}");
    for (case, point, tool, again, words, question) in [
        (
            "the call",
            Point::ToolAboutToRun,
            "Bash",
            false,
            Some("{}"),
            format!("{asks} Bash.\n{held}\nThis is the call:\n{{}}"),
        ),
        (
            "the call without its words",
            Point::ToolAboutToRun,
            "Bash",
            false,
            None,
            format!(
                "{asks} Bash. Hive does not hold what it would do with the tool, so it can be refused here and not allowed: read it, and allow it, in the session itself.\n{held}"
            ),
        ),
        (
            "the request",
            Point::PermissionRequested,
            "Bash",
            false,
            Some("{}"),
            format!("{asks} Bash.\n{held}\nThis is the call:\n{{}}"),
        ),
        (
            "another tool",
            Point::ToolAboutToRun,
            "Read",
            false,
            Some("{}"),
            format!("{asks} Read, for this call:\n{{}}"),
        ),
        (
            "after a start",
            Point::ToolAboutToRun,
            "Bash",
            true,
            Some("{}"),
            format!("{asks} Bash, for this call:\n{{}}"),
        ),
    ] {
        let home = Home::new("inbox-held").expect("a home of the test");
        let sanitizer: Arc<dyn Sanitizer> = Arc::new(Clean);
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, Some(sanitizer));
        let act = Act::Hold {
            reason: why.to_owned(),
        };
        let rules = one_rule(&home, "ruled", point, Some("Bash"), act);
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        let call = format!(r#","tool_name":"{tool}","tool_use_id":"toolu_01","tool_input":{{}}"#);
        post_stating(&mut hubbed, 10, 2, "PreToolUse", &call, tested);
        if again {
            super::lock(&hubbed.hub.viewed).holds = Holds::default();
        }
        if point == Point::ToolAboutToRun {
            asked_on_the_stream(&mut hubbed, 0, words);
        } else {
            let request = format!(r#","tool_name":"{tool}","tool_input":{{}}"#);
            post_stating(&mut hubbed, 20, 3, "PermissionRequest", &request, tested);
        }
        let more = r#","tool_name":"Glob","tool_use_id":"toolu_02","tool_input":{}"#;
        post_stating(&mut hubbed, 30, 4, "PreToolUse", more, tested);
        let raised = of_kind(&hubbed, "needs_you.raised");
        assert_eq!(raised.len(), 1, "{case}");
        for text in hubbed.texts() {
            assert!(!text.contains(why), "{case}: {text}");
        }
        let shown = references(&raised[0]);
        let store = hubbed.hub.into_store().expect("the store");
        let body = store.get(&shown[0]).expect("a body");
        assert_eq!(String::from_utf8(body).expect("words"), question, "{case}");
    }
}

/// Two calls wait at once and both are asked for. Each question says the reason of its own call or
/// none, in whatever order they came. A hook's request names no call, so a hold of the request
/// itself reaches its item, and a hold of the call alone does not.
#[test]
fn each_question_says_the_reason_of_its_own_call_or_none() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let (run, ask) = (Point::ToolAboutToRun, Point::PermissionRequested);
    let why = "the person looks at each command";
    for (at, streamed, calls, order, says) in [
        (run, true, ["Bash", "Read"], [1, 0], [false, true]),
        (run, true, ["Read", "Bash"], [0, 1], [false, true]),
        (run, true, ["Read", "Bash"], [1, 0], [true, false]),
        (run, true, ["Bash", "Bash"], [0, 1], [true, true]),
        (ask, false, ["Bash", "Read"], [0, 1], [true, false]),
        (ask, false, ["Read", "Bash"], [0, 1], [false, true]),
        (run, false, ["Bash", "Read"], [0, 1], [false, false]),
    ] {
        let case = format!("{at:?}, on the stream: {streamed}, {calls:?} {order:?}");
        let home = Home::new("inbox-held-two").expect("a home of the test");
        let sanitizer: Arc<dyn Sanitizer> = Arc::new(Clean);
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, Some(sanitizer));
        let act = Act::Hold {
            reason: why.to_owned(),
        };
        let rules = one_rule(&home, "ruled", at, Some("Bash"), act);
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        for (n, tool) in (2_u8..).zip(calls) {
            let call =
                format!(r#","tool_name":"{tool}","tool_use_id":"toolu_0{n}","tool_input":{{}}"#);
            post_stating(
                &mut hubbed,
                10 + u64::from(n),
                n,
                "PreToolUse",
                &call,
                tested,
            );
        }
        for (n, of) in (10_u8..).zip(order) {
            if streamed {
                asked_on_the_stream(&mut hubbed, of, Some("{}"));
            } else {
                let request = format!(r#","tool_name":"{}","tool_input":{{}}"#, calls[of]);
                let ms = 20 + u64::from(n);
                post_stating(&mut hubbed, ms, n, "PermissionRequest", &request, tested);
            }
        }
        let more = r#","tool_name":"Glob","tool_use_id":"toolu_09","tool_input":{}"#;
        post_stating(&mut hubbed, 40, 20, "PreToolUse", more, tested);
        let requested = of_kind(&hubbed, "permission.requested");
        let raised = of_kind(&hubbed, "needs_you.raised");
        assert_eq!((requested.len(), raised.len()), (2, 2), "{case}");
        let store = hubbed.hub.into_store().expect("the store");
        for (request, says) in requested.iter().zip(says) {
            let named = !request["data"]["harness_id"].is_null();
            assert_eq!(named, streamed, "{case}: whether it names its call");
            let item = (raised.iter())
                .find(|raised| raised["data"]["kind"]["request"] == request["id"])
                .unwrap_or_else(|| panic!("{case}: an item of each request"));
            let question = store.get(&references(item)[0]).expect("a body");
            let question = String::from_utf8(question).expect("words");
            assert_eq!(question.contains(why), says, "{case}: {question}");
        }
    }
}

/// The stream of the session asks for the permission of the call `of` of the log, which its request
/// names, and gives the words of the call where `words` holds them, which are reported on the request
/// as those of any request are. The item is raised in the next job.
fn asked_on_the_stream(hubbed: &mut Hubbed, of: usize, words: Option<&str>) {
    fn read<T: serde::de::DeserializeOwned>(value: &Value) -> T {
        serde_json::from_value(value.clone()).expect("it reads")
    }
    let called = of_kind(hubbed, "tool.called").swap_remove(of);
    let (session, call): (_, ExternalId) = (
        read(&called["session"]),
        read(&called["data"]["harness_id"]),
    );
    let id = EventId::derived(&EventKey {
        session,
        kind: KindName::of::<Requested>(),
        harness_id: call.clone(),
    });
    let request = Event::new(EventFields {
        id,
        at: read(&called["at"]),
        node: hubbed.hub.installation.node,
        source: Source::LaunchStream,
        run: read(&called["run"]),
        agent: read(&called["agent"]),
        session: Some(session),
        turn: read(&called["turn"]),
        actor: None,
        data: Data::PermissionRequested(Requested {
            harness_id: Some(call),
            tool: read(&called["data"]["tool"]),
            class: read(&called["data"]["class"]),
        }),
    });
    let mut events = vec![request.expect("an event")];
    let words = words.map(|words| Asked::new(id, words.to_owned()));
    let passed = events.clone();
    let reported = hubbed.hub.on_the_writer(move |writer| {
        reports(&passed, words.into_iter().collect(), writer, &Clean).map_err(StoreError::new)
    });
    events.extend(reported.expect("the words are kept"));
    let texts = events
        .iter()
        .map(|event| serde_json::to_string(event).expect("a text"));
    let grown = hubbed.hub.grow(texts.collect());
    grown.expect("the log grows");
}

/// The starts of the run and of the agent of `tree`, in the form of those that the ingest writes
/// around a session that a person started by hand, which this starts beside it.
fn starts_of(tree: Tree, hubbed: &mut Hubbed) -> Vec<String> {
    let input = r#"{"hook_event_name":"SessionStart","session_id":"by-hand","cwd":"/work/shop","source":"startup"}"#;
    let stamp = format!("{T0}.{}", "0b".repeat(16));
    let token = hubbed.token.clone();
    let path = "/hooks/claude-code";
    let answer = hubbed.ask("POST", path, &token, &[(STAMP, &stamp)], input.as_bytes());
    assert_eq!(answer.status, 200);
    let mut texts = Vec::new();
    for (kind, seed) in [("run.started", 11), ("agent.started", 12)] {
        let mut start = of_kind(hubbed, kind).pop().expect("a start");
        let at = tree.run.made_at().expect("a made id");
        start["id"] = EventId::new(at, [seed; RANDOM_BYTES]).to_string().into();
        start["run"] = tree.run.to_string().into();
        if kind == "agent.started" {
            start["agent"] = tree.agent.to_string().into();
        }
        texts.push(start.to_string());
    }
    texts
}

/// What the control makes of the line by which the session `s1`, launched in `tree`, asks for the
/// permission of its call `toolu_01` of the tool `Bash` with `input`.
fn streamed(hubbed: &Hubbed, clock: &Arc<SimulatedClock>, tree: Tree, input: &str) -> Observed {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let declaration = hive_claude::adapter::declaration();
    let id = ExternalId::from_reported("s1").expect("an id");
    let input: Value = serde_json::from_str(input).expect("an input");
    let line = serde_json::json!({
        "type": "control_request", "request_id": "r1",
        "request": {
            "subtype": "can_use_tool", "tool_name": "Bash", "input": input, "tool_use_id": "toolu_01",
        },
    })
    .to_string();
    let viewed = super::lock(&hubbed.hub.viewed);
    let launches = Launched::within("s1", tested, tree);
    let known = super::KnownSessions {
        tree: &viewed.tree,
        open: &viewed.open,
        at: clock.now(),
        hiding: None,
        beside: None,
        launched: Some(super::LaunchedOf::new(
            &declaration.harness,
            Some(launches.as_ref()),
        )),
    };
    let entropy = SeededEntropy::new(3);
    let node = hubbed.hub.installation.node;
    let cx = Cx::new(node, clock.as_ref(), &entropy, &known);
    let input = Input::new(&Source::LaunchStream, line.as_bytes());
    hive_claude::launch::stream::observe(&declaration, input, &id, &cx)
}

/// Hands `observed` to the hub as the part of the launched sessions does, until it is kept.
fn taken(hubbed: &mut Hubbed, observed: Observed) {
    let harness = hive_claude::adapter::declaration().harness;
    let waiting = hubbed.hub.take(&harness, observed, None);
    let kept = waiting.expect("the keeper takes the job").kept_now();
    hubbed.hub.written(kept).expect("the request is kept");
}

/// What a launched session asks to do reaches the person from its stream alone: the words that the
/// control hands over beside the request stand in the item, which the same job raises, and the item
/// offers to let the call run.
#[test]
fn the_words_of_a_request_of_the_stream_stand_in_the_item_that_it_raises() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let declaration = hive_claude::adapter::declaration();
    let id = ExternalId::from_reported("s1").expect("an id");
    let (mut hubbed, clock) = hubbed_of(
        Arc::new(ClaudeCode::observing()),
        true,
        Some(Arc::new(Clean)),
    );
    let node = hubbed.hub.installation.node;
    let by_hand = Tree::by_hand(&declaration.harness, declaration.session_ids, node, &id);
    let tree = Tree::new(
        RunId::new(clock.now(), [5; RANDOM_BYTES]),
        AgentId::new(clock.now(), [6; RANDOM_BYTES]),
        by_hand.session,
    );
    hubbed.hub.launched_by(Launched::within("s1", tested, tree));
    post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
    let call = format!(r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{CALL}"#);
    post(&mut hubbed, 10, 2, "PreToolUse", &call);
    clock.advance(ms(20));
    let mut observed = streamed(&hubbed, &clock, tree, CALL);
    let request = observed.events[0].id;
    observed.asked = vec![Asked::new(request, CALL.to_owned())];
    taken(&mut hubbed, observed);
    let reported = of_kind(&hubbed, "permission.reported");
    let raised = of_kind(&hubbed, "needs_you.raised");
    assert_eq!(
        (reported.len(), raised.len()),
        (1, 1),
        "look at Hub::take in crates/hive/src/daemon/hub.rs"
    );
    assert_eq!(reported[0]["data"]["about"], request.to_string());
    let shown = references(&raised[0]);
    assert_eq!(shown.len(), 5, "the question, and both options");
    let store = hubbed.hub.into_store().expect("the store");
    let question = String::from_utf8(store.get(&shown[0]).expect("a body")).expect("words");
    assert!(question.ends_with(CALL), "{question}");
}

/// One call of a launched session whose permission is asked is told by the hook and by the stream. It
/// is one request and one item, whichever comes first, and stands under the run and the agent of the
/// launch. The part knows the launch before the log holds its starts, and the log alone knows it
/// once the part let the session go.
#[test]
fn a_call_that_the_hook_and_the_stream_of_a_launched_session_ask_of_is_one_item() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let declaration = hive_claude::adapter::declaration();
    let id = ExternalId::from_reported("s1").expect("an id");
    for (by_the_log, stream_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("by the log: {by_the_log}, the stream first: {stream_first}");
        let (mut hubbed, clock) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        let node = hubbed.hub.installation.node;
        let by_hand = Tree::by_hand(&declaration.harness, declaration.session_ids, node, &id);
        let tree = Tree::new(
            RunId::new(clock.now(), [5; RANDOM_BYTES]),
            AgentId::new(clock.now(), [6; RANDOM_BYTES]),
            by_hand.session,
        );
        hubbed.hub.launched_by(Launched::within("s1", tested, tree));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        if by_the_log {
            let started = of_kind(&hubbed, "session.started").pop().expect("a start");
            let mut texts = starts_of(tree, &mut hubbed);
            texts.push(launch_of(&started, clock.now()));
            hubbed.hub.grow(texts).expect("the log grows");
            hubbed.hub.launched_by(Launched::with("another", tested));
        }
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        post(&mut hubbed, 10, 2, "PreToolUse", call);
        clock.advance(ms(20));
        for stream in [stream_first, !stream_first] {
            if !stream {
                let asks = r#","tool_name":"Bash","tool_input":{}"#;
                post(&mut hubbed, 20, 3, "PermissionRequest", asks);
                continue;
            }
            let observed = streamed(&hubbed, &clock, tree, "{}");
            assert_eq!(observed.events.len(), 1, "{case}: {:?}", observed.skipped);
            taken(&mut hubbed, observed);
            let raised = of_kind(&hubbed, "needs_you.raised");
            assert_eq!(
                raised.len(),
                1,
                "{case}: no later hook raises it: {raised:?}"
            );
        }
        let raised = of_kind(&hubbed, "needs_you.raised");
        assert_eq!(raised.len(), 1, "{case}: {raised:?}");
        let asked = of_kind(&hubbed, "permission.requested");
        let ids: std::collections::BTreeSet<_> =
            asked.iter().map(|event| event["id"].to_string()).collect();
        assert_eq!(ids.len(), 1, "{case}: {asked:?}");
        for text in hubbed.texts() {
            let event: Value = serde_json::from_str(&text).expect("an event reads");
            if event["session"] == tree.session.to_string() {
                let of = (event["run"].clone(), event["agent"].clone());
                let its = (tree.run.to_string().into(), tree.agent.to_string().into());
                assert_eq!(of, its, "{case}: {event}");
            }
        }
    }
}

/// Posts the hook as [`post`] does, stating the version `version` of its harness.
fn post_stating(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str, version: &str) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","permission_mode":"default","cwd":"/work/shop"{more}}}"#
    );
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let token = hubbed.token.clone();
    let headers = [(STAMP, stamp.as_str()), (HARNESS_VERSION, version)];
    let path = "/hooks/claude-code";
    let answer = hubbed.ask("POST", path, &token, &headers, input.as_bytes());
    assert_eq!(answer.status, 200, "{input}");
}

/// The refusal of a permission that did not reach the harness in time leaves the request to the
/// person: the hook comes from the spool, and its item is raised. Where the shim refused the
/// request itself, by the rule that closed its point, there is no item, also where no daemon took
/// the hook before. A start of the daemon after it knows each from the log.
#[test]
fn a_refusal_that_did_not_reach_the_harness_leaves_the_request_to_the_person() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let closed = Some("ruled".to_owned());
    for (case, posted, closed, raises) in [
        ("the shim let it go on", true, None, 1),
        ("the shim refused it too", true, closed.clone(), 0),
        ("the shim alone refused it", false, closed, 0),
    ] {
        let home = Home::new("inbox-late").expect("a home of the test");
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        let act = Act::Deny {
            reason: "no command runs in the test".to_owned(),
        };
        let rules = one_rule(
            &home,
            "ruled",
            Point::PermissionRequested,
            Some("Bash"),
            act,
        );
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        let more = r#","tool_name":"Bash","tool_input":{}"#;
        if posted {
            post_stating(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
            assert_eq!(of_kind(&hubbed, "needs_you.raised").len(), 0, "{case}");
        }
        let note = Note {
            closed,
            stated: Some(tested.to_owned()),
            waited: Some(Duration::from_millis(30).expect("a wait")),
            ..Note::default()
        };
        spool(&mut hubbed, 20, 3, "PermissionRequest", more, &note);
        let raised = |hubbed: &Hubbed| of_kind(hubbed, "needs_you.raised").len();
        assert_eq!(of_kind(&hubbed, "permission.requested").len(), 1, "{case}");
        assert_eq!(raised(&hubbed), raises, "{case}");
        super::lock(&hubbed.hub.viewed).settled = Settled::default();
        let next = r#","tool_name":"Glob","tool_use_id":"toolu_03","tool_input":{}"#;
        post_stating(&mut hubbed, 40, 5, "PreToolUse", next, tested);
        assert_eq!(raised(&hubbed), raises, "{case}, after a start");
    }
}

/// A daemon that took the request too late raises its item where no rule of it refused: it asked
/// none in the time that was left, or a rule held the request, or none matched. Where the shim had
/// refused the request by the rule that closed its point, the job that takes the hook from the
/// spool withdraws the item, with the decision of the shim as the cause. The item is about the
/// request that the log holds. A second pass, a hook after it and a start of the daemon write
/// nothing more of it.
#[test]
fn the_item_of_a_request_that_the_shim_refused_is_withdrawn() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let reason = || "the person says".to_owned();
    let (deny, hold) = (
        Act::Deny { reason: reason() },
        Act::Hold { reason: reason() },
    );
    for (case, tool, act, late) in [
        ("not asked in the time", "Bash", deny.clone(), true),
        ("held", "Bash", hold, false),
        ("of another tool", "Read", deny, false),
    ] {
        let home = Home::new("inbox-shim").expect("a home of the test");
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        let rules = one_rule(&home, "ruled", Point::PermissionRequested, Some(tool), act);
        hubbed.hub.ruled_by(rules, WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        let more = r#","tool_name":"Bash","tool_input":{}"#;
        if late {
            post_late(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
        } else {
            post_stating(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
        }
        let raised = of_kind(&hubbed, "needs_you.raised");
        let requested = of_kind(&hubbed, "permission.requested");
        let ([raised], [requested]) = (&raised[..], &requested[..]) else {
            panic!("{case}: one request and its item: {raised:?}");
        };
        assert_eq!(raised["data"]["kind"]["request"], requested["id"], "{case}");
        // What stands in the session differs once the hook comes from the spool.
        let next = r#","tool_name":"Glob","tool_use_id":"toolu_02","tool_input":{}"#;
        post_stating(&mut hubbed, 30, 4, "PreToolUse", next, tested);
        assert_eq!(of_kind(&hubbed, "needs_you.withdrawn").len(), 0, "{case}");
        let note = Note {
            closed: Some("closes".to_owned()),
            stated: Some(tested.to_owned()),
            waited: Some(Duration::from_millis(30).expect("a wait")),
            ..Note::default()
        };
        for pass in ["the first pass", "a second pass"] {
            spool(&mut hubbed, 20, 3, "PermissionRequest", more, &note);
            let decided = of_kind(&hubbed, "rule.decided");
            let by_the_shim: Vec<_> = (decided.iter())
                .filter(|event| event["data"]["rule"] == "closes")
                .collect();
            let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
            let ([withdrawn], [decided]) = (&withdrawn[..], &by_the_shim[..]) else {
                panic!("{case}, {pass}: one withdrawal: {withdrawn:?}");
            };
            assert_eq!(withdrawn["data"]["item"], raised["data"]["id"], "{case}");
            assert_eq!(withdrawn["data"]["cause"], decided["id"], "{case}");
        }
        super::lock(&hubbed.hub.viewed).settled = Settled::default();
        let next = r#","tool_name":"Glob","tool_use_id":"toolu_03","tool_input":{}"#;
        post_stating(&mut hubbed, 40, 5, "PreToolUse", next, tested);
        for (kind, holds) in [
            ("permission.requested", 1),
            ("needs_you.raised", 1),
            ("needs_you.withdrawn", 1),
        ] {
            assert_eq!(of_kind(&hubbed, kind).len(), holds, "{case}: {kind}");
        }
    }
}

/// What the shim refused is withdrawn before anything falls due: an item about the request whose
/// deadline passed meanwhile does not expire. The standing rules come after what falls due
/// ([`an_item_whose_deadline_passed_expires_and_no_rule_takes_it`]), and none of them answers a
/// permission. One that a tick let expire before waits no more, and is not withdrawn after it.
#[test]
fn an_item_of_a_request_that_the_shim_refused_is_withdrawn_before_it_expires() {
    for has_expired in [false, true] {
        let (tested, _) = hive_claude::versions::TESTED[0];
        let (mut hubbed, clock) = hubbed_of(Arc::new(ClaudeCode::observing()), true, None);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        let more = r#","tool_name":"Bash","tool_input":{}"#;
        post_stating(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
        let requested = of_kind(&hubbed, "permission.requested");
        let request = requested[0]["id"].as_str().expect("an id");
        let kind = NeedsYouKind::Permission {
            request: request.parse().expect("an id"),
        };
        let deadline = Some(ms(40 * 60_000));
        let (text, item) = recommending_as(kind, &hubbed, &clock, None, deadline, 6);
        hubbed.hub.grow(launched(text)).expect("the log grows");
        clock.advance(ms(50 * 60_000));
        if has_expired {
            ticks(&mut hubbed);
        }
        let note = Note {
            closed: Some("closes".to_owned()),
            stated: Some(tested.to_owned()),
            ..Note::default()
        };
        spool(&mut hubbed, 20, 3, "PermissionRequest", more, &note);
        let withdrawn = of_kind(&hubbed, "needs_you.withdrawn");
        let item = serde_json::to_value(item).expect("an id");
        let of_this = withdrawn.iter().any(|event| event["data"]["item"] == item);
        assert_eq!(of_this, !has_expired, "{withdrawn:?}");
        assert_eq!(
            withdrawn.len(),
            if has_expired { 1 } else { 2 },
            "that of the daemon as well"
        );
        assert_eq!(
            of_kind(&hubbed, "needs_you.expired").len(),
            usize::from(has_expired)
        );
    }
}

/// With the setting off no item is raised while the refusal of a late daemon is taken back. Once
/// it is on, after a start of the daemon, the log tells that the refusal did not stand, far behind
/// it, and the item is raised. It tells as well that the shim refused the request itself.
#[test]
fn a_refusal_that_was_taken_back_with_the_setting_off_raises_its_item_once_it_is_on() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    for (closed, raises) in [(None, 1), (Some("closes".to_owned()), 0)] {
        let home = Home::new("inbox-off").expect("a home of the test");
        let (mut hubbed, _) = hubbed_of(Arc::new(ClaudeCode::observing()), false, None);
        let act = Act::Deny {
            reason: "no command runs in the test".to_owned(),
        };
        let at = Point::PermissionRequested;
        hubbed
            .hub
            .ruled_by(one_rule(&home, "ruled", at, Some("Bash"), act), WITHIN);
        hubbed.hub.launched_by(Launched::with("s1", tested));
        let start = r#","source":"startup""#;
        post_stating(&mut hubbed, 0, 1, "SessionStart", start, tested);
        let more = r#","tool_name":"Bash","tool_input":{}"#;
        post_stating(&mut hubbed, 20, 3, "PermissionRequest", more, tested);
        let next = r#","tool_name":"Glob","tool_use_id":"toolu_02","tool_input":{}"#;
        post_stating(&mut hubbed, 30, 4, "PreToolUse", next, tested);
        let note = Note {
            closed: closed.clone(),
            stated: Some(tested.to_owned()),
            waited: Some(Duration::from_millis(30).expect("a wait")),
            ..Note::default()
        };
        spool(&mut hubbed, 20, 3, "PermissionRequest", more, &note);
        assert_eq!(of_kind(&hubbed, "needs_you.raised").len(), 0, "it is off");
        hubbed.hub.door.steer = true;
        super::lock(&hubbed.hub.viewed).settled = Settled::default();
        let next = r#","tool_name":"Glob","tool_use_id":"toolu_03","tool_input":{}"#;
        post_stating(&mut hubbed, 40, 5, "PreToolUse", next, tested);
        let raised = of_kind(&hubbed, "needs_you.raised").len();
        assert_eq!(raised, raises, "{closed:?}");
    }
}

/// Posts the hook as [`post_stating`] does, so long after it came that no answer reaches its shim.
fn post_late(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str, version: &str) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
    );
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let host = format!("127.0.0.1:{PORT}");
    let ago = i64::try_from((ANSWER_WAIT * 2 / 3).as_millis()).expect("a time");
    let now = hubbed.hub.clock.now().unix_millis();
    let since = Since {
        at: Timestamp::from_unix_millis(now - ago).expect("a time"),
        most: WITHIN,
    };
    let served = hubbed.hub.serve_since(
        &Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &hubbed.token),
                (STAMP, &stamp),
                (HARNESS_VERSION, version),
            ],
            body: input.as_bytes(),
        },
        since,
        None,
    );
    let Served::Waits(waiting) = served else {
        panic!("a hook is a job of the hub");
    };
    let kept = waiting.kept_now();
    assert_eq!(hubbed.hub.answer_kept(kept).status, 503, "{input}");
}

/// Hands the hook that [`post_stating`] would post to the hub as one of the spool, whose frame says
/// `note`.
fn spool(hubbed: &mut Hubbed, ms: u64, seed: u8, point: &str, more: &str, note: &Note) {
    let input = format!(
        r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
    );
    let stamp = format!("{}.{}", T0 + ms, format!("{seed:02x}").repeat(16));
    let host = format!("127.0.0.1:{PORT}");
    let served = hubbed.hub.serve_spooled(
        &Request {
            method: "POST",
            path: "/hooks/claude-code",
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &hubbed.token),
                (STAMP, &stamp),
            ],
            body: input.as_bytes(),
        },
        note,
        None,
        None,
    );
    let Served::Waits(waiting) = served else {
        panic!("a hook of the spool is a job of the hub");
    };
    let kept = waiting.kept_now();
    assert_eq!(hubbed.hub.answer_kept(kept).status, 200, "{input}");
}

mod by_the_picture;
mod confirmed;
pub(crate) mod folders;
mod launched;
mod let_go;
mod over;
mod own;
pub(crate) mod runs_on;
mod sent;
mod served;
mod streamed;
mod turned;
mod unstopped;
pub(super) mod waited;
mod whose_end;
