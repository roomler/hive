use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use hive_claude::adapter::declaration;
use hive_claude::reply::reply;
use hive_claude::versions;
use hive_core::event::placement::Level;
use hive_core::event::tool::ToolClass;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::name::{HarnessName, RuleName, TemplateName};
use hive_core::time::{Duration, Timestamp};
use hive_rules::contract::{
    Answer, Answered, Ask, Can, Go, ListError, Point, RuleList, Runner, Subject, Through, Typed,
    Unreachable, Verdict, Wait,
};
use hive_rules::guard::{self, CacheClocks, CacheNow, GuardSettings, answers, launches, unread};
use hive_rules::list::Origin;
use hive_rules::list::asker::Asker;
use hive_rules::list::defined::{Act, Definition, When};
use serde_json::Value;
use serde_json::value::{RawValue, to_raw_value};

use super::*;
use crate::enforce::{Becomes, NoSpawns, SPAWNS, Spawn, Spawns};

/// A home of its own for a test, new and empty, a folder of its own in the folder of temporary
/// files, removed whole at its end.
pub(in crate::rules) struct Home(PathBuf);

impl Home {
    pub(in crate::rules) fn new(name: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("hive-rules-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap_or_else(|error| panic!("the home of the test: {error}"));
        Self(home)
    }

    pub(in crate::rules) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The caches of no session: Hive knows nothing of any.
pub(in crate::rules) struct NoCaches;

impl CacheClocks for NoCaches {
    fn at(&self, _: SessionId, _: Timestamp) -> Option<CacheNow> {
        None
    }
}

pub(in crate::rules) fn handles() -> Handles {
    Handles {
        caches: Arc::new(NoCaches),
        profiles: Arc::new(NoProfiles),
        takes_answers: false,
        spawns: Arc::new(NoSpawns),
        records: None,
    }
}

/// The handles of a daemon that takes the person's answers to the items of the inbox.
pub(in crate::rules) fn taking_answers() -> Handles {
    Handles {
        takes_answers: true,
        ..handles()
    }
}

/// A command by which an agent would answer an item of the inbox.
pub(in crate::rules) const ANSWERS: &str = "curl -X POST http://127.0.0.1:7777/v1/inbox/1/answer";

/// The ask of a shell's call that runs `command`, about to run, of a harness that lets an answer
/// refuse, hold, rewrite and add context.
pub(in crate::rules) fn runs(command: &str) -> Ask {
    let at = Timestamp::from_unix_millis(2_000).unwrap_or_else(|error| panic!("{error:?}"));
    let mut ask = Ask::new(
        Point::ToolAboutToRun,
        Through::Hook,
        at,
        NodeId::new(at, [28; RANDOM_BYTES]),
        Subject::ToolCall {
            tool: ExternalId::from_reported("Bash").unwrap_or_else(|error| panic!("{error:?}")),
            class: Some(ToolClass::Execute),
            input: to_raw_value(&serde_json::json!({ "command": command }))
                .unwrap_or_else(|error| panic!("{error}")),
        },
    );
    ask.can = Can::new(true, true, true, true);
    ask
}

pub(in crate::rules) fn name(text: &str) -> RuleName {
    text.parse()
        .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
}

/// A rule of the file on `at` that refuses with a reason.
pub(in crate::rules) fn deny(rule: &str, at: &[Point], unreachable: Unreachable) -> Definition {
    Definition {
        name: name(rule),
        at: at.to_vec(),
        when: When::default(),
        act: Act::Deny {
            reason: "not here".to_owned(),
        },
        unreachable,
        reports: false,
    }
}

/// A rule of the file on `at` that runs a template of `runs`.
fn template(rule: &str, at: Point, runs: Runner) -> Definition {
    Definition {
        name: name(rule),
        at: vec![at],
        when: When::default(),
        act: Act::Template {
            template: "second-look"
                .parse::<TemplateName>()
                .unwrap_or_else(|error| panic!("a template's name: {error:?}")),
            runs,
            limit: Duration::from_millis(30_000).unwrap_or_else(|error| panic!("{error:?}")),
        },
        unreachable: Unreachable::Open,
        reports: false,
    }
}

fn names(list: &Ordered) -> Vec<(String, Origin)> {
    list.rules()
        .map(|(rule, from)| (rule.name().as_str().to_owned(), from.clone()))
        .collect()
}

#[test]
fn no_file_makes_a_list_that_fails_open_everywhere() {
    let list = make(
        SanitizerRules::of_this_build(),
        &Definitions::default(),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("no file makes a list: {error}"));
    assert_eq!(
        names(&list),
        Vec::new(),
        "no file switches on no built-in rule and adds no rule of its own"
    );
    for &point in Point::ALL {
        for lost in [Answered::Node, Answered::Home] {
            assert_eq!(
                list.unreachables().closed_by(point, lost),
                None,
                "{point:?} fails open when {lost:?} is lost"
            );
        }
    }
    let table = Table::of(&list, &Definitions::default());
    assert!(table.closed_node.is_empty() && table.closed_home.is_empty());
}

/// The sanitizer's rules of this build are none, and a crate outside `hive-rules` cannot make one,
/// so that they stand first is held there, by the list's own tests and `the_sanitizer_rules_come_first`
/// of its suite. [`make`] hands them to `Ordered::of` as its first group.
#[test]
fn the_built_in_rules_stand_before_the_rules_of_the_file() {
    let definitions = Definitions {
        settings: Settings {
            cache_guard: Some(GuardSettings { large: 100_000 }),
            ..Settings::default()
        },
        rules: vec![
            deny(
                "no-force-push",
                &[Point::ToolAboutToRun],
                Unreachable::Closed,
            ),
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Open),
        ],
    };
    let list = make(SanitizerRules::of_this_build(), &definitions, &handles())
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let by_the_file = vec![
        (guard::NAME.to_owned(), Origin::BuiltIn),
        ("no-force-push".to_owned(), Origin::File),
        ("no-secrets".to_owned(), Origin::File),
        (unread::NAME.to_owned(), Origin::BuiltIn),
    ];
    assert_eq!(names(&list), by_the_file);
    // Where the daemon takes the person's answers, the rules that keep them and the yes to a launch the person's stand
    // before every other, with no line in the file.
    let taking = make(
        SanitizerRules::of_this_build(),
        &definitions,
        &taking_answers(),
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let mut expected = vec![
        (answers::NAME.to_owned(), Origin::BuiltIn),
        (launches::NAME.to_owned(), Origin::BuiltIn),
    ];
    expected.extend(by_the_file);
    assert_eq!(names(&taking), expected);
    assert_eq!(
        list.unreachables()
            .closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&name("no-force-push"))
    );
}

/// The daemon looks for the model of a worker only where a rule of the file reads it: one that looks for
/// a text in the input and does not allow, at the point of the call.
#[test]
fn the_list_names_the_rules_of_the_file_that_read_what_a_worker_starts_on() {
    let at = [Point::ToolAboutToRun];
    let of = |rule: &str, at: &[Point], texts: &[&str]| {
        let mut definition = deny(rule, at, Unreachable::Open);
        definition.when.input = texts.iter().map(|text| (*text).to_owned()).collect();
        definition
    };
    let mut allows = of("allows", &at, &["model-a"]);
    allows.act = Act::Allow;
    let definitions = Definitions {
        settings: Settings::default(),
        rules: vec![
            of("first", &at, &["model-a"]),
            of("no-text", &at, &[]),
            allows,
            of("a-result", &[Point::ToolResultBack], &["model-a"]),
            of("second", &at, &["model-b"]),
        ],
    };
    let list = make(SanitizerRules::of_this_build(), &definitions, &handles())
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let read = list.read_starts_on(Point::ToolAboutToRun);
    assert_eq!(read.collect::<Vec<_>>(), [&name("first"), &name("second")]);
}

/// What a test changes of the condition of a rule.
type Change<'a> = &'a dyn Fn(&mut When);

/// Of those rules only the ones count that can match the call: a rule for the calls of another tool, of
/// another class or of another harness reads nothing of a worker, and neither does one for a prompt. Before
/// there is an ask the class of the tool is not known, so a rule for another class may count by then.
#[test]
fn the_list_names_only_the_rules_that_can_match_the_call_of_a_worker() {
    let of = |rule: &str, change: &dyn Fn(&mut When)| {
        let mut definition = deny(rule, &[Point::ToolAboutToRun], Unreachable::Open);
        definition.when.input = vec!["model-a".to_owned()];
        change(&mut definition.when);
        definition
    };
    let list = |rules: Vec<Definition>| {
        let settings = Settings::default();
        let definitions = Definitions { settings, rules };
        make(SanitizerRules::of_this_build(), &definitions, &handles())
            .unwrap_or_else(|error| panic!("the list is made: {error}"))
    };
    let mut worker = runs("say hello");
    let input = r#"{"prompt":"x","subagent_type":"reviewer"}"#.to_owned();
    worker.subject = Subject::ToolCall {
        tool: ExternalId::from_reported("Agent").expect("a name of a tool"),
        class: Some(ToolClass::Delegate),
        input: RawValue::from_string(input).expect("a value of JSON"),
    };
    worker.harness = Some("claude-code".parse().expect("a name of a harness"));
    let tool = |pattern: &str| {
        let pattern = pattern.to_owned();
        move |when: &mut When| when.tool = vec![pattern.clone()]
    };
    let class = |class: ToolClass| move |when: &mut When| when.class = vec![class.clone()];
    let harness = |named: &str| {
        let named = named.parse().expect("a name of a harness");
        move |when: &mut When| when.harness = Some(HarnessName::clone(&named))
    };
    let typed = |when: &mut When| when.typed = Some(Typed::Person);
    let rules: [(&str, Change<'_>, bool, bool); 9] = [
        ("any-call", &|_| {}, true, true),
        ("the-tool", &tool("Agent"), true, true),
        ("a-pattern", &tool("A*t"), true, true),
        ("another-tool", &tool("Bash"), false, false),
        ("the-class", &class(ToolClass::Delegate), true, true),
        ("another-class", &class(ToolClass::Execute), false, true),
        ("the-harness", &harness("claude-code"), true, true),
        ("another-harness", &harness("another"), false, false),
        ("a-prompt", &typed, false, false),
    ];
    for (rule, change, reads, may) in rules {
        let list = list(vec![of(rule, change)]);
        let read = list.read_starts_on_of(&worker).map(RuleName::as_str);
        let names = if reads { vec![rule] } else { vec![] };
        assert_eq!(read.collect::<Vec<_>>(), names);
        let at = Point::ToolAboutToRun;
        assert_eq!(
            list.may_read_starts_on(at, "claude-code", "Agent"),
            may,
            "{rule}"
        );
        let elsewhere = list.may_read_starts_on(Point::ToolResultBack, "claude-code", "Agent");
        assert!(!elsewhere, "{rule}");
    }
    let all = list(rules.map(|(rule, change, ..)| of(rule, change)).to_vec());
    let read = all.read_starts_on_of(&worker).map(RuleName::as_str);
    let taken = rules.iter().filter(|(_, _, reads, _)| *reads);
    assert_eq!(
        read.collect::<Vec<_>>(),
        taken.map(|(rule, ..)| *rule).collect::<Vec<_>>()
    );
}

/// A call of which a part could not be read is asked of the person where no rule refused it: a rule
/// that allows it does not answer for them, and a refusal stays a refusal.
#[test]
fn a_call_with_an_unread_part_is_the_persons_where_no_rule_refused_it() {
    fn half(command: &str) -> Ask {
        let mut ask = runs(&format!("{command} # HALF"));
        if let Subject::ToolCall { input, .. } = &mut ask.subject {
            let text = input.get().replace("HALF", "\\ud83d");
            *input = RawValue::from_string(text).expect("a value of JSON");
        }
        ask
    }
    let permission = |mut ask: Ask| {
        ask.point = Point::PermissionRequested;
        ask
    };
    let at = [Point::ToolAboutToRun, Point::PermissionRequested];
    let mut allows = deny("ls-is-fine", &at, Unreachable::Open);
    allows.act = Act::Allow;
    let mut refuses = deny("no-force-push", &at, Unreachable::Open);
    refuses.when.input = vec!["--force".to_owned()];
    let list = |rules: Vec<Definition>, handles: &Handles| {
        let settings = Settings::default();
        let definitions = Definitions { settings, rules };
        make(SanitizerRules::of_this_build(), &definitions, handles)
            .unwrap_or_else(|refused| panic!("{refused}"))
    };
    let by = |list: &Ordered, ask: &Ask| match list.answer(ask).go {
        Go::On => "nobody".to_owned(),
        Go::Refused { by, .. } => format!("refused by {}", by.as_str()),
        Go::Held { by, reason, .. } => {
            assert_eq!(reason, unread::REASON);
            format!("held by {}", by.as_str())
        }
        other => panic!("{other:?}"),
    };
    let ruled = list(vec![allows, refuses], &handles());
    for asked in [half as fn(&str) -> Ask, runs] {
        for ask in [
            asked("git push --force"),
            permission(asked("git push --force")),
        ] {
            assert_eq!(by(&ruled, &ask), "refused by no-force-push");
        }
    }
    for ask in [half("ls"), permission(half("ls"))] {
        assert_eq!(by(&ruled, &ask), "held by unread-part");
    }
    assert_eq!(by(&ruled, &runs("ls")), "nobody");

    // The daemon that takes the person's answers judges every call, with no file: a standing rule
    // of the inbox may answer a request.
    let taking = list(Vec::new(), &taking_answers());
    assert_eq!(by(&taking, &half("ls")), "held by unread-part");
    assert_eq!(by(&taking, &permission(half("ls"))), "held by unread-part");
    let refused = format!("refused by {}", answers::NAME);
    assert_eq!(by(&taking, &half(ANSWERS)), refused);

    // Where nothing judges a call, nothing holds one.
    let elsewhere = deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Open);
    let mut reports = deny("say-it", &at, Unreachable::Open);
    reports.reports = true;
    for rule in [elsewhere, reports] {
        let nothing = list(vec![rule], &handles());
        assert_eq!(by(&nothing, &half("ls")), "nobody");
        assert_eq!(names(&nothing).len(), 1);
    }
}

#[test]
fn the_rules_of_the_router_stand_after_the_guard_where_its_level_changes_something() {
    for (router, stands) in [
        (None, false),
        (Some(Level::Shadow), false),
        (Some(Level::Advise), true),
        (Some(Level::Enforce), true),
    ] {
        let definitions = Definitions {
            settings: Settings {
                cache_guard: Some(GuardSettings { large: 100_000 }),
                router,
            },
            rules: Vec::new(),
        };
        let list = make(SanitizerRules::of_this_build(), &definitions, &handles())
            .unwrap_or_else(|error| panic!("the list is made: {error}"));
        let mut wanted = vec![(guard::NAME.to_owned(), Origin::BuiltIn)];
        if stands {
            for name in [crate::enforce::NAME, crate::enforce::NOTE] {
                wanted.push((name.to_owned(), Origin::BuiltIn));
            }
            // It judges a call, so the rule that ends the list stands too.
            wanted.push((unread::NAME.to_owned(), Origin::BuiltIn));
        }
        assert_eq!(names(&list), wanted, "{router:?}");
        assert_eq!(
            list.unreachables()
                .closed_by(Point::ToolAboutToRun, Answered::Home),
            None,
            "a spawn goes on where the daemon does not answer"
        );
    }
}

/// The daemon behind the router's rule, which keeps the level at which each spawn was asked of it.
#[derive(Default)]
pub(in crate::rules) struct Levels(Mutex<Vec<Level>>);

impl Levels {
    /// The levels at which it was asked, in order.
    pub(in crate::rules) fn asked(&self) -> Vec<Level> {
        let levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        levels.clone()
    }
}

impl Spawns for Levels {
    fn becomes(&self, spawn: &Spawn) -> Option<Becomes> {
        let mut levels = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        levels.push(spawn.level);
        None
    }
}

/// The call by which a session spawns a worker.
pub(in crate::rules) fn spawns_a_worker() -> Ask {
    let mut ask = runs("ls");
    ask.session = Some(SessionId::new(ask.at, [36; RANDOM_BYTES]));
    if let Subject::ToolCall { tool, .. } = &mut ask.subject {
        *tool = ExternalId::from_reported(SPAWNS[0]).unwrap_or_else(|error| panic!("{error:?}"));
    }
    ask
}

/// The rule of the router asks the daemon of the list at the level that the file says.
#[test]
fn the_rule_of_the_router_asks_at_the_level_of_the_file() {
    let levels = Arc::new(Levels::default());
    let handles = Handles {
        spawns: Arc::clone(&levels) as Arc<dyn Spawns>,
        ..handles()
    };
    let ask = spawns_a_worker();
    for level in [Level::Shadow, Level::Advise, Level::Enforce] {
        let mut definitions = Definitions::default();
        definitions.settings.router = Some(level);
        let list = make(SanitizerRules::of_this_build(), &definitions, &handles)
            .unwrap_or_else(|error| panic!("the list is made: {error}"));
        assert_eq!(list.answer(&ask).go, Go::On);
    }
    assert_eq!(levels.asked(), [Level::Advise, Level::Enforce]);
}

/// The daemon behind the router's rule, which starts each worker on `haiku` and could not ask about a run.
struct Rewrites;

impl Spawns for Rewrites {
    fn becomes(&self, _: &Spawn) -> Option<Becomes> {
        Some(Becomes::Dial {
            model: "haiku".to_owned(),
            effort: None,
        })
    }
    fn unasked(&self, spawn: &Spawn) -> Option<String> {
        let is_rewritten = spawn.model.as_deref() == Some("haiku");
        is_rewritten.then(|| "A run is not known.".to_owned())
    }
}

/// The answer to a call that spawns a worker, which the router rewrites at `enforce`, with `rules` in the file.
fn rewritten_under(rules: Vec<Definition>) -> Answer {
    let handles = Handles {
        spawns: Arc::new(Rewrites),
        ..handles()
    };
    let mut definitions = Definitions {
        rules,
        ..Definitions::default()
    };
    definitions.settings.router = Some(Level::Enforce);
    let list = make(SanitizerRules::of_this_build(), &definitions, &handles)
        .unwrap_or_else(|error| panic!("the list is made: {error}"));
    list.answer(&spawns_a_worker())
}

/// What the router could not ask about a worker stands beside the call that it rewrote.
#[test]
fn the_list_says_what_the_router_could_not_ask_beside_the_call_that_it_rewrote() {
    let answer = rewritten_under(Vec::new());
    assert!(answer.rewritten.is_some(), "{answer:?}");
    assert_eq!(answer.context, ["A run is not known."]);
}

/// A rule of the person that asks them about a worker comes after the router. The harness is told of both, so that
/// the person sees the worker as the router placed it and a yes starts that one.
#[test]
fn a_worker_that_a_rule_of_the_person_holds_waits_as_the_router_placed_it() {
    let mut holds = deny("look-first", &[Point::ToolAboutToRun], Unreachable::Open);
    holds.act = Act::Hold {
        reason: "read it first".to_owned(),
    };
    let answer = rewritten_under(vec![holds]);
    assert!(
        matches!(&answer.go, Go::Held { by, .. } if *by == name("look-first")),
        "{answer:?}"
    );
    let tested = versions::reported(Some(versions::TESTED[0].0))
        .and_then(|of| declaration().tested(&of).ok());
    assert!(tested.is_some(), "a tested version");
    let told = reply(Point::ToolAboutToRun, &answer, tested.as_ref());
    let told: Value = serde_json::from_slice(&told).unwrap_or_else(|error| panic!("{error}"));
    let told = &told["hookSpecificOutput"];
    assert_eq!(told["permissionDecision"], "ask", "{told}");
    assert_eq!(told["permissionDecisionReason"], "read it first", "{told}");
    assert_eq!(told["updatedInput"]["model"], "haiku", "{told}");
    assert_eq!(told["additionalContext"], "A run is not known.", "{told}");
}

#[test]
fn a_definition_that_puts_an_agent_on_a_hot_point_is_refused_by_name() {
    for &point in Point::ALL {
        let made = make(
            SanitizerRules::of_this_build(),
            &Definitions {
                settings: Settings::default(),
                rules: vec![template("second-look", point, Runner::Agent)],
            },
            &handles(),
        );
        if point.wait() == Wait::Minutes {
            assert!(made.is_ok(), "an agent stands on {point:?}");
            continue;
        }
        let refused = Refused::List(ListError::MayNotRun {
            rule: name("second-look"),
            point,
            runs: Runner::Agent,
        });
        match made {
            Err(error) => {
                assert_eq!(error, refused, "an agent on {point:?}");
                assert!(
                    error.to_string().contains("second-look"),
                    "the refusal names the rule: {error}"
                );
            }
            Ok(_) => panic!("an agent on {point:?} is refused"),
        }
    }
}

#[test]
fn a_definition_that_makes_no_rule_is_refused_by_name() {
    let mut empty = deny("empty-pattern", &[Point::ToolAboutToRun], Unreachable::Open);
    empty.when.tool = vec![String::new()];
    let as_code = template("as-code", Point::RunEnded, Runner::Code);
    let twice = vec![
        deny("twice", &[Point::ToolAboutToRun], Unreachable::Open),
        deny("twice", &[Point::PromptSubmitted], Unreachable::Open),
    ];
    for (rules, rule) in [
        (vec![empty], "empty-pattern"),
        (vec![as_code], "as-code"),
        (twice, "twice"),
    ] {
        let refused = make(
            SanitizerRules::of_this_build(),
            &Definitions {
                settings: Settings::default(),
                rules,
            },
            &handles(),
        )
        .err()
        .unwrap_or_else(|| panic!("{rule} is refused"));
        assert!(
            refused.to_string().contains(rule),
            "the refusal names the rule {rule}: {refused}"
        );
    }
}

#[test]
fn a_refused_list_leaves_the_last_good_list_in_force() {
    let home = Home::new("refused");
    let first = make(
        SanitizerRules::of_this_build(),
        &Definitions::default(),
        &handles(),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let asker = Asker::start(first).unwrap_or_else(|error| panic!("the asker starts: {error}"));
    let good = Definitions {
        settings: Settings::default(),
        rules: vec![deny(
            "no-force-push",
            &[Point::ToolAboutToRun],
            Unreachable::Closed,
        )],
    };
    let in_force = put_in_force(
        &asker,
        home.path(),
        SanitizerRules::of_this_build(),
        &good,
        &handles(),
    )
    .unwrap_or_else(|error| panic!("the good list is put in force: {error}"));
    assert!(in_force.published.is_ok(), "{:?}", in_force.published);
    assert_eq!(table::read(home.path()), Some(in_force.table.clone()));

    // The refused file holds a rule that stands, and the rule that is refused: a list that
    // dropped the refused rule and kept the other would put the rule that stands in force.
    let bad = Definitions {
        settings: Settings::default(),
        rules: vec![
            deny("no-secrets", &[Point::PromptSubmitted], Unreachable::Closed),
            template("second-look", Point::ToolAboutToRun, Runner::Agent),
        ],
    };
    assert!(
        put_in_force(
            &asker,
            home.path(),
            SanitizerRules::of_this_build(),
            &bad,
            &handles(),
        )
        .is_err(),
        "an agent on a hot point is refused"
    );
    assert_eq!(
        names(&asker.in_force()),
        vec![
            ("no-force-push".to_owned(), Origin::File),
            (unread::NAME.to_owned(), Origin::BuiltIn),
        ],
        "the good list stays in force"
    );
    assert_eq!(
        asker
            .unreachables()
            .closed_by(Point::ToolAboutToRun, Answered::Node),
        Some(&name("no-force-push")),
        "and so does what its points do when it cannot be asked"
    );
    assert_eq!(
        table::read(home.path()),
        Some(in_force.table),
        "and the table of the good list stays published"
    );
}

/// Profiles of a test: what each holds, as the making of a list reads it.
struct Held(Vec<Holding>);

impl Profiles for Held {
    fn http_points(&self) -> Vec<Holding> {
        self.0.clone()
    }
}

fn held_at(points: &[Point]) -> Handles {
    Handles {
        profiles: Arc::new(Held(vec![Holding::Http(
            PathBuf::from("profiles").join("an-invented-profile"),
            points.to_vec(),
        )])),
        ..handles()
    }
}

/// The definitions of a rule that refuses the prompt and fails closed, and a rule on the call of a
/// tool that fails as `unreachable` does.
fn closing(unreachable: Unreachable) -> Definitions {
    Definitions {
        settings: Settings::default(),
        rules: vec![
            deny(
                "see-the-prompt",
                &[Point::PromptSubmitted],
                Unreachable::Closed,
            ),
            deny("no-force-push", &[Point::ToolAboutToRun], unreachable),
        ],
    }
}

/// A rule that closes a point where a profile still holds one of Hive's hooks of the type `http`
/// would not close it while the daemon is down, so the list is refused, naming the rule, the
/// point and the profile, and how to mend it. A rule that fails open there, or that closes
/// another point, makes the list.
#[test]
fn a_list_that_closes_a_point_of_an_http_hook_is_refused() {
    let refused = make(
        SanitizerRules::of_this_build(),
        &closing(Unreachable::Closed),
        &held_at(&[Point::ToolResultBack, Point::ToolAboutToRun]),
    )
    .map(|_| ())
    .unwrap_err();
    let Refused::Http {
        rule,
        point,
        profile,
    } = &refused
    else {
        panic!("the list is refused for the hook of the profile: {refused}");
    };
    assert_eq!(
        (rule.as_str(), *point),
        ("no-force-push", Point::ToolAboutToRun)
    );
    assert!(profile.ends_with("an-invented-profile"));
    let said = refused.to_string();
    for words in [
        "the rule no-force-push closes tool.before_call",
        "an-invented-profile",
        "hive setup claude writes the profile again",
    ] {
        assert!(said.contains(words), "{words:?} in {said:?}");
    }
    for (unreachable, handles) in [
        (Unreachable::Open, held_at(&[Point::ToolAboutToRun])),
        (Unreachable::Closed, held_at(&[Point::ToolResultBack])),
        (Unreachable::Closed, handles()),
    ] {
        assert!(
            make(
                SanitizerRules::of_this_build(),
                &closing(unreachable),
                &handles
            )
            .is_ok(),
            "{unreachable:?}: no closed point holds a hook of the type http"
        );
    }
}

/// A rule built in, answered on the node, that fails closed on the call of a tool and refuses
/// nothing when it is asked.
struct OnTheNode(RuleName);

impl Rule for OnTheNode {
    fn name(&self) -> &RuleName {
        &self.0
    }
    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Closed
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        None
    }
}

/// A rule answered on the node closes its point as well: the handler finds no daemon behind a
/// hook of the type `http`, and the call goes on. Every rule of the file is answered at the home,
/// so the rule is built in.
#[test]
fn a_rule_answered_on_the_node_that_closes_a_point_of_an_http_hook_refuses_the_list() {
    let list = Ordered::of(
        SanitizerRules::of_this_build(),
        vec![Arc::new(OnTheNode(name("on-the-node")))],
        Vec::new(),
    )
    .unwrap_or_else(|error| panic!("the list is made: {error}"));
    let profile = PathBuf::from("profiles").join("an-invented-profile");
    let held = Held(vec![Holding::Http(
        profile.clone(),
        vec![Point::ToolAboutToRun],
    )]);
    assert_eq!(
        guard(&list, &held),
        Err(Refused::Http {
            rule: name("on-the-node"),
            point: Point::ToolAboutToRun,
            profile,
        })
    );
    let unread = Held(vec![Holding::Unread(Unread::Records(PathBuf::from(
        "records",
    )))]);
    assert_eq!(
        guard(&list, &unread),
        Err(Refused::Unread {
            rule: name("on-the-node"),
            point: Point::ToolAboutToRun,
            unread: Unread::Records(PathBuf::from("records")),
        })
    );
}

/// What would say whether a profile holds one of Hive's hooks of the type `http` and does not read
/// refuses a list that closes a point that a rule can close: whether such a hook stands there is
/// not known. A list that closes no such point is made.
#[test]
fn a_list_is_refused_where_what_would_say_whether_a_hook_stands_does_not_read() {
    let unread = |what: Unread| Handles {
        profiles: Arc::new(Held(vec![Holding::Unread(what)])),
        ..handles()
    };
    let record = PathBuf::from("setup").join("an-invented-record");
    let refused = make(
        SanitizerRules::of_this_build(),
        &closing(Unreachable::Closed),
        &unread(Unread::Record(record.clone())),
    )
    .map(|_| ())
    .unwrap_err();
    assert_eq!(
        refused,
        Refused::Unread {
            rule: name("see-the-prompt"),
            point: Point::PromptSubmitted,
            unread: Unread::Record(record),
        }
    );
    let said = refused.to_string();
    for words in [
        "the rule see-the-prompt closes prompt.before_send",
        "an-invented-record does not read",
        "is not known: the list is refused until it reads, so mend it, and where a profile then still holds such a hook, hive setup claude writes it again",
    ] {
        assert!(said.contains(words), "{words:?} in {said:?}");
    }
    let open = Definitions {
        settings: Settings::default(),
        rules: vec![
            deny(
                "see-the-prompt",
                &[Point::PromptSubmitted],
                Unreachable::Open,
            ),
            deny(
                "after-the-call",
                &[Point::ToolResultBack],
                Unreachable::Closed,
            ),
        ],
    };
    assert!(
        make(
            SanitizerRules::of_this_build(),
            &open,
            &unread(Unread::Records(PathBuf::from("records")))
        )
        .is_ok(),
        "no rule closes a point that setup writes as a command"
    );
}

/// Writes a file of a test, with its folders.
fn write(path: &Path, text: &str) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
    }
    fs::write(path, text).unwrap_or_else(|error| panic!("{error}"));
}

