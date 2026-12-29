//! The values of the vault on the way of an input through the hub (`through.rs`): none stands in
//! the log or in what the hub keeps of an input, whole or cut, while the rules and the filing of a
//! run read the input as it came. The values are invented.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hive_adapter::{Input, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_claude::hooks::payload::TASK_NOTIFICATION;
use hive_claude::launch::stream;
use hive_core::event::secret::Door;
use hive_core::event::{Data, Event, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::place::{Folder, Spelling};
use hive_orch::timers::write::Batch;
use hive_router::shadow::decide::Facts;
use hive_router::shadow::writer::OfRoutes;
use hive_rules::contract::Point;
use hive_rules::list::defined::Act;
use hive_store::contract::{Blobs as _, Checked, MemoryStore, Passed, Sanitizer, Writer as _};
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::door::Door as _;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::asked::{Launched, WITHIN, one_rule};
use super::testing::{Hubbed, PORT, hub_with};
use super::{
    COMMAND, Checkouts, ErrorCode, Given, Hub, NoSanitizer, Origin, Pending, Request, Served,
    Since, Waiting,
};
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::ends::Ends;
use crate::daemon::keep::testing::Holding;
use crate::daemon::picture::tests::Case;
use crate::daemon::placing::came::Came;
use crate::daemon::router::{NoPolicies, Policies};
use crate::daemon::served::{Command, Decided, Handing, Through, Write as _, Writing};
use crate::daemon::spool::Note;
use crate::daemon::stamp::STAMP;
use crate::daemon::through::tests::event;
use crate::daemon::through::{AsRead, JobDoor};
use crate::daemon::waits::{BOUNDS, Waits};
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::tests::{Counted, HANDLE, Told, VALUE, guarding};

/// A second value, which reads as the name of a tool.
const TOOL: &str = "planted_tool_02";

/// The sanitizer of a home whose vault guards [`VALUE`] and [`TOOL`].
fn guard() -> HomeSanitizer {
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:acme/tool", TOOL)]);
    sanitizer.ready();
    sanitizer
}

/// A hub of Claude Code over a store that holds `texts`, with the sanitizer `guard`.
fn hubbed(texts: Vec<String>, guard: Option<HomeSanitizer>) -> Hubbed {
    hubbed_with(texts, guard, false)
}

/// The same with the setting `steer`, which has the inbox raise its items.
fn hubbed_with(texts: Vec<String>, guard: Option<HomeSanitizer>, steer: bool) -> Hubbed {
    hub_with(7, move |mut parts, token| {
        parts.door.steer = steer;
        parts.adapters = vec![Arc::new(ClaudeCode::observing())];
        parts.store.append(texts).expect("the store takes the log");
        let token = Some(token);
        Hub::with(
            parts,
            Given {
                token,
                guard,
                ..Given::default()
            },
        )
    })
}

/// Posts the hook `point` of the session `s1` in the folder of the value, stamped `n` seconds after
/// the start of the case, with `more` in its input, and gives the answer.
fn post(hubbed: &mut Hubbed, n: u8, point: &str, more: Value) -> String {
    let mut input = json!({
        "hook_event_name": point,
        "session_id": "s1",
        "prompt_id": "p1",
        "cwd": format!("/srv/{VALUE}/shop"),
    });
    for (key, value) in more.as_object().expect("an object") {
        input[key] = value.clone();
    }
    let at = 1_893_484_800_000 + u64::from(n) * 1_000;
    let stamp = format!("{at}.{}", format!("{n:02x}").repeat(16));
    let (tested, _) = hive_claude::versions::TESTED[0];
    let token = hubbed.token.clone();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &[(STAMP, &stamp), (HARNESS_VERSION, tested)],
        input.to_string().as_bytes(),
    );
    let body = String::from_utf8(answer.body).expect("an answer is text");
    assert_eq!(answer.status, 200, "{body}");
    body
}

/// The hooks of a turn whose names hold values, one of them in a name longer than any event takes.
fn turn(hubbed: &mut Hubbed) {
    post(
        hubbed,
        1,
        "SessionStart",
        json!({ "source": "startup", "model": format!("m-{VALUE}") }),
    );
    post(hubbed, 2, "UserPromptSubmit", json!({ "prompt": VALUE }));
    let call =
        json!({ "tool_name": format!("mcp__{TOOL}__read"), "tool_use_id": "t1", "tool_input": {} });
    post(hubbed, 3, "PreToolUse", call);
    for (n, before) in (4..).zip([0, 50, 110, 240, 500, 1015]) {
        let named = format!("{}{VALUE}", "x".repeat(before));
        let worker = json!({ "agent_id": format!("a{n}"), "agent_type": named });
        post(hubbed, n, "SubagentStart", worker);
    }
    let failed = json!({ "error": VALUE, "error_details": VALUE, "last_assistant_message": VALUE });
    post(hubbed, 20, "StopFailure", failed);
}

/// Whether `event` says where a secret was found, which `found.rs` holds.
fn says_a_find(event: &Event) -> bool {
    match &event.data {
        Data::SecretPassed(passed) => passed.secret.is_some(),
        Data::SecretCaught(_) | Data::SecretExposed(_) => true,
        _ => false,
    }
}

#[test]
fn a_value_in_an_input_stands_in_no_event_whole_or_cut() {
    // Without a sanitizer the log holds them, so the case plants what it says.
    let mut open = hubbed(Vec::new(), None);
    turn(&mut open);
    let plain = open.texts();
    assert!(plain.iter().any(|text| text.contains("planted")));

    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    turn(&mut hubbed);
    let texts = hubbed.texts();
    let finds = hubbed
        .events()
        .iter()
        .filter(|event| says_a_find(event))
        .count();
    assert_eq!(texts.len(), plain.len() + finds, "no event is lost");
    for text in &texts {
        assert!(!text.contains("plant"), "{text}");
    }
    assert!(texts.iter().any(|text| text.contains(HANDLE)));
}

/// While the sanitizer of the home is closed every event of the turn is in the log, with no value that
/// was known last, and so is one event which says that from there on texts passed unchecked. It stands
/// right after the first of them.
#[test]
fn a_turn_under_a_closed_sanitizer_is_logged_and_said_unchecked_once() {
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:acme/tool", TOOL)]);
    sanitizer.ready();
    let kinds = |hubbed: &Hubbed| -> Vec<&'static str> {
        let events = hubbed.events();
        let of_the_turn = events.iter().filter(|event| !says_a_find(event));
        of_the_turn.map(|event| event.data.name()).collect()
    };
    let mut open = hubbed(Vec::new(), Some(sanitizer.clone()));
    turn(&mut open);
    let mut then = kinds(&open);
    assert!(!then.contains(&"secret.passed"));

    told.closes(Some("the key is out of reach"));
    told.guards(&[]);
    sanitizer.ready();
    let mut closed = hubbed(Vec::new(), Some(sanitizer));
    // The door of the hub's own jobs, as that of a timer, says it as that of a hook does.
    let own = closed.hub.through().stored(open.texts().remove(0));
    let mut brought = own.also.iter().map(|event| event.data.name());
    assert!(brought.any(|kind| kind == "secret.passed"));
    turn(&mut closed);
    then.insert(1, "secret.passed");
    assert_eq!(kinds(&closed), then);
    for text in closed.texts() {
        assert!(!text.contains("plant"), "{text}");
    }
}

