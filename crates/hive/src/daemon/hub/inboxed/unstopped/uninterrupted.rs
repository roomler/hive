//! An interrupt of the person that did not reach its session, in the hub (`inbox/uninterrupted.rs`): the person has one
//! item about it at the run, which goes by itself, and nothing else changes.

use std::sync::atomic::{AtomicUsize, Ordering};

use hive_core::event::session::Interrupted;
use hive_core::event::turn::Ended as TurnEnded;
use hive_core::id::TurnId;
use hive_core::spine::TurnEndCause;
use hive_store::contract::Writer as _;

use super::*;
use crate::daemon::hub::reads::Counted;
use crate::daemon::hub::testing::hub_over;
use crate::daemon::inbox::uninterrupted::{Became, NotInterrupted, STANDS};

impl Case {
    /// The event of an interrupt that the person asks for now.
    fn interrupts(&mut self) -> EventId {
        let (id, text) = self.interrupted();
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
        id
    }

    /// The text of that event, with its id.
    fn interrupted(&mut self) -> (EventId, String) {
        self.ends += 1;
        let at = self.clock.now();
        let mut random = [101; RANDOM_BYTES];
        random[RANDOM_BYTES - 2..].copy_from_slice(&self.ends.to_be_bytes());
        let id = EventId::new(at, random);
        let person = PersonId::new(at, [90; RANDOM_BYTES]);
        let interrupted = Event::new(EventFields {
            id,
            at,
            node: self.hubbed.hub.installation.node,
            source: Source::Hive,
            run: self.place("run"),
            agent: self.place("agent"),
            session: self.place("session"),
            turn: None,
            actor: Some(Actor::Person { person }),
            data: Data::SessionInterrupted(Interrupted {}),
        });
        let text = serde_json::to_string(&interrupted.expect("an event")).expect("a text");
        (id, text)
    }

    /// The event of the end of a turn that a worker ran inside the session.
    fn a_worker_ends_its_turn(&mut self) {
        let at = self.clock.now();
        let ended = Event::new(EventFields {
            id: EventId::new(at, [102; RANDOM_BYTES]),
            at,
            node: self.hubbed.hub.installation.node,
            source: Source::Hook,
            run: self.place("run"),
            agent: Some(AgentId::new(at, [103; RANDOM_BYTES])),
            session: self.place("session"),
            turn: Some(TurnId::new(at, [104; RANDOM_BYTES])),
            actor: None,
            data: Data::TurnEnded(TurnEnded::of(TurnEndCause::Finished {})),
        });
        let text = serde_json::to_string(&ended.expect("an event")).expect("a text");
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
    }

    /// The part says what `became` of `interrupt`.
    fn not_interrupted(&mut self, interrupt: EventId, became: Became) {
        let told = self.failed(interrupt, became);
        let waiting = self.hubbed.hub.not_interrupted(told);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }

    /// What the part says then.
    fn failed(&self, interrupt: EventId, became: Became) -> NotInterrupted {
        NotInterrupted {
            session: self.place("session"),
            run: self.place("run"),
            agent: self.place("agent"),
            interrupt,
            became,
        }
    }

    /// The part says that the interrupt that `cause` records reached the session.
    fn interrupt_over(&mut self, cause: EventId) {
        let of = (self.place("session"), self.place("agent"));
        let waiting = self.hubbed.hub.interrupt_over(of, cause);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.written(kept).expect("the job is kept");
    }
}

