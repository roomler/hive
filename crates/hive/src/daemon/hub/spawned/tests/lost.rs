//! While what some events of the log said is lost: the person is asked about a worker after every rule, once for a
//! session (`crate::enforce::lost`, `placing/lost.rs`).

use std::num::NonZeroU64;
use std::sync::atomic::AtomicU64;

use hive_core::event::permission::{Decided, Requested};
use hive_core::event::{EventKey, KindName};

use super::*;
use crate::daemon::placing::lost::Told;
use crate::enforce::lost::question;

/// The hook before the call `call` of a reviewer, in a session that asks the person.
fn asking(call: &str) -> Value {
    let mut hook = reviewer(call);
    hook["permission_mode"] = json!("default");
    hook
}

/// What the person reads where `events` events are lost.
fn question_of(events: u64) -> String {
    question(Told::new(NonZeroU64::new(events).expect("a number"), 0).into())
}

/// A session at `level` whose log lost as many events as the number says that is given beside it.
fn losing(home: &str, level: Level, rules: Vec<Definition>) -> (Played, Arc<AtomicU64>) {
    let home = Homely::new(home);
    home.limits("[limits]\nbudget_per_day_usd = 1000.0\n");
    let played = played_beside(VERSION, home, Some(level), false, rules);
    let events = Arc::new(AtomicU64::new(1));
    let lost = Arc::clone(&events);
    let lost = Lost::counted(move || lost.load(Ordering::SeqCst));
    played.desk.counts_lost(lost);
    (played, events)
}

impl Played {
    /// What the harness is told to do with the call of `hook`, and the reason that stands beside it.
    fn told(&mut self, hook: Value) -> (String, String, Value) {
        let told = self.posts(hook)["hookSpecificOutput"].take();
        let of = |name: &str| told[name].as_str().unwrap_or_default().to_owned();
        let (does, reason) = (of("permissionDecision"), of("permissionDecisionReason"));
        (does, reason, told)
    }

    /// The harness asks the person about the call `call` on the stream of its session, and `yes` says what they say. A
    /// yes lets the call run. The hook of the permission comes as well, and holds nothing.
    fn person_says(&mut self, call: &str, yes: bool) {
        let mut asks = asking(call);
        asks["hook_event_name"] = json!("PermissionRequest");
        assert_eq!(self.posts(asks), Value::Null, "{call}: {RULES}");
        self.keeps_of(call, KindName::of::<Requested>(), None);
        if yes {
            self.posts(result(call, &format!("w-{call}"), model("opus").as_str()));
        } else {
            let mut refused = reviewer(call);
            refused["hook_event_name"] = json!("PermissionDenied");
            self.posts(refused);
        }
    }

    /// The log takes the event of `kind` about the permission of the call `call`, with `data` or with that of the call, as
    /// the stream of its session says it.
    fn keeps_of(&mut self, call: &str, kind: KindName, data: Option<Value>) {
        let events = self.hubbed.texts();
        let mut event = (events.iter())
            .map(|text| serde_json::from_str::<Value>(text).expect("an event"))
            .find(|event| event["kind"] == "tool.called" && event["data"]["harness_id"] == call)
            .expect("the log holds the call");
        let session = serde_json::from_value(event["session"].clone()).expect("a session");
        event["kind"] = json!(kind);
        event["id"] = json!(EventId::derived(&EventKey {
            session,
            kind,
            harness_id: ExternalId::from_reported(call).expect("an id"),
        }));
        event["source"] = json!("launch_stream");
        if let Some(data) = data {
            event["data"] = data;
        }
        self.keeps(&event);
    }

    /// What the rule of the router asked for in the log, with what was done of it.
    fn of_the_router(&self) -> Vec<String> {
        let of = |event: &Event| match &event.data {
            Data::RuleDecided(decided) if decided.rule.as_str() == crate::enforce::NAME => {
                Some(format!("{:?} {:?}", decided.asked, decided.done))
            }
            _ => None,
        };
        self.events().iter().filter_map(of).collect()
    }
}

