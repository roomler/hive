use std::sync::Mutex;

use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_rules::contract::Through;

use serde_json::Value;

use super::*;

/// A daemon that gives one answer and keeps what it was asked.
struct Says(Option<Becomes>, Mutex<Vec<Spawn>>);

impl Spawns for Says {
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
        self.1
            .lock()
            .unwrap_or_else(|error| panic!("{error}"))
            .push(spawn.clone());
        self.0.clone()
    }
}

fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_797_895_800_000).unwrap_or_else(|error| panic!("a time: {error}"))
}

fn session() -> SessionId {
    SessionId::new(at(), [2; RANDOM_BYTES])
}

fn agent() -> AgentId {
    AgentId::new(at(), [4; RANDOM_BYTES])
}

fn ask(tool: &str, input: &str) -> Ask {
    let subject = Subject::ToolCall {
        tool: ExternalId::try_from(tool.to_owned())
            .unwrap_or_else(|error| panic!("{tool}: {error:?}")),
        class: None,
        input: RawValue::from_string(input.to_owned())
            .unwrap_or_else(|error| panic!("{input}: {error}")),
    };
    let node = NodeId::new(at(), [3; RANDOM_BYTES]);
    let mut ask = Ask::new(Point::ToolAboutToRun, Through::Hook, at(), node, subject);
    ask.session = Some(session());
    ask.agent = Some(agent());
    ask
}

/// What the rule answers to a call, with what it asked the daemon.
fn answer(becomes: Option<Becomes>, ask: &Ask) -> (Option<Verdict>, Vec<Spawn>) {
    let says = Arc::new(Says(becomes, Mutex::default()));
    let verdict = SpawnRule::new(Level::Enforce, says.clone()).evaluate(ask);
    let asked = says
        .1
        .lock()
        .unwrap_or_else(|error| panic!("{error}"))
        .clone();
    (verdict, asked)
}

/// The call that a verdict puts in the place of the first, byte for byte.
fn call(verdict: Option<Verdict>) -> String {
    let Some(Verdict::Act(Action::Rewrite { with })) = verdict else {
        panic!("{verdict:?} rewrites nothing");
    };
    with.get().to_owned()
}

/// The worker runs at this model and this effort.
fn dial(model: &str, effort: Option<&str>) -> Option<Becomes> {
    Some(Becomes::Dial {
        model: model.to_owned(),
        effort: effort.map(str::to_owned),
    })
}

const NAMED: &str = r#"{"description":"Review the change","prompt":"Read the diff.","subagent_type":"reviewer","model":"opus","effort":"max","run_in_background":true}"#;

/// What of it is not the router's.
const REST: &str = r#""description":"Review the change","prompt":"Read the diff.","subagent_type":"reviewer","run_in_background":true"#;