/// The person has one item about an interrupt that did not arrive, at the run, however often the part says it and the
/// daemon starts again. It says what Hive knows and how to pause the session again, on a row of its own, and the session
/// is shown as before.
#[test]
fn an_interrupt_that_did_not_arrive_is_one_item_and_changes_nothing_of_the_session() {
    use hive_api::contract::inbox::InboxItemView;
    use hive_tui::page::needs;
    for (became, says) in [
        (Became::NotSent, "the interrupt did not reach the session"),
        (Became::MayArrive, "nothing says that it arrived"),
        (Became::Cut, "the daemon ended first"),
    ] {
        let mut case = Case::not_stopped(true);
        let before = case.state();
        let interrupt = case.interrupts();
        case.clock.advance(ms(20_000));
        case.not_interrupted(interrupt, became);
        let words = case.words();
        let session: SessionId = case.place("session");
        let command = format!("hive steer pause {session}");
        assert!(words.contains(says), "{words}");
        assert_eq!(words.lines().last(), Some(command.as_str()));
        let raised = of_kind(&case.hubbed, "needs_you.raised").remove(0);
        assert_eq!(
            (&raised["run"], &raised["agent"], &raised["session"]),
            (&case.launch["run"], &Value::Null, &Value::Null)
        );
        assert_eq!(raised["data"]["kind"], json!({"kind": "question"}));
        assert_eq!(raised["data"]["recommended"], Value::Null);
        let item: InboxItemView =
            serde_json::from_value(case.items().remove(0)).expect("an item of the API");
        let rows = needs::said(&item, 80);
        let row = format!("{}{command}", needs::MARK);
        assert!(rows.contains(&row), "{rows:#?}");
        for again in ["at once", "after a start"] {
            if again == "after a start" {
                case.restarts();
            }
            case.not_interrupted(interrupt, became);
            assert_eq!(case.written(), [0, 1, 0], "{again}");
            assert_eq!(case.state(), before, "{again}");
        }
    }
}

/// The item goes by itself after an hour, also where the daemon started again meanwhile, and does not come back.
#[test]
fn an_item_about_an_interrupt_goes_by_itself_after_an_hour() {
    let mut case = Case::not_stopped(true);
    let interrupt = case.interrupts();
    case.not_interrupted(interrupt, Became::NotSent);
    case.restarts();
    case.clock.advance(ms(STANDS - 60_001));
    assert!(case.hubbed.hub.fall_due().is_none(), "within the hour");
    case.clock.advance(ms(1));
    let waiting = case.hubbed.hub.fall_due().expect("due after the hour");
    case.hubbed.hub.fell_due(waiting.kept_now());
    assert_eq!(case.items(), Vec::<Value>::new());
    assert_eq!(case.count("needs_you.expired"), 1);
    case.not_interrupted(interrupt, Became::NotSent);
    assert_eq!(case.written(), [0, 1, 0]);
}