/// A rule of the person for the calls of a reviewer, which does `act`.
fn of_the_person(act: Act) -> Vec<Definition> {
    vec![Definition {
        name: "no-reviewer".parse().expect("a name"),
        at: vec![Point::ToolAboutToRun],
        when: When {
            input: vec!["reviewer".to_owned()],
            ..When::default()
        },
        act,
        unreachable: Unreachable::Open,
        reports: false,
    }]
}

/// The router answers as it does where nothing is lost, and the worker waits for the person as it was placed. Where
/// the harness asks nobody the call is refused, since there is no yes to wait for.
#[test]
fn a_worker_waits_for_the_person_where_the_router_placed_it() {
    for level in [Level::Advise, Level::Enforce] {
        let (mut played, _) = losing("hub-lost", level, Vec::new());
        let (does, reason, told) = played.told(reviewer("toolu_0"));
        assert_eq!(does, "deny", "{level:?}: {told}");
        assert!(reason.contains("nobody is asked in this session"), "{told}");
        assert_eq!(played.desk.stands(), (0, 0), "{level:?}: {RULES}");
        // What the router made of it or advised stays in the log beside the refusal.
        let placed = match level {
            Level::Enforce => "Rewrite Applied",
            _ => "AddContext Applied",
        };
        assert_eq!(
            played.of_the_router(),
            [placed, "Deny Applied"],
            "{level:?}"
        );

        let (does, reason, told) = played.told(asking("toolu_1"));
        assert_eq!((does.as_str(), reason), ("ask", question_of(1)), "{told}");
        let model_of = told["updatedInput"]["model"].as_str();
        let advice = told["additionalContext"].as_str();
        match level {
            Level::Enforce => assert_eq!((model_of, advice), (Some("opus"), None), "{told}"),
            _ => assert!(model_of.is_none() && advice.is_some(), "{told}"),
        }
        let of_router = played.of_the_router();
        assert_eq!(of_router.last().map(String::as_str), Some("Hold Applied"));
        assert_eq!(played.desk.stands(), (1, 1), "it holds its price: {RULES}");
        played.person_says("toolu_1", true);
        assert_eq!(played.of_the_router(), of_router, "one question: {RULES}");
        let decided = played
            .events()
            .into_iter()
            .find_map(|event| match &event.data {
                Data::PlacementDecided(decided) if decided.level != Level::Shadow => {
                    Some(decided.level)
                }
                _ => None,
            });
        assert_eq!(decided, Some(level), "it runs as it was placed: {RULES}");
    }
    // In shadow the router asks about no worker.
    let mut played = played(Homely::new("hub-lost-shadow"), Some(Level::Shadow));
    played.desk.counts_lost(Lost::counted(|| 2));
    assert_eq!(played.posts(asking("toolu_1")), Value::Null, "{RULES}");
}

/// What the person forbids by a rule of their own is not lost, so nobody asks them whether it may start. Where their
/// rule asks them itself, that question says of the lost event as well.
#[test]
fn a_rule_of_the_person_comes_before_the_question() {
    for level in [Level::Advise, Level::Enforce] {
        let denies = Act::Deny {
            reason: "no reviewer today".to_owned(),
        };
        let (mut played, _) = losing("hub-lost-denied", level, of_the_person(denies));
        let (does, reason, told) = played.told(asking("toolu_1"));
        assert_eq!(does, "deny", "{level:?}: {told}");
        assert!(reason.contains("no reviewer today"), "{level:?}: {told}");
        assert!(!reason.contains("is lost"), "{level:?}: {told}");
        assert_eq!(played.desk.stands(), (0, 0), "{level:?}: {RULES}");

        let holds = Act::Hold {
            reason: "read it first".to_owned(),
        };
        let (mut played, _) = losing("hub-lost-held", level, of_the_person(holds));
        let (does, reason, told) = played.told(asking("toolu_1"));
        assert_eq!(does, "ask", "{level:?}: {told}");
        assert_eq!(reason, format!("read it first. {}", question_of(1)));
        let holds = played
            .of_the_router()
            .iter()
            .any(|of| of.starts_with("Hold"));
        assert!(!holds, "one rule holds it: {level:?}");
        // The yes to it was one to the lost event too, and their rule asks on.
        played.person_says("toolu_1", true);
        let (does, reason, told) = played.told(asking("toolu_2"));
        assert_eq!(
            (does.as_str(), reason.as_str()),
            ("ask", "read it first"),
            "{told}"
        );
    }
}