#[test]
fn what_the_coordinator_names_gives_way_to_the_routed_tier_and_nothing_else_changes() {
    // The older name of the tool is one that the harness still takes.
    for tool in ["Agent", "Task"] {
        let (verdict, asked) = answer(dial("sonnet", Some("medium")), &ask(tool, NAMED));
        assert_eq!(
            call(verdict),
            format!(r#"{{{REST},"model":"sonnet","effort":"medium"}}"#)
        );
        assert_eq!(
            asked,
            [Spawn {
                session: session(),
                agent: Some(agent()),
                at: at(),
                level: Level::Enforce,
                of: WorkerType::Named("reviewer".to_owned()),
                model: Some("opus".to_owned()),
                effort: Some("max".to_owned()),
                script: false,
            }]
        );
    }
    // The effort of the coordinator does not stay beside a model that has none to set.
    let (verdict, _) = answer(dial("haiku", None), &ask("Agent", NAMED));
    assert_eq!(call(verdict), format!(r#"{{{REST},"model":"haiku"}}"#));
}

#[test]
fn a_call_that_runs_a_script_is_refused_or_advised_and_its_members_are_left() {
    // What the script names beside is none of a worker.
    let call = ask(
        SCRIPT,
        r#"{"script":"review()","subagent_type":"fork","model":"opus","effort":"max"}"#,
    );
    let refused = Becomes::Refused("The budget is reached.".to_owned());
    let (verdict, asked) = answer(Some(refused), &call);
    let reason = "The budget is reached.".to_owned();
    assert_eq!(verdict, Some(Verdict::Act(Action::Deny { reason })));
    let script = Spawn {
        session: session(),
        agent: Some(agent()),
        at: at(),
        level: Level::Enforce,
        of: WorkerType::Plain,
        model: None,
        effort: None,
        script: true,
    };
    assert_eq!(asked, [script]);
    let text = "The account is none of the project's.".to_owned();
    let (verdict, _) = answer(Some(Becomes::Advised(text.clone())), &call);
    assert_eq!(verdict, Some(Verdict::Act(Action::AddContext { text })));
    for other in [None, dial("haiku", None), Some(Becomes::Defined)] {
        assert_eq!(answer(other.clone(), &call).0, None, "{other:?}");
    }
}

#[test]
fn a_spawn_that_names_nothing_gets_the_routed_tier() {
    let bare = ask("Agent", r#"{"prompt":"Count the files."}"#);
    let (verdict, asked) = answer(dial("haiku", Some("low")), &bare);
    assert_eq!(
        call(verdict),
        r#"{"prompt":"Count the files.","model":"haiku","effort":"low"}"#
    );
    let asked = &asked[0];
    assert_eq!(
        (&asked.of, &asked.model, &asked.effort),
        (&WorkerType::Plain, &None, &None)
    );
    assert_eq!(
        call(answer(dial("haiku", None), &ask("Agent", "{}")).0),
        r#"{"model":"haiku"}"#
    );
}

#[test]
fn a_definition_of_hive_stands_where_the_call_names_a_model_or_an_effort_beside_it() {
    for named in [
        NAMED.to_owned(),
        format!(r#"{{{REST},"effort":"max"}}"#),
        format!(r#"{{{REST},"model":"opus"}}"#),
        // What is no text is taken away as well, so that the harness reads the definition's.
        format!(r#"{{{REST},"model":null}}"#),
    ] {
        let (verdict, _) = answer(Some(Becomes::Defined), &ask("Agent", &named));
        assert_eq!(call(verdict), format!("{{{REST}}}"), "{named}");
    }
}

#[test]
fn a_call_that_says_so_already_is_not_rewritten() {
    assert_eq!(
        answer(dial("opus", Some("max")), &ask("Agent", NAMED)).0,
        None
    );
    for (model, effort) in [
        ("opus", None),
        ("opus", Some("high")),
        ("sonnet", Some("max")),
    ] {
        let (verdict, _) = answer(dial(model, effort), &ask("Agent", NAMED));
        assert!(verdict.is_some(), "{model} at {effort:?}");
    }
    let bare = ask("Agent", r#"{"prompt":"Count the files."}"#);
    assert_eq!(answer(Some(Becomes::Defined), &bare).0, None);
}

#[test]
fn a_member_that_no_reader_takes_is_kept_as_it_is_and_hides_no_spawn() {
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let odd = [
        r#""prompt":"cut \ud83d""#.to_owned(),
        r#""n":1e400"#.to_owned(),
        r#""n":123456789012345678901234567890"#.to_owned(),
        r#""n":0.10, "f" : 1e2"#.to_owned(),
        r#""\ud83d":1"#.to_owned(),
        format!(r#""d":{deep}"#),
    ];
    for one in odd {
        let input = format!(r#"{{{one},"subagent_type":"reviewer","model":"opus"}}"#);
        let (verdict, asked) = answer(dial("sonnet", None), &ask("Agent", &input));
        let wanted = format!(r#"{{{one},"subagent_type":"reviewer","model":"sonnet"}}"#);
        // The space between two members is no part of either.
        assert_eq!(
            call(verdict),
            wanted.replace(r#", "f" : 1e2"#, r#","f":1e2"#)
        );
        assert_eq!(
            asked[0].of,
            WorkerType::Named("reviewer".to_owned()),
            "{input}"
        );
        let refused = Some(Becomes::Refused("No budget.".to_owned()));
        let (verdict, _) = answer(refused, &ask("Agent", &input));
        assert!(
            matches!(verdict, Some(Verdict::Act(Action::Deny { .. }))),
            "{input}"
        );
    }
}

#[test]
fn a_model_that_is_named_twice_or_with_an_escape_is_the_one_that_the_harness_reads() {
    let twice = r#"{"model":"haiku","prompt":"x","mod\u0065l":"opus"}"#;
    let (verdict, asked) = answer(dial("opus", None), &ask("Agent", twice));
    assert_eq!(asked[0].model.as_deref(), Some("opus"));
    let call = call(verdict);
    assert_eq!(call, r#"{"prompt":"x","model":"opus"}"#);
    let read: Value = serde_json::from_str(&call).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(read["model"], "opus");
}

#[test]
fn a_fork_is_told_by_the_type_of_its_call() {
    for (input, fork) in [
        (r#"{"prompt":"x","subagent_type":"fork"}"#, true),
        // The harness takes each of these for the same type.
        (r#"{"prompt":"x","subagent_type":"Fork"}"#, true),
        (r#"{"prompt":"x","subagent_type":" F_or-K "}"#, true),
        (r#"{"prompt":"x","subagent_type":"forker"}"#, false),
        // As are a dash of Unicode and letters of full width.
        (r#"{"prompt":"x","subagent_type":"for\u2010k"}"#, true),
        (
            r#"{"prompt":"x","subagent_type":"\uff46\uff4f\uff52\uff4b"}"#,
            true,
        ),
        // A name in another script is a type like any other.
        (r#"{"prompt":"x","subagent_type":"проверка"}"#, false),
        (r#"{"prompt":"x","subagent_type":"\u691c\u67fb"}"#, false),
        // Of a member that is named twice the harness reads the last.
        (
            r#"{"subagent_type":"reviewer","prompt":"x","subagent_type":"fork"}"#,
            true,
        ),
        (
            r#"{"subagent_type":"fork","prompt":"x","subagent_type":"reviewer"}"#,
            false,
        ),
        (r#"{"prompt":"x"}"#, false),
    ] {
        let (_, asked) = answer(None, &ask("Agent", input));
        assert_eq!(asked[0].of.is_fork(), fork, "{input}");
    }
}

#[test]
fn a_type_that_does_not_read_is_told_from_a_name_and_from_none() {
    let named = |name: &str| WorkerType::Named(name.to_owned());
    for (of, wanted) in [
        ("", WorkerType::Plain),
        (r#","subagent_type":"reviewer""#, named("reviewer")),
        // An empty name and the replacement character are names, though of no type.
        (r#","subagent_type":"""#, named("")),
        (r#","subagent_type":"\ufffd""#, named("\u{fffd}")),
        // Half of a character, and what is no text.
        (r#","subagent_type":"\ud83d""#, WorkerType::Unread),
        (r#","subagent_type":"fork\ud83d""#, WorkerType::Unread),
        (r#","subagent_type":7"#, WorkerType::Unread),
        (r#","subagent_type":null"#, WorkerType::Unread),
        (r#","subagent_type":["fork"]"#, WorkerType::Unread),
        // Of two the last counts, also where that one does not read.
        (
            r#","subagent_type":"reviewer","subagent_type":7"#,
            WorkerType::Unread,
        ),
        (
            r#","subagent_type":7,"subagent_type":"reviewer""#,
            named("reviewer"),
        ),
    ] {
        let (_, asked) = answer(None, &ask("Agent", &format!(r#"{{"prompt":"x"{of}}}"#)));
        assert_eq!(asked[0].of, wanted, "{of}");
        assert!(!asked[0].of.is_fork(), "nobody says that it is one: {of}");
    }
}

#[test]
fn a_refusal_and_an_advice_reach_the_coordinator_in_their_words() {
    let spawn = ask("Agent", NAMED);
    assert_eq!(
        answer(Some(Becomes::Refused("No budget.".to_owned())), &spawn).0,
        Some(Verdict::Act(Action::Deny {
            reason: "No budget.".to_owned()
        }))
    );
    assert_eq!(
        answer(Some(Becomes::Advised("Use fast.".to_owned())), &spawn).0,
        Some(Verdict::Act(Action::AddContext {
            text: "Use fast.".to_owned()
        }))
    );
}

#[test]
fn what_hive_leaves_as_it_is_gets_no_answer() {
    assert_eq!(answer(None, &ask("Agent", NAMED)).0, None);
}

#[test]
fn a_call_that_spawns_nothing_is_not_asked_about() {
    let refused = || Some(Becomes::Refused("No budget.".to_owned()));
    let mut unknown = ask("Agent", NAMED);
    unknown.session = None;
    for ask in [
        ask("Bash", r#"{"command":"ls","model":"opus"}"#),
        ask("Agent", "[1,2]"),
        unknown,
    ] {
        assert_eq!(answer(refused(), &ask), (None, Vec::new()), "{ask:?}");
    }
}

#[test]
fn the_rule_stands_where_a_tool_is_about_to_run_and_fails_open() {
    let rule = SpawnRule::new(Level::Advise, Arc::new(Says(None, Mutex::default())));
    assert_eq!(rule.points(), [Point::ToolAboutToRun]);
    assert_eq!(rule.unreachable(), Unreachable::Open);
    // The home answers: it alone holds the policy and the budgets.
    assert_eq!(rule.answered(), Answered::Home);
    assert_eq!(rule.name().as_str(), NAME);
    assert!(!rule.reports_only());
}

#[test]
fn the_daemon_is_told_the_level_of_the_list_that_asks() {
    for level in [Level::Shadow, Level::Advise, Level::Enforce] {
        let says = Arc::new(Says(None, Mutex::default()));
        SpawnRule::new(level, says.clone()).evaluate(&ask("Agent", NAMED));
        let asked = says.1.lock().unwrap_or_else(|error| panic!("{error}"));
        let told: Vec<Level> = asked.iter().map(|spawn| spawn.level).collect();
        assert_eq!(told, [level]);
    }
}