/// A later interrupt that reached the session takes the item away, and so do the end of the turn and the end of the
/// session, which the part tells or a hook. One that fails too has its own item in the place of the first, and a stop that
/// fails has as well: a session has one item at a time.
#[test]
fn an_item_about_an_interrupt_goes_with_what_comes_after_it() {
    for after in [
        "arrived",
        "failed",
        "the turn ended",
        "the harness ended",
        "the end",
        "a stop that failed",
    ] {
        let mut case = Case::not_stopped(true);
        let first = case.interrupts();
        case.not_interrupted(first, Became::MayArrive);
        assert_eq!(case.items().len(), 1);
        case.clock.advance(ms(5_000));
        let (cause, left) = match after {
            "arrived" => {
                let cause = case.interrupts();
                case.interrupt_over(cause);
                (cause, None)
            }
            "failed" => {
                let cause = case.interrupts();
                case.not_interrupted(cause, Became::NotSent);
                (cause, Some("did not reach the session"))
            }
            "the turn ended" | "the harness ended" => {
                let (point, more, kind) = if after == "the turn ended" {
                    ("Stop", "", "turn.ended")
                } else {
                    ("SessionEnd", r#","reason":"other""#, "session.ended")
                };
                post(&mut case.hubbed, 6_000, 7, point, more);
                let end = of_kind(&case.hubbed, kind).remove(0);
                let cause = serde_json::from_value(end["id"].clone()).expect("an id");
                (cause, None)
            }
            "the end" => {
                let cause = case.ends(true, 0);
                case.over(cause);
                (cause, None)
            }
            _ => {
                let cause = case.ends(true, 0);
                case.told(Found::Unknown(None));
                (cause, Some("You stopped the session"))
            }
        };
        let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
        assert_eq!(withdrawn.len(), 1, "{after}");
        assert_eq!(
            withdrawn[0]["data"]["cause"],
            json!(cause.to_string()),
            "{after}"
        );
        match left {
            Some(words) => assert!(case.words().contains(words), "{after}: {}", case.words()),
            None => assert_eq!(case.items(), Vec::<Value>::new(), "{after}"),
        }
    }
}

/// The harness of a session is killed while nobody can say what became of the interrupt: the tick that ends the session as
/// lost takes the item away in the same job, by that end.
#[test]
fn an_item_about_an_interrupt_goes_with_the_harness_that_the_watch_finds_gone() {
    let mut case = Case::not_stopped(true);
    let harness = Arc::new(Harness(AtomicBool::new(false)));
    let watched = Arc::clone(&harness) as Arc<dyn Processes>;
    case.hubbed.hub.watch_with(watched);
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
    post_by(&mut case.hubbed, 1_000, 3, "PreToolUse", call, Some("41"));
    case.clock.advance(ms(5_000));
    let interrupt = case.interrupts();
    case.not_interrupted(interrupt, Became::MayArrive);
    let ticks = |case: &mut Case| {
        for _ in 0..2 {
            if let Some(waiting) = case.hubbed.hub.lose_gone() {
                case.hubbed.hub.lost(waiting.kept_now());
            }
        }
    };
    ticks(&mut case);
    assert_eq!(case.items().len(), 1, "the harness runs");
    harness.0.store(true, Ordering::SeqCst);
    ticks(&mut case);
    let ended = of_kind(&case.hubbed, "session.ended");
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert_eq!(case.items(), Vec::<Value>::new());
    let withdrawn = of_kind(&case.hubbed, "needs_you.withdrawn");
    assert_eq!(withdrawn.len(), 1, "{withdrawn:?}");
    assert_eq!(withdrawn[0]["data"]["cause"], ended[0]["id"]);
}

/// The end of a turn of a worker inside the session says nothing of the turn that the person paused: the item comes after
/// it and stands beside it. The end of a turn that came before the interrupt takes nothing away either.
#[test]
fn the_end_of_another_turn_leaves_the_item_about_an_interrupt() {
    let mut case = Case::not_stopped(true);
    post(&mut case.hubbed, 500, 7, "Stop", "");
    post(
        &mut case.hubbed,
        600,
        8,
        "UserPromptSubmit",
        r#","prompt":"On.""#,
    );
    let interrupt = case.interrupts();
    case.a_worker_ends_its_turn();
    case.not_interrupted(interrupt, Became::NotSent);
    assert_eq!(case.written(), [0, 1, 0]);
    let worker = r#","agent_id":"w1","agent_type":"Explore""#;
    post(&mut case.hubbed, 2_000, 9, "SubagentStart", worker);
    post(&mut case.hubbed, 2_100, 10, "SubagentStop", worker);
    assert_eq!(case.written(), [0, 1, 0]);
    post(&mut case.hubbed, 2_200, 11, "Stop", "");
    assert_eq!(case.written(), [0, 1, 1]);
}

/// The hook that tells the end of a turn reads the session only where a question waits at its run that can be such an item:
/// it comes at each turn of each session, and a session may be long.
#[test]
fn the_end_of_a_turn_reads_the_log_only_where_an_interrupt_waits() {
    const EVENTS: usize = 400;
    let mut case = Case::not_stopped(true);
    for _ in 0..EVENTS {
        case.interrupts();
    }
    let (texts, node) = (case.hubbed.texts(), case.hubbed.hub.installation.node);
    let gave = Arc::new(AtomicUsize::new(0));
    let clock = Arc::clone(&case.clock);
    let mut hubbed = hub_over(
        11,
        |mut store| {
            store.append(texts).expect("the store takes the log");
            Counted {
                store,
                gave: Arc::clone(&gave),
            }
        },
        move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = clock;
            parts.installation.node = node;
            parts.door.steer = true;
            let given = Given {
                token: Some(token),
                sanitizer: Some(Arc::new(Clean)),
                ..Given::default()
            };
            Hub::with(parts, given)
        },
    );
    // How many events the store gives while the hub takes a hook.
    let read = |hubbed: &mut Hubbed<Counted>, seed: u8, point: &str| {
        let before = gave.load(Ordering::SeqCst);
        let input = format!(
            r#"{{"hook_event_name":"{point}","session_id":"s1","prompt_id":"p1","cwd":"/work/shop","prompt":"On."}}"#
        );
        let (ms, seed) = (
            T0 + 2_000 + u64::from(seed),
            format!("{seed:02x}").repeat(16),
        );
        let (stamp, bearer) = (format!("{ms}.{seed}"), hubbed.token.clone());
        let headers = [(STAMP, stamp.as_str())];
        let path = "/hooks/claude-code";
        let answer = hubbed.ask("POST", path, &bearer, &headers, input.as_bytes());
        assert_eq!(answer.status, 200, "{input}");
        gave.load(Ordering::SeqCst) - before
    };
    let of = |hubbed: &Hubbed<Counted>, kind: &str| -> Vec<Value> {
        let texts = hubbed.texts().into_iter();
        let events = texts.map(|text| serde_json::from_str(&text).expect("an event"));
        events
            .filter(|event: &Value| event["kind"] == kind)
            .collect()
    };
    assert!(read(&mut hubbed, 20, "Stop") < EVENTS, "no item waits");
    assert_eq!(of(&hubbed, "turn.ended").len(), 1);
    read(&mut hubbed, 21, "UserPromptSubmit");

    let (interrupt, text) = case.interrupted();
    hubbed.hub.grow(vec![text]).expect("the log grows");
    let told = case.failed(interrupt, Became::NotSent);
    let waiting = hubbed.hub.not_interrupted(told);
    let kept = waiting.expect("the writer takes the job").kept_now();
    hubbed.hub.written(kept).expect("the job is kept");
    let mut raised = of(&hubbed, "needs_you.raised").remove(0);
    assert!(
        read(&mut hubbed, 22, "UserPromptSubmit") < EVENTS,
        "no turn ended"
    );
    assert!(read(&mut hubbed, 23, "Stop") >= EVENTS, "the item waits");
    assert_eq!(of(&hubbed, "needs_you.withdrawn").len(), 1);

    // The same item at another run.
    let at = case.clock.now();
    raised["id"] = json!(EventId::new(at, [105; RANDOM_BYTES]));
    raised["run"] = json!(RunId::new(at, [106; RANDOM_BYTES]));
    raised["data"]["id"] = json!(NeedsYouId::new(at, [107; RANDOM_BYTES]));
    hubbed
        .hub
        .grow(vec![raised.to_string()])
        .expect("the log grows");
    read(&mut hubbed, 24, "UserPromptSubmit");
    assert!(
        read(&mut hubbed, 25, "Stop") < EVENTS,
        "it waits at another run"
    );
    assert_eq!(of(&hubbed, "turn.ended").len(), 3);
    assert_eq!(of(&hubbed, "needs_you.withdrawn").len(), 1);
}