/// The rules give no answer in time, whether they were asked or no time was left for that. At advise the worker would
/// start then, so the person is asked, and is told that nothing holds it. At enforce it is refused as ever.
#[test]
fn a_worker_is_asked_about_too_where_the_rules_give_no_answer_in_time() {
    for level in [Level::Advise, Level::Enforce] {
        for (behind, mode) in [
            (640, "default"),
            (700, "default"),
            (640, "dontAsk"),
            (700, "dontAsk"),
        ] {
            let case = format!("{level:?}, {behind} ms, {mode}: {RULES}");
            let (mut played, go) = awaited(for_one("hub-lost-late"), level);
            played.desk.counts_lost(Lost::counted(|| 1));
            let mut call = asking("toolu_1");
            call["permission_mode"] = json!(mode);
            played.behind = behind;
            let kept = played.handed((9, AskedBefore::default()), true, call);
            assert!(kept.again().is_none(), "{case}");
            let answer = played.hubbed.hub.answer_kept(kept);
            let told: Value = serde_json::from_slice(&answer.body).expect("an answer");
            let told = &told["hookSpecificOutput"];
            let reason = told["permissionDecisionReason"]
                .as_str()
                .unwrap_or_default();
            let said = played.said.taken();
            if level == Level::Enforce {
                assert_eq!(told["permissionDecision"], "deny", "{case}: {told}");
                assert!(reason.contains("nothing was started"), "{case}: {told}");
                assert!(!reason.contains("is lost"), "{case}: {told}");
                continue;
            }
            assert!(reason.starts_with(&question_of(1)), "{case}: {told}");
            assert!(
                reason.contains("no budget and no other limit holds it"),
                "{case}: {told}"
            );
            let (does, says, held) = match mode {
                "default" => ("ask", "the person is asked about the worker", 1),
                _ => ("deny", "nobody is asked in its session", 0),
            };
            assert_eq!(told["permissionDecision"], does, "{case}: {told}");
            assert!(said.contains(says), "{case}: {said}");
            assert_eq!(played.desk.stands(), (held, held), "{case}");
            drop(go);
        }
    }
}

/// Twenty workers of a session are one question once the person said yes. One more lost event asks again. A no is no
/// yes, and neither is a call that ran without a word of the person: its question never came to the harness, or the log
/// holds no request of the harness for it.
#[test]
fn one_yes_of_the_person_holds_for_the_session_until_more_is_lost() {
    let (mut played, events) = losing("hub-lost-once", Level::Enforce, Vec::new());
    let asks = |played: &mut Played, call: &str| {
        let (does, reason, told) = played.told(asking(call));
        assert_eq!(told["updatedInput"]["model"], "opus", "{call}: {told}");
        assert_eq!(does == "ask", !reason.is_empty(), "{call}: {told}");
        does == "ask"
    };
    assert!(asks(&mut played, "toolu_1"));
    played.person_says("toolu_1", false);
    assert!(asks(&mut played, "toolu_2"), "a no is no yes");
    played.person_says("toolu_2", true);
    let asked = (3..23).filter(|n| asks(&mut played, &format!("toolu_{n}")));
    assert_eq!(asked.count(), 0, "{RULES}");
    events.store(2, Ordering::SeqCst);
    assert!(asks(&mut played, "toolu_50"), "one more is lost");
    played.person_says("toolu_50", true);
    assert!(!asks(&mut played, "toolu_51"));
    // Less is lost, as after a repair: the yes was to more than that.
    events.store(1, Ordering::SeqCst);
    assert!(!asks(&mut played, "toolu_52"));

    // The daemon asked about this call, and its shim waited no longer: the call ran, and nobody saw the question.
    events.store(3, Ordering::SeqCst);
    let call = asking("toolu_60");
    assert!(asks(&mut played, "toolu_60"));
    played.note = Some(Note {
        stated: Some(VERSION.to_owned()),
        ..Note::default()
    });
    played.posted(played.next, true, call);
    played.person_says("toolu_60", true);
    assert!(asks(&mut played, "toolu_61"), "{RULES}");

    // The call was allowed, and the log does not say that the harness asked anybody.
    let allowed = json!({ "harness_id": "toolu_61", "tool": "Agent", "verdict": "allow" });
    played.keeps_of("toolu_61", KindName::of::<Decided>(), Some(allowed));
    assert!(asks(&mut played, "toolu_62"), "{RULES}");
    played.person_says("toolu_62", true);
    assert!(!asks(&mut played, "toolu_63"), "{RULES}");
}