/// A folder of a test that declares a project where its spelling, as the ingest asks about it, holds
/// the value.
struct Real(ProjectId);

impl Declarations for Real {
    fn declared(&self, _node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        folder.text().contains("planted").then_some(self.0)
    }
}

/// The projects of the runs of the log.
fn filed(hubbed: &Hubbed) -> Vec<ProjectId> {
    (hubbed.events().iter())
        .filter_map(|event| match &event.data {
            Data::RunStarted(started) => Some(started.project),
            _ => None,
        })
        .collect()
}

/// Gives `does` the hub of `hubbed` as a part of the daemon holds it, behind its lock.
fn as_a_part<T>(hubbed: Hubbed, does: impl FnOnce(&Through<MemoryStore>) -> T) -> (Hubbed, T) {
    let Hubbed { hub, token, page } = hubbed;
    let hub = Arc::new(Mutex::new(hub));
    let gave = does(&Through(Arc::clone(&hub)));
    let hub = Arc::into_inner(hub).expect("no part holds it any more");
    let hub = hub.into_inner().unwrap_or_else(PoisonError::into_inner);
    (Hubbed { hub, token, page }, gave)
}

/// What a part of the daemon hands of an input out of `source`.
fn handing(source: Source, input: String) -> Handing {
    Handing {
        harness: "claude-code".to_owned(),
        source,
        bytes: input.into_bytes(),
        file: None,
        resume: None,
        adding: Box::new(|_| Ok(Vec::new())),
    }
}

/// What a part hands is read as the input of a hook is: once the values are known, masked before its
/// adapter reads it, with a line to the person on what was withheld, and with its run filed by its real
/// folder.
#[test]
fn what_a_part_hands_is_read_as_a_hook_is() {
    let home = Home::new("masked-part").expect("a home of the test");
    let shop = home.folder().join(TOOL).join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    // Nobody had this sanitizer make its matcher.
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, VALUE), ("vault:acme/tool", TOOL)]);
    let mut hubbed = hubbed(Vec::new(), Some(sanitizer));
    let project = ProjectId::new(hubbed.hub.clock.now(), [5; 10]);
    hubbed.hub.declare(Arc::new(Real(project)));
    let queue = hubbed.hub.own_queue();
    let input = json!({
        "hook_event_name": "SessionStart",
        "session_id": "s1",
        "source": "startup",
        "cwd": shop,
        "model": format!("m-{VALUE}"),
        "message": format!("\\{}", "x5c".repeat(40)),
    });
    // An adapter cuts this name in the middle of the value.
    let worker = json!({
        "hook_event_name": "SubagentStart",
        "session_id": "s1",
        "cwd": "/srv/shop",
        "agent_id": "a1",
        "agent_type": format!("{}{VALUE}", "x".repeat(116)),
    });
    let (hubbed, kept) = as_a_part(hubbed, |through| {
        [input, worker]
            .map(|input| handing(Source::Hook, input.to_string()))
            .map(|handing| through.hand(handing).is_ok())
    });
    assert_eq!(kept, [true, true]);
    let texts = hubbed.texts();
    assert!(texts.iter().any(|text| text.contains(HANDLE)), "{texts:?}");
    assert!(
        texts.iter().all(|text| !text.contains("planted")),
        "{texts:?}"
    );
    assert_eq!(filed(&hubbed), [project]);
    assert!(queue.taken().contains("was read in part"));
}

/// A transcript, a status line and telemetry are other ways into the log than a hook, and what they bring
/// stands masked in it. Without a sanitizer each holds the value, so the case plants what it says.
#[test]
fn what_a_transcript_a_status_line_and_telemetry_bring_is_masked() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let model = format!("m-{VALUE}");
    let id = |n: u8| format!("019af463-8f9b-7001-8203-0405060708{n:02}");
    let transcript = json!({
        "type": "user",
        "uuid": id(1),
        "parentUuid": null,
        "isSidechain": false,
        "sessionId": id(2),
        "timestamp": "2029-12-31T00:00:00.000Z",
        "cwd": format!("/srv/{VALUE}/shop"),
        "version": tested,
        "message": { "role": "user", "content": "go" },
    });
    let status = json!({ "session_id": "s1", "version": tested, "model": { "id": model } });
    let said = [
        ("event.name", "api_request"),
        ("session.id", "s1"),
        ("request_id", "r1"),
        ("query_source", "a side request"),
        ("model", model.as_str()),
        ("input_tokens", "12"),
        ("output_tokens", "12"),
        ("cache_read_tokens", "0"),
        ("cache_creation_tokens", "0"),
    ];
    let said = said.map(|(key, text)| json!({ "key": key, "value": { "stringValue": text } }));
    let record = json!({ "timeUnixNano": "1893484800000000000", "attributes": said });
    let telemetry = json!({ "resourceLogs": [{ "scopeLogs": [{ "logRecords": [record] }] }] });
    for (way, input) in [
        ("", transcript),
        ("/statusline/claude-code", status),
        ("/telemetry/claude-code/v1/logs", telemetry),
    ] {
        for guarded in [false, true] {
            let mut hubbed = hubbed(Vec::new(), guarded.then(guard));
            let started = json!({ "source": "startup", "cwd": "/srv/shop" });
            post(&mut hubbed, 1, "SessionStart", started);
            let input = input.to_string();
            let texts = if way.is_empty() {
                let handing = handing(Source::TranscriptImport, format!("{input}\n"));
                let (hubbed, kept) = as_a_part(hubbed, |through| through.hand(handing).is_ok());
                assert!(kept, "the part is kept");
                hubbed.texts()
            } else {
                let token = hubbed.token.clone();
                let head = [("Content-Type", "application/json")];
                let answer = hubbed.ask("POST", way, &token, &head, input.as_bytes());
                assert!(answer.status < 300, "{way}: {}", answer.status);
                hubbed.texts()
            };
            let hold = |word: &str| texts.iter().any(|text| text.contains(word));
            let held = (hold("planted"), hold(HANDLE));
            assert_eq!(held, (!guarded, guarded), "{way}: {texts:?}");
        }
    }
}

/// A part whose folder nobody knows yet is handed again (`hub/waiting.rs`). What was withheld of it is said once, as it is taken.
#[test]
fn what_is_withheld_of_a_part_that_is_left_is_said_once() {
    let (tested, _) = hive_claude::versions::TESTED[0];
    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    let case = Case::with(["/srv/shop"]);
    let home = Home::new("masked-left").expect("a home of the test");
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    hubbed.hub.go_by(&case.picture, waits);
    let queue = hubbed.hub.own_queue();
    let line = json!({
        "type": "user",
        "uuid": "019af463-8f9b-7001-8203-040506070801",
        "parentUuid": null,
        "isSidechain": false,
        "sessionId": "019af463-8f9b-7001-8203-040506070802",
        "timestamp": "2029-12-31T00:00:00.000Z",
        "cwd": "/srv/shop",
        "version": tested,
        "message": { "role": "user", "content": format!("\\{}", "x5c".repeat(40)) },
    });
    let (_, said) = as_a_part(hubbed, |through| {
        [false, true].map(|is_taken| {
            let mut handing = handing(Source::TranscriptImport, format!("{line}\n"));
            handing.file =
                Some(hive_core::event::workspace::Folder::new("/home/ada").expect("one"));
            assert_eq!(through.hand(handing).is_ok(), is_taken);
            case.is_at_rest();
            queue.taken().contains("was read in part")
        })
    });
    assert_eq!(said, [false, true]);
}

