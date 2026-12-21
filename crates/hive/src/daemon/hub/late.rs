//! The ends taken again (the module doc of the hub): a call closes as the end of its turn closed
//! what stood at it, whatever the order in which the hooks of the turn reach the daemon, and
//! across a restart between the end and the late hook. The hooks are those of a call that the
//! person refused at its question, `PreToolUse`, `PermissionRequest` and `Interrupt` whose reason
//! is `permission_denied`, and of a call that the person stopped, with the reason `stop`. Each is
//! played through the adapter of the tests that closes (`closer.rs`), in every order of arrival
//! after the start of the session, each hook with its stamp, and the log of each order holds the
//! events of the log of the harness's order, as a set: the log keeps the order in which the inputs
//! came, so an input that comes late stands after what came before it.

use std::collections::BTreeSet;
use std::sync::Arc;

use hive_store::contract::Writer as _;
use hive_testkit::runner::home::Home;

use super::closer::Closer;
use super::testing::{Hubbed, hub_with};
use super::{Given, Hub};
use crate::daemon::ends::Ends;
use crate::daemon::stamp::STAMP;
use crate::daemon::taken::Taken;

/// The time of the start of a case, in milliseconds since the epoch.
const T0: u64 = 1_893_484_800_000;

/// A hub of the adapter that closes, over a store that holds `texts`, with the records of `home`
/// where there is one, read by a daemon that started `generation` milliseconds after the start of
/// the case.
fn hubbed(texts: Vec<String>, home: Option<&Home>, generation: i64) -> Hubbed {
    let mut hubbed = hub_with(7, move |mut parts, token| {
        parts.adapters = vec![Arc::new(Closer::new())];
        if !texts.is_empty() {
            parts
                .store
                .append(texts)
                .expect("the store takes the log of the start before");
        }
        Hub::with(
            parts,
            Given {
                token: Some(token),
                ..Given::default()
            },
        )
    });
    if let Some(home) = home {
        let at = i64::try_from(T0).expect("a time") + generation;
        let at = hive_core::time::Timestamp::from_unix_millis(at).expect("a time");
        // The store of the test is made again from its log, with the positions of its changes, so
        // the record of the takes is read against what the store knows, as a daemon reads it
        // (`taken.rs`).
        let (taken, _) = Taken::open(home.folder(), at, |at| hubbed.hub.knows(at));
        hubbed.hub.record_takes(taken);
        let (ends, said) = Ends::open(home.folder());
        assert!(said.is_empty(), "{said:?}");
        hubbed.hub.record_ends(ends);
    }
    hubbed
}

/// A hook, as the harness gives it, stamped `ms` after the start of the case with a seed of its
/// own.
struct Hook {
    ms: u64,
    seed: u8,
    input: String,
}

fn hook(ms: u64, seed: u8, point: &str, more: &str) -> Hook {
    Hook {
        ms,
        seed,
        input: format!(
            r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
        ),
    }
}

fn post(hubbed: &mut Hubbed, hook: &Hook) {
    let stamp = format!(
        "{}.{}",
        T0 + hook.ms,
        format!("{:02x}", hook.seed).repeat(16)
    );
    let token = hubbed.token.clone();
    let answer = hubbed.ask(
        "POST",
        "/hooks/claude-code",
        &token,
        &[(STAMP, stamp.as_str())],
        hook.input.as_bytes(),
    );
    assert_eq!(answer.status, 200, "{}", hook.input);
}

fn start() -> Hook {
    Hook {
        ms: 0,
        seed: 1,
        input: r#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#
            .to_owned(),
    }
}