/// The session has a yes to one lost event. The person accepts that event for good, and another one is lost after
/// that. The number is the same again, and the event is one that the yes was not about.
#[test]
fn a_yes_to_one_event_is_none_to_another_that_is_lost_once_the_first_was_accepted() {
    let (mut played, events) = losing("hub-lost-other", Level::Enforce, Vec::new());
    let asks = |played: &mut Played, call: &str| played.told(asking(call)).0 == "ask";
    assert!(asks(&mut played, "toolu_1"));
    played.person_says("toolu_1", true);
    assert!(!asks(&mut played, "toolu_2"), "{RULES}");
    events.store(0, Ordering::SeqCst);
    assert!(
        !asks(&mut played, "toolu_3"),
        "they accepted what was lost: {RULES}"
    );
    events.store(1, Ordering::SeqCst);
    assert!(asks(&mut played, "toolu_4"), "another one: {RULES}");
    played.person_says("toolu_4", true);
    assert!(!asks(&mut played, "toolu_5"), "{RULES}");
}

/// What a damaged index only hides counts among those that are told as lost, and the question says of it that nothing
/// is.
#[test]
fn the_question_says_apart_what_a_damaged_index_only_hides() {
    for (events, hidden, says) in [
        (3, 0, None),
        (
            3,
            1,
            Some("1 of these is only hidden by a damaged index: nothing of it is lost"),
        ),
        (
            3,
            3,
            Some("All of these are only hidden by a damaged index: nothing of them is lost"),
        ),
        (
            1,
            1,
            Some("It is only hidden by a damaged index: nothing of it is lost"),
        ),
    ] {
        let (mut played, _) = losing("hub-lost-hidden", Level::Enforce, Vec::new());
        played.desk.counts_lost(Lost::hiding(events, hidden, 0));
        let (does, reason, told) = played.told(asking("toolu_1"));
        assert_eq!(does, "ask", "{told}");
        let after = reason.strip_prefix(&question_of(events));
        let after = after.unwrap_or_else(|| panic!("{reason}"));
        match says {
            None => assert_eq!(after, ""),
            Some(says) => {
                assert!(after.starts_with(&format!(" {says}")), "{reason}");
                let restart = after.contains("`hive daemon restart` makes that index anew");
                assert_eq!(restart, hidden == events, "{reason}");
            }
        }
    }
}

/// The words of a rule of the person that asks them about a call pass the vault as those of a refusal do, and the
/// question goes out whole also while the vault is closed: it names nothing of the call.
#[test]
fn the_question_goes_out_beside_a_closed_vault_and_no_value_goes_with_it() {
    use crate::sanitizer::tests::{HANDLE, guarding};
    let value = "planted-value-02";
    for closed in [false, true] {
        for act in [None, Some(format!("read {value} first"))] {
            let case = format!("closed: {closed}, {act:?}: {RULES}");
            let rules = act.map_or_else(Vec::new, |reason| of_the_person(Act::Hold { reason }));
            let holds = !rules.is_empty();
            let (mut played, _) = losing("hub-lost-vault", Level::Enforce, rules);
            let (sanitizer, told, _) = guarding();
            told.guards(&[(HANDLE, value)]);
            told.closes(closed.then_some("locked"));
            sanitizer.ready();
            played.hubbed.hub.guard = Some(sanitizer);
            let (does, reason, told) = played.told(asking("toolu_1"));
            assert_eq!(does, "ask", "{case}: {told}");
            assert!(reason.ends_with(&question_of(1)), "{case}: {told}");
            assert_eq!(reason.starts_with("read "), holds, "{case}: {told}");
            // While the vault is closed the words of a rule go out as they do at every other tool.
            assert_eq!(reason.contains(value), holds && closed, "{case}: {told}");
        }
    }
}