/// A standing rule answers in the folder in which its item was asked, and the disk is asked about that one. So the
/// daemon keeps with the item the folder as it came, while the log holds it masked.
#[test]
fn an_item_is_kept_with_the_folder_as_it_came() {
    let mut hubbed = hubbed_with(Vec::new(), Some(guard()), true);
    post(&mut hubbed, 0, "SessionStart", json!({"source": "startup"}));
    let request = json!({"tool_name": "Bash", "tool_input": {}});
    post(&mut hubbed, 1, "PermissionRequest", request);
    let events = hubbed.events();
    let raised = events.iter().find_map(|event| match &event.data {
        Data::NeedsYouRaised(raised) => Some(raised.id),
        _ => None,
    });
    let folder = (hubbed.hub.standing).saw_asked_in(raised.expect("an item is raised"));
    assert_eq!(folder, Some(format!("/srv/{VALUE}/shop").into()));
    let texts = hubbed.texts();
    assert!(
        texts.iter().all(|text| !text.contains("planted")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|text| text.contains(HANDLE)), "{texts:?}");
}

/// The words of a request for a permission go into the store of the bodies through the sanitizer of the
/// home, where nothing else is given for them.
#[test]
fn a_body_passes_the_sanitizer_of_the_home() {
    let hubbed = hubbed(Vec::new(), Some(guard()));
    let checked = Passed::through(&*hubbed.hub.sanitizer, VALUE.as_bytes().to_vec());
    assert_eq!(checked.expect("it passes").body(), HANDLE.as_bytes());
}

/// What a part writes itself passes the door too.
#[test]
fn what_a_part_writes_passes_the_door() {
    let hubbed = hubbed(Vec::new(), Some(guard()));
    let text = event(VALUE);
    let (hubbed, kept) = as_a_part(hubbed, |through| {
        let job = Box::new(move |writing: &mut dyn Writing| {
            writing.writer().append(vec![text]).map(drop)
        });
        through.write(job).is_ok()
    });
    assert!(kept);
    let texts = hubbed.texts();
    assert_eq!(texts.len(), 1);
    assert!(texts[0].contains(HANDLE) && !texts[0].contains("planted"));
}

/// The project of the run is that of its real folder, which stands on the disk, and after a restart it
/// is the one that the log holds.
#[test]
fn a_run_is_filed_by_its_real_folder() {
    let home = Home::new("masked-filed").expect("a home of the test");
    let shop = home.folder().join(TOOL).join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    let mut first = hubbed(Vec::new(), Some(guard()));
    let project = ProjectId::new(first.hub.clock.now(), [5; 10]);
    first.hub.declare(Arc::new(Real(project)));
    let started = json!({ "source": "startup", "cwd": shop });
    post(&mut first, 1, "SessionStart", started);
    assert_eq!(filed(&first), [project]);

    let mut again = hubbed(first.texts(), Some(guard()));
    let asked = json!({ "prompt": "go on", "cwd": shop });
    post(&mut again, 2, "UserPromptSubmit", asked);
    assert_eq!(filed(&again), [project]);
    assert!(again.texts().iter().all(|text| !text.contains(TOOL)));
    let events = again.events();
    let run = events.first().and_then(|event| event.run);
    assert!(
        events
            .iter()
            .all(|event| event.run.is_none() || event.run == run)
    );
}

/// Until when the home keeps a checkout that is gone hangs on the sessions that are filed under no project
/// (`defined/kept.rs`). The hub gives each with its folder as it came, and says so where nobody knows that. A hub that
/// took nothing of the log yet knows none, and does not say that there is none. A folder on another node is none of here.
#[test]
fn the_sessions_that_are_filed_under_no_project_are_told_with_their_folders_as_they_came() {
    let mut first = hubbed(Vec::new(), Some(guard()));
    assert!(first.hub.unfiled_sessions().is_none(), "nothing was read");
    let plain = json!({ "source": "startup", "session_id": "s2", "cwd": "/srv/plain" });
    let ends = json!({ "reason": "exit", "session_id": "s2", "cwd": "/srv/plain" });
    post(&mut first, 1, "SessionStart", plain);
    post(&mut first, 2, "SessionEnd", ends);
    let masked = json!({ "source": "startup" });
    post(&mut first, 3, "SessionStart", masked);
    let home = Home::new("masked-unfiled").expect("a home of the test");
    let shop = home.folder().join(TOOL).join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    let project = ProjectId::new(first.hub.clock.now(), [5; 10]);
    first.hub.declare(Arc::new(Real(project)));
    let of_a_project = json!({ "source": "startup", "session_id": "s3", "cwd": shop });
    post(&mut first, 4, "SessionStart", of_a_project);
    assert!(filed(&first).contains(&project), "the premise");

    let told = |hubbed: &Hubbed| {
        let told = hubbed.hub.unfiled_sessions().expect("the log is read");
        let mut told: Vec<_> = (told.into_iter())
            .map(|one| {
                let began = one.began.unix_millis() - 1_893_484_800_000;
                let ended = one
                    .ended
                    .map(|ended| ended.unix_millis() - 1_893_484_800_000);
                // Windows spells what does not stand there with its own strokes.
                let folders = one.folders.map(|folders| {
                    let folders = folders.iter().map(|one| one.as_str().replace('\\', "/"));
                    folders.collect::<Vec<_>>()
                });
                (began, ended, folders)
            })
            .collect();
        told.sort_by_key(|(began, ..)| *began);
        told
    };
    let plain = (1_000, Some(2_000), Some(vec!["/srv/plain".to_owned()]));
    let masked = Some(vec![format!("/srv/{VALUE}/shop")]);
    assert_eq!(told(&first), [plain.clone(), (3_000, None, masked)]);
    let again = hubbed(first.texts(), Some(guard()));
    assert_eq!(
        told(&again),
        [plain, (3_000, None, None)],
        "after a restart"
    );
    let here = first.hub.installation.node.to_string();
    let there = NodeId::new(first.hub.clock.now(), [6; 10]).to_string();
    let texts = first.texts().into_iter();
    let texts = texts.map(|text| text.replace(&here, &there)).collect();
    let none = Some(Vec::new());
    assert_eq!(
        told(&hubbed(texts, Some(guard()))),
        [(1_000, Some(2_000), none.clone()), (3_000, None, none)],
        "on another node"
    );
}