const HTTP: &str = r#"{"type":"http","url":"http://127.0.0.1:9/hooks/claude-code"}"#;

/// A profile `name` in `home` whose settings file holds `handler` at `point`, with its record of
/// setup in the form `http`. Its folder.
fn profile(home: &Path, name: &str, point: &str, handler: &str) -> PathBuf {
    let folder = home.join(name);
    write(
        &folder.join("settings.json"),
        &format!(r#"{{"hooks":{{"{point}":[{{"hooks":[{handler}]}}]}}}}"#),
    );
    let record = home.join("setup").join("claude").join(name);
    write(&record.join("record.json"), "{}");
    write(
        &record.join("http.json"),
        &serde_json::json!({ "profile": folder }).to_string(),
    );
    folder
}

/// The profiles of a home are those of its records in the form `http`, each read from its
/// settings file: a hook of the type `http` that is Hive's at a point that a rule can close counts,
/// a command does not, a settings file that is not there holds none, and one that does not read is
/// said. A record that does not read is said, and hides no other.
#[test]
fn the_profiles_of_a_home_are_read_from_its_records_of_the_form_http() {
    let home = Home::new("making-profiles");
    let command = r#"{"type":"command","command":"an-invented-program"}"#;
    let older = profile(home.path(), "older", "PreToolUse", HTTP);
    profile(home.path(), "commands", "PreToolUse", command);
    profile(home.path(), "unclosable", "SessionStart", HTTP);
    let gone = profile(home.path(), "gone", "PreToolUse", HTTP);
    fs::remove_file(gone.join("settings.json")).unwrap_or_else(|error| panic!("{error}"));
    let unread = profile(home.path(), "unread", "PreToolUse", HTTP);
    write(&unread.join("settings.json"), "not JSON");
    let found = HomeProfiles(home.path().to_owned()).http_points();
    assert_eq!(
        found,
        vec![
            Holding::Http(older.clone(), vec![Point::ToolAboutToRun]),
            Holding::Unread(Unread::Settings(unread.clone())),
        ],
        "one profile holds such a hook, and one does not read"
    );
    let damaged = home.path().join("setup").join("claude").join("damaged");
    write(&damaged.join("record.json"), "{}");
    write(&damaged.join("http.json"), "not JSON");
    let found = HomeProfiles(home.path().to_owned()).http_points();
    assert_eq!(
        found,
        vec![
            Holding::Unread(Unread::Record(damaged)),
            Holding::Http(older, vec![Point::ToolAboutToRun]),
            Holding::Unread(Unread::Settings(unread)),
        ],
        "a record that does not read is said beside the profiles that read"
    );
    assert!(
        HomeProfiles(home.path().join("none"))
            .http_points()
            .is_empty(),
        "a home with no records holds no profile"
    );
    let filed = Home::new("making-profiles-filed");
    let records = filed.path().join("setup").join("claude");
    write(&records, "a file where the folder of the records stands");
    assert_eq!(
        HomeProfiles(filed.path().to_owned()).http_points(),
        vec![Holding::Unread(Unread::Records(records))],
        "the folder of the records does not list"
    );
}

/// A settings file that is not JSON, or that the system does not give, refuses a list that closes
/// the point of a hook of the type `http` that it may hold, and a list that only fails open is
/// made. A folder where the settings file stands is read as a file on no system.
#[test]
fn a_list_is_refused_where_a_settings_file_of_a_profile_does_not_read() {
    for (case, unreadable) in [("not-json", false), ("refused", true)] {
        let home = Home::new(&format!("making-unread-{case}"));
        let folder = profile(home.path(), case, "PreToolUse", HTTP);
        let settings = folder.join("settings.json");
        if unreadable {
            fs::remove_file(&settings).unwrap_or_else(|error| panic!("{error}"));
            fs::create_dir_all(settings.join("in-the-way"))
                .unwrap_or_else(|error| panic!("{error}"));
        } else {
            write(&settings, "{ not JSON");
        }
        let handles = Handles {
            profiles: Arc::new(HomeProfiles(home.path().to_owned())),
            ..handles()
        };
        let refused = make(
            SanitizerRules::of_this_build(),
            &closing(Unreachable::Closed),
            &handles,
        )
        .map(|_| ())
        .unwrap_err();
        assert_eq!(
            refused,
            Refused::Unread {
                rule: name("see-the-prompt"),
                point: Point::PromptSubmitted,
                unread: Unread::Settings(folder),
            },
            "{case}"
        );
        let open = Definitions {
            settings: Settings::default(),
            rules: vec![deny(
                "see-the-prompt",
                &[Point::PromptSubmitted],
                Unreachable::Open,
            )],
        };
        assert!(
            make(SanitizerRules::of_this_build(), &open, &handles).is_ok(),
            "{case}: no rule closes a point"
        );
    }
}