/// The interrupt that arrived takes the item about a stop away no more than that of another matter.
#[test]
fn an_interrupt_that_arrived_leaves_what_was_told_of_a_stop() {
    let mut case = Case::new(true);
    case.told(Found::Runs(4321));
    case.clock.advance(ms(1_000));
    let cause = case.interrupts();
    case.interrupt_over(cause);
    assert!(case.words().contains("You stopped the session"));
}

/// Nothing is written of an interrupt that the log does not hold or that is over, of a session that Hive did not launch,
/// and with the setting steer off.
#[test]
fn nothing_is_written_of_an_interrupt_that_is_over_or_that_nobody_recorded() {
    for why in [
        "not recorded",
        "the turn ended",
        "the session ended",
        "not launched",
        "steer is off",
    ] {
        let mut case = Case::not_stopped(why != "steer is off");
        if why == "not launched" {
            let (mut hubbed, clock) = hubbed_of(
                Arc::new(ClaudeCode::observing()),
                true,
                Some(Arc::new(Clean)),
            );
            post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
            post(&mut hubbed, 1, 2, "UserPromptSubmit", r#","prompt":"Go.""#);
            case = Case {
                launch: of_kind(&hubbed, "session.started").remove(0),
                hubbed,
                clock,
                ends: 0,
                brief: None,
            };
        }
        let mut interrupt = case.interrupts();
        case.clock.advance(ms(1_000));
        match why {
            "not recorded" => interrupt = EventId::new(case.clock.now(), [99; RANDOM_BYTES]),
            "the turn ended" => post(&mut case.hubbed, 1_500, 7, "Stop", ""),
            "the session ended" => {
                case.ends(false, 0);
            }
            _ => {}
        }
        case.not_interrupted(interrupt, Became::NotSent);
        assert_eq!(case.written(), [0; 3], "{why}");
    }
}