/// The run of a session that its stream tells first is filed by its real folder too.
#[test]
fn a_run_of_a_stream_is_filed_by_its_real_folder() {
    let home = Home::new("masked-stream").expect("a home of the test");
    let shop = home.folder().join(TOOL).join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    let project = ProjectId::new(hubbed.hub.clock.now(), [5; 10]);
    hubbed.hub.declare(Arc::new(Real(project)));
    let declaration = hive_claude::adapter::declaration();
    let id = ExternalId::from_reported("s1").expect("an id");
    let (tested, _) = hive_claude::versions::TESTED[0];
    let init = json!({
        "type": "system", "subtype": "init", "session_id": "s1", "model": "m-1", "cwd": shop,
        "tools": [], "claude_code_version": tested,
    });
    let line = init.to_string();
    let (hubbed, ()) = as_a_part(hubbed, |through| {
        let read = through.reading(line.as_bytes(), &mut |cx, line| {
            let input = Input::new(&Source::LaunchStream, line);
            stream::observe(&declaration, input, &id, cx)
        });
        let (observed, read) = read.expect("the hub reads the line");
        let kept = through.take(&declaration.harness, observed, Some(read));
        assert!(kept.is_ok(), "the line is kept");
    });
    assert_eq!(filed(&hubbed), [project]);
    assert!(hubbed.texts().iter().all(|text| !text.contains("planted")));
}

/// The checkouts of a test, which keep the folders that they are asked about.
#[derive(Default)]
struct Asked(Mutex<Vec<String>>);

impl Checkouts for Asked {
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(folder.as_str().to_owned());
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }
}

/// Whether a session starts below a checkout is asked of the folder that stands on the disk.
#[test]
fn the_checkouts_are_asked_about_the_real_folder() {
    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    let asked = Arc::new(Asked::default());
    hubbed
        .hub
        .watch_checkouts(Arc::clone(&asked) as Arc<dyn Checkouts>);
    let started = json!({ "source": "startup" });
    post(&mut hubbed, 1, "SessionStart", started);
    let asked = asked.0.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(*asked, [format!("/srv/{VALUE}/shop")]);
}

/// The policies of a test, which give none and count how often one is asked for.
#[derive(Default)]
struct HowOften(AtomicUsize);

impl Policies for HowOften {
    fn policy(&self, _: &Facts, _: Option<&Folder>) -> OfRoutes {
        self.0.fetch_add(1, Ordering::Relaxed);
        OfRoutes::NoRoutes
    }
}

/// The checkouts of a test, whose policies are these.
struct By(Arc<dyn Policies>);

impl Checkouts for By {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::clone(&self.0)
    }
}

/// After a restart a pass of shadow mode knows no folder that holds a value, and asks for no policy of a session
/// there. Once a hook named one it asks again, of every session that has none. A pass before which no folder came to be
/// known asks nothing again, however long the first one waits.
#[test]
fn a_pass_asks_again_once_a_folder_is_known_and_not_before() {
    let mut first = hubbed(Vec::new(), Some(guard()));
    let started = json!({ "source": "startup" });
    let plain = json!({ "source": "startup", "session_id": "s2", "cwd": "/srv/plain" });
    post(&mut first, 1, "SessionStart", started);
    post(&mut first, 2, "SessionStart", plain);

    let mut again = hubbed(first.texts(), Some(guard()));
    let counted = Arc::new(HowOften::default());
    again
        .hub
        .watch_checkouts(Arc::new(By(Arc::clone(&counted) as _)));
    let two_passes = |of: &mut Hubbed| {
        [(); 2].map(|()| {
            let pass = of.hub.decide_shadow().expect("a pass");
            let _ = of.hub.written(pass.kept_now());
            counted.0.load(Ordering::Relaxed)
        })
    };
    let look = "look at `decisions` in router.rs";
    assert_eq!(two_passes(&mut again), [1, 1], "the plain folder: {look}");
    let asked = json!({ "prompt": "go on" });
    post(&mut again, 3, "UserPromptSubmit", asked);
    assert_eq!(two_passes(&mut again), [3, 3], "both folders: {look}");
}

/// The policies of a test, which count as [`HowOften`] does. As one is asked for the first time, a folder with a value
/// comes to be known, as where the disk answers a door that asked ahead in the middle of a pass.
struct Learns {
    counted: HowOften,
    came: Arc<Came>,
}

impl Policies for Learns {
    fn policy(&self, facts: &Facts, folder: Option<&Folder>) -> OfRoutes {
        if self.counted.0.load(Ordering::Relaxed) == 0 {
            let values = guard().values().expect("the vault is open");
            let learnt = Folder::new(format!("/srv/{TOOL}/shop")).expect("a folder");
            self.came.keeps(&learnt, &*values);
        }
        self.counted.policy(facts, folder)
    }
}

/// Which folders are known is read before the pass asks for any: one that comes to be known in the middle of it has the
/// next pass ask again, once.
#[test]
fn a_folder_that_comes_to_be_known_in_a_pass_has_the_next_one_ask_again() {
    let mut first = hubbed(Vec::new(), Some(guard()));
    let plain = json!({ "source": "startup", "session_id": "s2", "cwd": "/srv/plain" });
    post(&mut first, 1, "SessionStart", plain);
    post(
        &mut first,
        2,
        "SessionStart",
        json!({ "source": "startup" }),
    );

    let mut again = hubbed(first.texts(), Some(guard()));
    let learns = Arc::new(Learns {
        counted: HowOften::default(),
        came: Arc::clone(again.hub.says.came()),
    });
    let policies = Arc::clone(&learns) as Arc<dyn Policies>;
    again.hub.watch_checkouts(Arc::new(By(policies)));
    let asked = [(); 4].map(|()| {
        let pass = again.hub.decide_shadow().expect("a pass");
        let _ = again.hub.written(pass.kept_now());
        learns.counted.0.load(Ordering::Relaxed)
    });
    let look = "look at `decisions` in router.rs";
    assert_eq!(asked, [1, 2, 2, 2], "the plain folder: {look}");
}

/// A rule reads the name of the tool as the harness said it, and the log holds it masked.
#[test]
fn the_rules_are_asked_of_the_input_as_it_came() {
    let home = Home::new("masked-rules").expect("a home of the test");
    let deny = Act::Deny {
        reason: "not that one".to_owned(),
    };
    let tool = format!("mcp__{TOOL}__read");
    let rules = one_rule(&home, "no-tool", Point::ToolAboutToRun, Some(&tool), deny);
    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    hubbed
        .hub
        .ruled_by(rules, core::time::Duration::from_secs(60));
    // Rules answer the sessions that Hive launched.
    let (tested, _) = hive_claude::versions::TESTED[0];
    hubbed.hub.launched_by(Launched::with("s1", tested));
    post(
        &mut hubbed,
        1,
        "SessionStart",
        json!({ "source": "startup" }),
    );
    let call = json!({ "tool_name": tool, "tool_use_id": "t1", "tool_input": {} });
    let answer = post(&mut hubbed, 2, "PreToolUse", call);
    assert!(answer.contains("not that one"), "{answer}");
    let texts = hubbed.texts();
    assert!(texts.iter().any(|text| text.contains("rule.decided")));
    assert!(texts.iter().all(|text| !text.contains("planted")));
}