/// The hooks of a call of `tool` that the harness ends at an interrupt of `reason`: its
/// `PreToolUse`, its `PermissionRequest` and the `Interrupt`, in the harness's order.
fn case(tool: &str, reason: &str) -> [Hook; 3] {
    [
        hook(
            10,
            2,
            "PreToolUse",
            &format!(r#","tool_name":"{tool}","tool_use_id":"toolu_01","tool_input":{{}}"#),
        ),
        hook(
            20,
            3,
            "PermissionRequest",
            &format!(r#","tool_name":"{tool}","tool_input":{{}}"#),
        ),
        hook(
            30,
            4,
            "Interrupt",
            &format!(r#","source":"user","reason":"{reason}""#),
        ),
    ]
}

/// Every order of three hooks.
const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

/// The outcome of the end of the call in the log, and whether the log holds a decision `deny`.
fn closed(texts: &[String]) -> (Vec<String>, usize) {
    let events: Vec<serde_json::Value> = texts
        .iter()
        .map(|text| serde_json::from_str(text).expect("an event of the log reads"))
        .collect();
    let of = |kind: &str| {
        events
            .iter()
            .filter(move |event| event["kind"] == kind)
            .collect::<Vec<_>>()
    };
    let outcomes = of("tool.finished")
        .iter()
        .map(|event| {
            event["data"]["outcome"]
                .as_str()
                .unwrap_or("none")
                .to_owned()
        })
        .collect();
    let denied = of("permission.decided")
        .iter()
        .filter(|event| event["data"]["verdict"] == "deny")
        .count();
    (outcomes, denied)
}

/// Plays `hooks` in `order` after the start of the session, with a restart of the daemon after the
/// first `restart` hooks of the order where it is given, and every hook again at the end, and
/// gives the events of the log, as a set. The projection of what stands open, the writer's view of
/// it and a rebuild of it from the log agree.
fn play(hooks: &[Hook; 3], order: [usize; 3], restart: Option<usize>) -> BTreeSet<String> {
    let home = Home::new("ends-taken-again").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(&home), 0);
    post(&mut hubbed, &start());
    for (n, at) in order.iter().enumerate() {
        if restart == Some(n) {
            let texts = hubbed.texts();
            drop(hubbed);
            hubbed = self::hubbed(texts, Some(&home), 100);
        }
        post(&mut hubbed, &hooks[*at]);
    }
    let texts = hubbed.texts();
    for at in order {
        post(&mut hubbed, &hooks[at]);
    }
    assert_eq!(
        hubbed.texts(),
        texts,
        "every hook that comes again writes nothing"
    );
    // The writer's view takes the last job at the start of the next: a hook of another session.
    post(
        &mut hubbed,
        &Hook {
            ms: 5_000,
            seed: 200,
            input: r#"{"hook_event_name":"SessionStart","session_id":"s2","cwd":"/work/shop","source":"startup"}"#
                .to_owned(),
        },
    );
    let [live, writer, rebuilt] = hubbed.outstanding();
    assert_eq!(live, writer, "the projection and the writer's view agree");
    assert_eq!(live, rebuilt, "the projection is that of a rebuild");
    texts.into_iter().collect()
}

/// A call that the person refused at its question closes `refused` with its `deny` in every order
/// in which its hooks reach the daemon, a `PreToolUse` that comes after the `Interrupt` among them,
/// and the log of each order holds the events of that of the harness's order.
#[test]
fn a_call_refused_by_the_person_closes_refused_whatever_the_order_of_its_hooks() {
    for tool in ["Write", "Skill"] {
        let hooks = case(tool, "permission_denied");
        let harness = play(&hooks, ORDERS[0], None);
        let texts: Vec<String> = harness.iter().cloned().collect();
        assert_eq!(
            closed(&texts),
            (vec!["refused".to_owned()], 1),
            "{tool}: the harness's order"
        );
        for order in ORDERS {
            let played = play(&hooks, order, None);
            let texts: Vec<String> = played.iter().cloned().collect();
            assert_eq!(
                closed(&texts),
                (vec!["refused".to_owned()], 1),
                "{tool}: the order {order:?}"
            );
            assert_eq!(played, harness, "{tool}: the log of the order {order:?}");
        }
    }
}

/// A call that the person stopped closes `interrupted`, with no decision, in every order (decision
/// D56): the end taken again after the late `PreToolUse` closes it by the reason of its own input.
#[test]
fn a_call_stopped_by_the_person_closes_interrupted_whatever_the_order_of_its_hooks() {
    let hooks = case("Bash", "stop");
    let harness = play(&hooks, ORDERS[0], None);
    for order in ORDERS {
        let played = play(&hooks, order, None);
        let texts: Vec<String> = played.iter().cloned().collect();
        assert_eq!(
            closed(&texts),
            (vec!["interrupted".to_owned()], 0),
            "the order {order:?}"
        );
        assert_eq!(played, harness, "the log of the order {order:?}");
    }
}

/// A daemon that restarts between the `Interrupt` and a `PreToolUse` that comes after it reads the
/// input of the end from its home, and closes the call as the harness ended it.
#[test]
fn a_restart_between_the_end_and_the_late_hook_keeps_the_closing_of_the_end() {
    for (reason, outcome, denied) in [
        ("permission_denied", "refused", 1),
        ("stop", "interrupted", 0),
    ] {
        let hooks = case("Write", reason);
        let harness = play(&hooks, ORDERS[0], None);
        for order in ORDERS {
            let Some(end) = order.iter().position(|at| *at == 2) else {
                continue;
            };
            let Some(pre) = order.iter().position(|at| *at == 0) else {
                continue;
            };
            if pre < end {
                continue;
            }
            let played = play(&hooks, order, Some(end + 1));
            let texts: Vec<String> = played.iter().cloned().collect();
            assert_eq!(
                closed(&texts),
                (vec![outcome.to_owned()], denied),
                "{reason}: the order {order:?}, restarted after the end"
            );
            assert_eq!(played, harness, "{reason}: the log of the order {order:?}");
        }
    }
}

/// A hook that reaches the daemon after the end of its session, though the harness ran it before
/// the end of its turn, finds no end of its turn, and the call that it opens stays open in the
/// log, as the module doc of `open.rs` says: the hub takes no end again after it, and what stands
/// open, which holds nothing of the session at or before its end, holds nothing of the call.
#[test]
fn a_hook_after_the_end_of_its_session_leaves_its_call_open() {
    let home = Home::new("ends-after-session").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(&home), 0);
    post(&mut hubbed, &start());
    let [pre, _, interrupt] = case("Write", "permission_denied");
    post(&mut hubbed, &interrupt);
    post(
        &mut hubbed,
        &hook(40, 5, "SessionEnd", r#","reason":"prompt_input_exit""#),
    );
    let before = hubbed.texts().len();
    post(&mut hubbed, &pre);
    let texts = hubbed.texts();
    let kinds: Vec<String> = texts[before..]
        .iter()
        .map(|text| {
            let event: serde_json::Value =
                serde_json::from_str(text).expect("an event of the log reads");
            event["kind"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    assert_eq!(
        kinds,
        ["tool.called"],
        "the late hook writes its call, and no end is taken again"
    );
    assert_eq!(closed(&texts), (Vec::new(), 0), "nothing closes the call");
    // The writer's view takes the last job at the start of the next: a hook of another session.
    post(
        &mut hubbed,
        &Hook {
            ms: 5_000,
            seed: 200,
            input: r#"{"hook_event_name":"SessionStart","session_id":"s2","cwd":"/work/shop","source":"startup"}"#
                .to_owned(),
        },
    );
    let [live, writer, rebuilt] = hubbed.outstanding();
    assert_eq!(live, writer, "the projection and the writer's view agree");
    assert_eq!(live, rebuilt, "the projection is that of a rebuild");
    let called: serde_json::Value =
        serde_json::from_str(&texts[before]).expect("the call of the log reads");
    let session =
        serde_json::from_value(called["session"].clone()).expect("the call names its session");
    assert!(
        live.standing(session).is_empty(),
        "what stands open holds nothing of the session that ended"
    );
}

/// The hub keeps the input of an end of a turn while its session stands, and forgets it on the
/// tick after the end of the session, with its file.
#[test]
fn the_input_of_an_end_goes_with_the_end_of_its_session() {
    let home = Home::new("ends-forgotten").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(&home), 0);
    post(&mut hubbed, &start());
    let [_, _, interrupt] = case("Write", "permission_denied");
    post(&mut hubbed, &interrupt);
    hubbed.hub.forget_takes().run();
    assert_eq!(hubbed.hub.ends_kept(), 1, "the session stands");
    post(
        &mut hubbed,
        &hook(40, 5, "SessionEnd", r#","reason":"prompt_input_exit""#),
    );
    hubbed.hub.forget_takes().run();
    assert_eq!(hubbed.hub.ends_kept(), 0, "the session ended");
    let (ends, _) = Ends::open(home.folder());
    assert!(ends.is_empty(), "the file went with it");
}

/// The part of the tick under the lock of the hub does not take the record of the inputs of the
/// ends, which the job of a hook holds across its writes: it returns while another thread still
/// holds that record, and the forget of the ends, run apart from the hub, forgets what is due once
/// the record is free.
#[test]
fn the_hub_forgets_the_ends_apart_while_their_record_is_held() {
    let wait = std::time::Duration::from_secs(30);
    let home = Home::new("ends-held").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(&home), 0);
    post(&mut hubbed, &start());
    let [_, _, interrupt] = case("Write", "permission_denied");
    post(&mut hubbed, &interrupt);
    post(
        &mut hubbed,
        &hook(40, 5, "SessionEnd", r#","reason":"prompt_input_exit""#),
    );
    let ends = Arc::clone(&hubbed.hub.ends);
    let let_go = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (held, holding) = std::sync::mpsc::channel::<()>();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let holder = {
        let let_go = Arc::clone(&let_go);
        std::thread::spawn(move || {
            let record = ends
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = held.send(());
            let _ = released.recv_timeout(wait);
            let_go.store(true, std::sync::atomic::Ordering::SeqCst);
            drop(record);
        })
    };
    holding
        .recv_timeout(wait)
        .expect("the other thread holds the record");
    let forgetting = hubbed.hub.forget_takes();
    assert!(
        !let_go.load(std::sync::atomic::Ordering::SeqCst),
        "the part under the lock of the hub returns while the other thread still holds the record"
    );
    let forgets = std::thread::spawn(move || forgetting.run());
    drop(release);
    holder.join().expect("the other thread lets go");
    forgets.join().expect("the forget of the ends ends");
    assert_eq!(hubbed.hub.ends_kept(), 0, "the forget apart forgot the end");
}

/// The files of the inputs of the ends of many sessions that ended go off every lock: the record
/// forgets them in memory and gives their files, a hook that keeps an end of its own in that
/// record is answered before they are removed, and the removal takes them and leaves the new one.
/// A tick after a long load found the ends of 14,005 sessions due, whose removal under the lock of
/// the hub held every hook for 19.5 s.
#[test]
fn a_hook_is_answered_while_the_files_of_many_ended_sessions_go() {
    const SESSIONS: u64 = 200;
    let home = Home::new("ends-many").expect("a home of the test");
    let mut hubbed = hubbed(Vec::new(), Some(&home), 0);
    let of = |n: u64, ms: u64, seed: u8, point: &str, more: &str| Hook {
        ms: n * 100 + ms,
        seed,
        input: format!(
            r#"{{"hook_event_name":"{point}","session_id":"s{n}","prompt_id":"p1","cwd":"/work/shop"{more}}}"#
        ),
    };
    let started = |n: u64| of(n, 0, 1, "SessionStart", r#","source":"startup""#);
    let interrupted = |n: u64| {
        of(
            n,
            30,
            4,
            "Interrupt",
            r#","source":"user","reason":"permission_denied""#,
        )
    };
    for n in 1..=SESSIONS {
        post(&mut hubbed, &started(n));
        post(&mut hubbed, &interrupted(n));
        post(
            &mut hubbed,
            &of(n, 40, 5, "SessionEnd", r#","reason":"prompt_input_exit""#),
        );
    }
    let many = usize::try_from(SESSIONS).expect("a small count");
    assert_eq!(hubbed.hub.ends_kept(), many, "an end of each session");
    let gone = hubbed.hub.forget_takes().forgotten();
    assert_eq!(gone.len(), many, "the file of each session that ended goes");
    assert_eq!(hubbed.hub.ends_kept(), 0, "the record forgot them");
    let late = SESSIONS + 1;
    post(&mut hubbed, &started(late));
    post(&mut hubbed, &interrupted(late));
    assert_eq!(
        hubbed.hub.ends_kept(),
        1,
        "the end of the hook answered meanwhile"
    );
    assert_eq!(
        Ends::open(home.folder()).0.len(),
        many + 1,
        "the files wait for their removal"
    );
    assert!(gone.remove().is_none(), "every file is removed");
    assert_eq!(
        Ends::open(home.folder()).0.len(),
        1,
        "the removal leaves the end kept meanwhile"
    );
}