/// The answer to the call of a tool under a rule that refuses each, in the session `session` and an input
/// that holds `more`, what the daemon said, the log, and the run in which Hive launched the session.
fn refused(name: &str, session: &str, more: Value) -> (String, String, Vec<String>, RunId) {
    let home = Home::new(name).expect("a home of the test");
    let deny = Act::Deny {
        reason: "not that one".to_owned(),
    };
    let rules = one_rule(&home, "no-tool", Point::ToolAboutToRun, None, deny);
    let (sanitizer, told, _) = guarding();
    told.guards(&[(HANDLE, "},{},{},{},{},{")]);
    sanitizer.ready();
    let mut hubbed = hubbed(Vec::new(), Some(sanitizer));
    let queue = hubbed.hub.own_queue();
    hubbed
        .hub
        .ruled_by(rules, core::time::Duration::from_secs(60));
    let (tested, _) = hive_claude::versions::TESTED[0];
    let at = hubbed.hub.clock.now();
    let tree = Tree::new(
        RunId::new(at, [5; 10]),
        AgentId::new(at, [6; 10]),
        SessionId::new(at, [7; 10]),
    );
    (hubbed.hub).launched_by(Launched::within(session, tested, tree));
    let mut call = json!({
        "session_id": session,
        "tool_name": "Write",
        "tool_use_id": "t1",
        "tool_input": {},
    });
    for (key, value) in more.as_object().expect("an object") {
        call[key] = value.clone();
    }
    let answer = post(&mut hubbed, 2, "PreToolUse", call);
    (answer, queue.taken(), hubbed.texts(), tree.run)
}

/// A call whose input cannot be read for the log at all, since a value stands in the marks of its JSON
/// or an escape in it has too many layers, is asked of the rules as it came, and is refused. So is one
/// whose worker or session was withheld, and the refusal is recorded where the log knows the call to be: in
/// the run in which Hive launched the session, also where only the input as it came names it.
#[test]
fn a_call_that_the_log_cannot_take_is_still_refused() {
    let none: Vec<Value> = vec![json!({}); 7];
    let deep = format!("\\{}", "x5c".repeat(40));
    let named = json!({ deep.clone(): deep });
    let worker = json!({ "agent_id": deep, "agent_type": "Explore" });
    for (name, session, more) in [
        ("masked-whole", "s1", json!({ "tool_input": none })),
        ("masked-named", "s1", json!({ "tool_input": named })),
        ("masked-worker", "s1", worker),
        ("masked-session", &*deep, json!({})),
    ] {
        let (answer, said, texts, run) = refused(name, session, more);
        assert!(answer.contains("not that one"), "{name}: {answer}");
        assert!(said.contains("was read in part"), "{name}: {said}");
        assert!(texts.iter().all(|text| !text.contains("withheld")));
        let decided = texts.iter().filter(|text| text.contains("rule.decided"));
        let decided: Vec<&String> = decided.collect();
        assert_eq!(decided.len(), 1, "{name}: {texts:?}");
        assert!(decided[0].contains(&run.to_string()), "{name}: {texts:?}");
    }
}

/// The folders that the log holds.
fn folders(texts: &[String]) -> Vec<String> {
    let mut folders: Vec<String> = texts
        .iter()
        .map(|text| serde_json::from_str::<Value>(text).expect("an event is JSON"))
        .filter(|event| event["kind"] == "workspace.recorded")
        .map(|event| {
            event["data"]["folder"]
                .as_str()
                .expect("a folder")
                .to_owned()
        })
        .collect();
    folders.sort_unstable();
    folders
}

/// Two sessions in two folders that stand behind a message whose escapes use up the work of the
/// search: the log holds neither folder, and not one folder for both. Behind a short message it holds
/// the two.
#[test]
fn two_folders_behind_a_long_message_never_become_one() {
    let folder = |name: &str| format!("/srv/{name}/{}%20b", "a".repeat(60));
    // Each has 23 layers, which are more than its share, and the last has more than are read.
    let part = format!(
        "a word a word a word \\{} %{}",
        "x5c".repeat(3),
        "25".repeat(3)
    );
    let mut long = vec![part.clone(); 2000];
    long.push(format!("\\{}", "x5c".repeat(40)));
    for (message, held) in [(vec![part], false), (long, true)] {
        let mut hubbed = hubbed(Vec::new(), Some(guard()));
        let queue = hubbed.hub.own_queue();
        for (n, name) in (1..).zip(["one", "two"]) {
            let at = json!({ "session_id": name, "cwd": folder(name), "message": message });
            let mut started = at.clone();
            started["source"] = "startup".into();
            post(&mut hubbed, n, "SessionStart", started);
            let mut asked = at;
            asked["prompt"] = "go on".into();
            post(&mut hubbed, n + 2, "UserPromptSubmit", asked);
        }
        let texts = hubbed.texts();
        let known = if held {
            Vec::new()
        } else {
            vec![folder("one"), folder("two")]
        };
        assert_eq!(folders(&texts), known, "{held}");
        assert!(texts.iter().all(|text| !text.contains("withheld")));
        assert_eq!(queue.taken().contains("was read in part"), held);
    }
}

/// A call of a sub-agent whose id cannot be searched is left out of the log: it is no call of the
/// session's own agent, as one that names no sub-agent is.
#[test]
fn a_worker_behind_a_text_that_was_withheld_is_not_the_agent_of_the_session() {
    let deep = format!("\\{}", "x5c".repeat(40));
    for (worker, held) in [("a-worker", false), (&*deep, true)] {
        let mut hubbed = hubbed(Vec::new(), Some(guard()));
        let queue = hubbed.hub.own_queue();
        post(
            &mut hubbed,
            1,
            "UserPromptSubmit",
            json!({ "prompt": "go on" }),
        );
        let call = json!({
            "agent_id": worker,
            "agent_type": "Explore",
            "tool_name": "Write",
            "tool_use_id": "t1",
            "tool_input": {},
        });
        post(&mut hubbed, 2, "PreToolUse", call);
        let texts = hubbed.texts();
        let called = |text: &&String| text.contains(r#""kind":"tool.called""#);
        let called = texts.iter().filter(called).count();
        assert_eq!(called, usize::from(!held), "{texts:?}");
        assert_eq!(queue.taken().contains("was read in part"), held);
    }
}

/// The harness submits the notice of a task in the background as a prompt. Nobody typed it, also where a
/// part of its text was withheld and the adapter reads an empty one. What the person typed stays theirs.
#[test]
fn a_notice_with_a_text_that_was_withheld_was_typed_by_nobody() {
    let deep = format!("\\{}", "x5c".repeat(40));
    // One with the form of a secret is withheld as well once patterns are looked for.
    let formed = "postgres://app:Ab3dE5fG7h@db.example/shop";
    for (said, held) in [
        ("the build ended", false),
        (VALUE, false),
        (formed, false),
        (&*deep, true),
    ] {
        for (begins, typed) in [(TASK_NOTIFICATION, false), ("go on: ", true)] {
            let mut hubbed = hubbed(Vec::new(), Some(guard()));
            let queue = hubbed.hub.own_queue();
            let prompt = format!("{begins}{said}");
            post(
                &mut hubbed,
                1,
                "UserPromptSubmit",
                json!({ "prompt": prompt }),
            );
            let texts = hubbed.texts();
            let of = |kind: &str| {
                let kind = format!(r#""kind":"{kind}""#);
                texts.iter().filter(|text| text.contains(&kind)).count()
            };
            assert_eq!(of("turn.started"), 1, "{texts:?}");
            assert_eq!(of("turn.reported"), usize::from(typed), "{texts:?}");
            assert!(!held || queue.taken().contains("was read in part"));
        }
    }
}

/// What a command and a timer write passes the door of the home as what a hook brings does. Without a
/// sanitizer each holds the value.
#[test]
fn what_a_command_and_a_timer_write_passes_the_door() {
    for guarded in [false, true] {
        for command in [false, true] {
            let mut hubbed = hubbed(Vec::new(), guarded.then(guard));
            let texts = vec![event(VALUE)];
            if command {
                let answer = || super::refused(ErrorCode::BadParameter, "It is refused.");
                let (decided, conflict) = (Decided::Refused(answer()), answer());
                let writes = Command::new(
                    move |writing| writing.writer().append(texts).map(|_| decided),
                    conflict,
                );
                let request = Request {
                    method: "POST",
                    path: "/v1/anything",
                    query: "",
                    headers: &[(COMMAND, "019af463-8f9b-7001-8203-040506070809")],
                    body: b"",
                };
                let since = Since {
                    at: hubbed.hub.clock.now(),
                    most: WITHIN,
                };
                let origin = Origin::Posted(since, None, None, None, &super::UNASKED);
                let Served::Waits(waiting) =
                    hubbed
                        .hub
                        .command(&request, "budgets.set", writes, origin, false)
                else {
                    panic!("a command is a job");
                };
                hubbed.hub.answer_kept(waiting.kept_now());
            } else {
                let (sets, ends) = (Vec::new(), Vec::new());
                let batch = Batch { texts, sets, ends };
                let waiting = hubbed.hub.hand_timers(Pending { batch });
                let kept = waiting.expect("the writer takes the job").kept_now();
                hubbed.hub.written(kept).expect("the batch is kept");
            }
            let texts = hubbed.texts();
            assert_eq!(texts.len(), 1, "{texts:?}");
            let holds = |word: &str| texts[0].contains(word);
            let held = (holds("planted"), holds(HANDLE));
            assert_eq!(held, (!guarded, guarded), "{command}: {texts:?}");
        }
    }
}

/// Serves the hook `input` by `reading`, as the socket or the drain does.
fn serve(hubbed: &mut Hubbed, n: u8, input: &str, reading: &AsRead, spooled: bool) {
    let waiting = handed(hubbed, n, input, reading, spooled);
    let answer = hubbed.hub.answer_kept(waiting.kept_now());
    assert_eq!(answer.status, 200);
}

/// Hands the job of the hook `input`, which was read as `reading`, to the writer.
fn handed(hubbed: &mut Hubbed, n: u8, input: &str, reading: &AsRead, spooled: bool) -> Waiting {
    let stamp = format!("189348480{n}000.{}", format!("{n:02x}").repeat(16));
    let host = format!("127.0.0.1:{PORT}");
    let token = hubbed.token.clone();
    let (tested, _) = hive_claude::versions::TESTED[0];
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", token.as_str()),
        (STAMP, stamp.as_str()),
        (HARNESS_VERSION, tested),
    ];
    let request = Request {
        method: "POST",
        path: "/hooks/claude-code",
        query: "",
        headers: &headers,
        body: input.as_bytes(),
    };
    let served = if spooled {
        let note = Note::default();
        (hubbed.hub).serve_spooled(&request, &note, Some(reading), None)
    } else {
        let since = Since {
            at: hubbed.hub.clock.now(),
            most: core::time::Duration::from_secs(30),
        };
        hubbed.hub.serve_since(&request, since, Some(reading))
    };
    let Served::Waits(waiting) = served else {
        panic!("a hook is a job");
    };
    waiting
}

/// A job of an input waits behind others after the input was read. A value that comes into the vault
/// meanwhile stands in no event of it and in nothing that is kept of an end, whether the vault held
/// nothing at the reading, or another value, or was closed. The log says the last.
#[test]
fn a_value_that_comes_between_the_reading_and_the_job_stands_in_no_event() {
    let id = |n: u8| format!("019af463-8f9b-7001-8203-0405060708{n:02}");
    let hook = |point: &str, more: Value| {
        let mut input = json!({
            "hook_event_name": point,
            "session_id": "s1",
            "prompt_id": "p1",
            "cwd": format!("/srv/{VALUE}/shop"),
        });
        for (key, value) in more.as_object().expect("an object") {
            input[key] = value.clone();
        }
        input.to_string()
    };
    let started = hook(
        "SessionStart",
        json!({ "source": "startup", "model": format!("m-{VALUE}") }),
    );
    let line = json!({
        "type": "user",
        "uuid": id(1),
        "parentUuid": null,
        "isSidechain": false,
        "sessionId": id(2),
        "timestamp": "2029-12-31T00:00:00.000Z",
        "cwd": format!("/srv/{VALUE}/shop"),
        "version": hive_claude::versions::TESTED[0].0,
        "message": { "role": "user", "content": "go" },
    });
    for before in ["nothing", "another value", "closed"] {
        for way in ["hook", "spool", "part"] {
            let (sanitizer, told, _) = guarding();
            told.closes((before == "closed").then_some("the key is out of reach"));
            let other = [("vault:acme/tool", TOOL)];
            told.guards(if before == "another value" {
                &other
            } else {
                &[]
            });
            sanitizer.ready();
            let home = Home::new("masked-between").expect("a home of the test");
            let mut hubbed = hubbed(Vec::new(), Some(sanitizer.clone()));
            hubbed.hub.record_ends(Ends::open(home.folder()).0);
            let doors = hubbed.hub.doors();
            let inputs = match way {
                "part" => vec![format!("{line}\n")],
                _ => vec![
                    started.clone(),
                    hook("UserPromptSubmit", json!({ "prompt": VALUE })),
                    hook("StopFailure", json!({ "error": VALUE })),
                ],
            };
            let read: Vec<(String, AsRead)> = (inputs.into_iter())
                .map(|input| (input.clone(), doors.read(input.as_bytes())))
                .collect();
            told.closes(None);
            told.guards(&[(HANDLE, VALUE)]);
            sanitizer.ready();
            for (n, (input, reading)) in (1..).zip(read) {
                if way == "part" {
                    let handing = handing(Source::TranscriptImport, input);
                    let (waiting, _) = hubbed.hub.hand(handing, reading).expect("it is taken");
                    hubbed.hub.written(waiting.kept_now()).expect("it is kept");
                } else {
                    serve(&mut hubbed, n, &input, &reading, way == "spool");
                }
            }
            let case = format!("{before}, {way}");
            let texts = hubbed.texts();
            assert!(texts.iter().any(|text| text.contains(HANDLE)), "{case}");
            for text in &texts {
                assert!(!text.contains("planted"), "{case}: {text}");
            }
            let passed = texts.iter().filter(|text| text.contains("secret.passed"));
            assert_eq!(passed.count(), usize::from(before == "closed"), "{case}");
            let ends = std::fs::read_dir(home.folder().join("taken").join("ends"));
            let ends: Vec<String> = ends
                .expect("the folder of the ends")
                .map(|end| std::fs::read_to_string(end.expect("an entry").path()).expect("text"))
                .collect();
            assert_eq!(ends.len(), usize::from(way != "part"), "{case}");
            for end in ends {
                assert!(end.contains(HANDLE) && !end.contains("planted"), "{end}");
            }
        }
    }
}

/// The start of a session whose model names the value, as its hook gives it.
fn start_with_the_value(cwd: &std::path::Path) -> String {
    json!({
        "hook_event_name": "SessionStart",
        "session_id": "s1",
        "source": "startup",
        "model": format!("m-{VALUE}"),
        "cwd": cwd,
    })
    .to_string()
}

/// A vault that changed since the reading, and that nobody asked about since, is not read yet when the job
/// asks. The sanitizer is then closed for that job alone, and the log says once that its texts passed
/// unchecked.
#[test]
fn a_sanitizer_that_is_closed_at_the_job_alone_is_said() {
    for way in ["hook", "spool", "part"] {
        let (sanitizer, told, _) = guarding();
        told.guards(&[]);
        sanitizer.ready();
        let mut hubbed = hubbed(Vec::new(), Some(sanitizer));
        let input = start_with_the_value("/srv/shop".as_ref());
        let reading = hubbed.hub.doors().read(input.as_bytes());
        told.guards(&[(HANDLE, VALUE)]);
        if way == "part" {
            let (waiting, _) = (hubbed.hub)
                .hand(handing(Source::Hook, input), reading)
                .expect("it is taken");
            hubbed.hub.written(waiting.kept_now()).expect("it is kept");
        } else {
            serve(&mut hubbed, 1, &input, &reading, way == "spool");
        }
        let texts = hubbed.texts();
        let passed = texts.iter().filter(|text| text.contains("secret.passed"));
        assert_eq!(passed.count(), 1, "{way}: {texts:?}");
    }
}

/// A job looks at its first text and not as it is handed over: a value that comes into the vault while the
/// job waits behind another stands in no event.
#[test]
fn a_value_that_comes_while_the_job_waits_for_the_writer_stands_in_no_event() {
    for way in ["hook", "spool", "part"] {
        let (sanitizer, told, _) = guarding();
        told.guards(&[]);
        sanitizer.ready();
        let mut hubbed = hubbed(Vec::new(), Some(sanitizer.clone()));
        let _running = hubbed.hub.hand_over(Holding::start).expect("it starts");
        let (release, released) = std::sync::mpsc::channel::<()>();
        let before = hubbed.hub.write(Box::new(move |_| {
            let _ = released.recv();
            Ok(())
        }));
        let before = before.expect("the writer takes the job");
        let input = start_with_the_value("/srv/shop".as_ref());
        let reading = hubbed.hub.doors().read(input.as_bytes());
        let waiting = if way == "part" {
            let handed = hubbed.hub.hand(handing(Source::Hook, input), reading);
            handed.expect("it is taken").0
        } else {
            handed(&mut hubbed, 1, &input, &reading, way == "spool")
        };
        told.guards(&[(HANDLE, VALUE)]);
        sanitizer.ready();
        drop(release);
        hubbed.hub.written(before.kept_now()).expect("it is kept");
        let kept = waiting.kept_now();
        if way == "part" {
            hubbed.hub.written(kept).expect("it is kept");
        } else {
            assert_eq!(hubbed.hub.answer_kept(kept).status, 200);
        }
        let texts = hubbed.texts();
        assert!(texts.iter().any(|text| text.contains(HANDLE)), "{way}");
        for text in texts {
            assert!(!text.contains("planted"), "{way}: {text}");
        }
    }
}

/// The folder of a session is masked by the values of the reading, so its run is filed by the real folder
/// also where the vault holds another value by the time of the job.
#[test]
fn a_run_is_filed_by_its_real_folder_where_the_vault_changed_since() {
    let home = Home::new("masked-filed-since").expect("a home of the test");
    let shop = home.folder().join(TOOL).join("shop");
    std::fs::create_dir_all(&shop).expect("the folder of the session");
    let (sanitizer, told, _) = guarding();
    told.guards(&[("vault:acme/tool", TOOL)]);
    sanitizer.ready();
    let mut hubbed = hubbed(Vec::new(), Some(sanitizer.clone()));
    let project = ProjectId::new(hubbed.hub.clock.now(), [5; 10]);
    hubbed.hub.declare(Arc::new(Real(project)));
    let input = start_with_the_value(&shop);
    let reading = hubbed.hub.doors().read(input.as_bytes());
    told.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    serve(&mut hubbed, 1, &input, &reading, false);
    assert_eq!(filed(&hubbed), [project]);
}

/// Brings about what the sanitizer knows, over a vault that `told` changes: nothing, the value, another one,
/// or the value in a vault whose matcher is closed or that nobody read since.
fn knows(state: &str, sanitizer: &HomeSanitizer, told: &Told) {
    told.closes((state == "closed").then_some("the key is out of reach"));
    match state {
        "nothing" => told.guards(&[]),
        "another" => told.guards(&[("vault:acme/other", "another planted one")]),
        _ => told.guards(&[(HANDLE, VALUE)]),
    }
    if state != "not read yet" {
        sanitizer.ready();
    }
}

/// Hands a request for a permission whose call is `call` and whose input holds `beside`, as a hook or as a
/// `part`, with the setting steer on and with `between` after its reading. Gives how
/// many requests the log holds, the words of their reports as the store holds them, and the bytes that its
/// job searched for them and for its item.
fn reported(
    sanitizer: &HomeSanitizer,
    (call, beside): (&str, &Value),
    part: bool,
    between: impl FnOnce(),
) -> (usize, Vec<String>, usize) {
    let mut hubbed = hubbed(Vec::new(), Some(sanitizer.clone()));
    let counted = Arc::new(Counted::over(sanitizer));
    hubbed.hub.sanitizer = Arc::clone(&counted) as Arc<dyn Sanitizer>;
    hubbed.hub.door.steer = true;
    let input = json!({
        "hook_event_name": "PermissionRequest",
        "session_id": "s1",
        "prompt_id": "p1",
        "cwd": "/srv/shop",
        "beside": beside,
        "tool_name": "Bash",
        "tool_input": "the call",
    })
    .to_string()
    .replace("\"the call\"", call);
    let read = hubbed.hub.doors().read(input.as_bytes());
    between();
    if part {
        let handing = handing(Source::Hook, input);
        let (waiting, _) = hubbed.hub.hand(handing, read).expect("it is taken");
        hubbed.hub.written(waiting.kept_now()).expect("it is kept");
    } else {
        serve(&mut hubbed, 1, &input, &read, false);
    }
    let texts = hubbed.texts();
    let of = |kind: &str| -> Vec<Value> {
        let events = texts.iter().map(|text| serde_json::from_str(text));
        let events = events.map(|event| event.expect("an event is JSON"));
        events
            .filter(|event: &Value| event["kind"] == kind)
            .collect()
    };
    let requested = of("permission.requested").len();
    let store = hubbed.hub.into_store().expect("the store");
    let words = of("permission.reported").into_iter().map(|event| {
        let asked = event["data"]["on"]["asked"].clone();
        let asked = serde_json::from_value(asked).expect("a reference");
        let body = store.get(&asked).expect("the store holds it");
        String::from_utf8(body).expect("text")
    });
    (requested, words.collect(), counted.bytes())
}

/// The words of a request for a permission are as long as its call. They were searched with the input
/// that they stand in, so its job reports a call without a value and leaves one with a value out, and
/// searches neither, also where a value was masked beside the call. Where another value is known by then,
/// and where the sanitizer was closed at the reading or is at the job, the job searches them itself.
#[test]
fn the_words_of_a_request_are_searched_with_their_input_and_not_on_the_writer() {
    const LONG: usize = 1024 * 1024;
    // What is known at the reading and at the job, whether a call without the value is reported, and
    // whether the job searches it. One with the value never is reported. A vault that nobody read since may
    // have been read by the time at which the words are searched, or not.
    let cases = [
        ("the value", "the value", Some(true), false),
        ("nothing", "the value", Some(true), true),
        ("nothing", "not read yet", None, true),
        ("another", "closed", Some(false), true),
        ("another", "the value", Some(true), true),
        ("nothing", "closed", Some(false), true),
        ("the value", "closed", Some(false), true),
        ("closed", "the value", Some(true), true),
        ("closed", "closed", Some(false), true),
    ];
    for (before, then, passes, searched) in cases {
        for holds in ["nowhere", "at its start", "at its end"] {
            for part in [false, true] {
                let case = format!("{before}, then {then}, the value {holds}, part {part}");
                let (sanitizer, told, _) = guarding();
                // Open once before, so a sanitizer that closes keeps the values that it had.
                sanitizer.ready();
                if before != "the value" {
                    knows(before, &sanitizer, &told);
                }
                let at = |place| if holds == place { VALUE } else { "word" };
                let long = "x ".repeat(LONG / 2);
                let words = format!("{} {long}{}", at("at its start"), at("at its end"));
                let call = json!({ "command": words }).to_string();
                let beside = VALUE.into();
                let (requested, stored, bytes) =
                    reported(&sanitizer, (&call, &beside), part, || {
                        if then != before {
                            knows(then, &sanitizer, &told);
                        }
                    });
                assert_eq!(requested, 1, "{case}");
                match passes {
                    Some(passes) => {
                        assert_eq!(!stored.is_empty(), passes && holds == "nowhere", "{case}")
                    }
                    None => assert!(stored.is_empty() || holds == "nowhere", "{case}"),
                }
                assert!(stored.iter().all(|stored| *stored == call), "{case}");
                // The question of the item shows the start of so long a call and is searched on the writer.
                assert_eq!(bytes >= LONG, searched, "{case}: {bytes}");
            }
        }
    }
}

/// A value that takes the marks of JSON between two strings of a call is found where the input is searched
/// as a whole. Where the adapter reads another text than the one that was searched so, the reading does not
/// say that the words of the call hold no value, and the job searches them: where the escapes of all strings
/// together are too many, and where an empty string stands for one that was withheld.
#[test]
fn words_of_an_input_that_was_not_searched_as_a_whole_are_searched() {
    const OVER_TWO: &str = "planted-one\",\"b\":\"planted-two";
    const OBJECT: &str = "{\"type\":\"planted\",\"key\":\"planted/value\"}";
    const EMPTY: &str = "a\":\"\",\"b\":\"planted-three";
    let (sanitizer, told, _) = guarding();
    told.guards(&[
        ("vault:acme/two", OVER_TWO),
        ("vault:acme/object", OBJECT),
        ("vault:acme/empty", EMPTY),
    ]);
    sanitizer.ready();
    let calls = [
        (r#"{"a":"planted-on\u0065","b":"planted-two"}"#, true),
        (r#"{"type":"planted","key":"planted\/value"}"#, true),
        (r#"{"a":"","b":"planted-three"}"#, true),
        (r#"{"a":"","b":"a word"}"#, false),
    ];
    let layers = |many| {
        json!([
            format!("\\{}", "x5c".repeat(many)),
            format!("%{}", "25".repeat(many))
        ])
    };
    // What stands beside the call, and whether what the adapter reads was searched as a whole then.
    let besides = [
        (layers(2), true),
        (layers(12), false),
        (
            json!({ "a": format!("\\{}", "x5c".repeat(40)), "b": "planted-three" }),
            false,
        ),
    ];
    let mut item = BTreeSet::new();
    for (call, holds) in calls {
        for (beside, whole) in &besides {
            for part in [false, true] {
                let case = format!("{call} beside {beside}, part {part}");
                let (requested, stored, bytes) = reported(&sanitizer, (call, beside), part, || {});
                let words: &[&str] = if holds { &[] } else { &[call] };
                assert_eq!(stored, words, "{case}");
                // An input in which a value goes over the marks of the whole call can hold no request.
                assert!(holds || requested == 1, "{case}");
                if !holds {
                    // The words of the item are searched in each case, and are as long in each.
                    item.insert(bytes - if *whole { 0 } else { call.len() });
                }
            }
        }
    }
    assert_eq!(
        item.len(),
        1,
        "a call that is searched where it need not be: {item:?}"
    );
}

/// Words that do not stand in the input, as an adapter may give them, are searched by the job.
#[test]
fn words_that_do_not_stand_in_the_input_are_searched() {
    let sanitizer = guard();
    let door = JobDoor::of(Some(&sanitizer));
    let calls = door.calls((b"{\"a\":1}", b"{\"a\":1}"), &sanitizer);
    let check = |words: &str| calls.check(Door::Stored {}, words.as_bytes());
    assert_eq!(check("{\"a\":1}"), Checked::Clean);
    assert_eq!(check("other words"), Checked::Clean);
    assert_eq!(check(VALUE), Checked::Rewritten(HANDLE.into()));
    let none = JobDoor::of(None);
    let calls = none.calls((VALUE.as_bytes(), VALUE.as_bytes()), &NoSanitizer);
    let without = calls.check(Door::Stored {}, VALUE.as_bytes());
    assert_eq!(
        without,
        NoSanitizer.check(Door::Stored {}, VALUE.as_bytes())
    );
}

#[test]
fn what_is_kept_of_an_end_holds_no_value() {
    let home = Home::new("masked-ends").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(guard()));
    let (ends, _) = Ends::open(home.folder());
    hubbed.hub.record_ends(ends);
    turn(&mut hubbed);
    let folder = home.folder().join("taken").join("ends");
    let kept: Vec<String> = std::fs::read_dir(folder)
        .expect("the ends are kept")
        .map(|entry| std::fs::read_to_string(entry.expect("an entry").path()).expect("text"))
        .collect();
    assert!(!kept.is_empty());
    for end in kept {
        assert!(end.contains(HANDLE) && !end.contains("plant"), "{end}");
    }
}
