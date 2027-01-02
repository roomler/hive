//! The plan of a launch of Claude Code against what it may and may not give: the closed list of
//! flags and the widening rule, the session's ids, the profile it runs on, and the one place of
//! the model and the effort.
//!
//! The control is held over a seam that records what reaches it, and over the fake harness of the
//! test kit, which speaks the stream of Claude Code ([`KitSpawn`]): the process that runs the plan
//! reports its version, takes the flags, the brief and an interrupt, and ends.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_adapter::{
    AdapterLevel, Capability, CarryOver, Control, ControlError, Cx, HarnessVersion, Known, Launch,
    Observed, OpenCall, OpenRequest, Reach, Sink, Steer, Tested, Tree,
};
use hive_claude::adapter::{declaration, harness};
use hive_claude::hooks::point::HookPoint;
use hive_claude::launch::args::{Arg, Asked, Definition, Effect, Mode, Widening, render};
use hive_claude::launch::control::{
    AnotherLogin, AsksAQuestion, ClaudeControl, Definitions, HoldsASecret, Judged, Logins,
    Observing, Raised, Seams, ShownAnother, Unheard, settings,
};
use hive_claude::launch::env::{
    ANTHROPIC_CONFIG, API_KEY, CONFIG_DIR, EnvPlan, EnvValue, KeyValue, LOGINS, Login, OVERRIDES,
    PROXIES, REROUTES, STATES, UNHOOKS, WATCHES, anthropic_folder, make_anthropic_folder,
    only_its_user,
};
use hive_claude::launch::profile::{HELPER, LOCAL, PROJECT, SERVED, Settings, TAKES, Where};
use hive_claude::launch::rest::{Busy, Rest, SAYS, WAKES_WITHIN};
use hive_claude::launch::root::repository_root;
use hive_claude::launch::rules::{self, Hook};
use hive_claude::launch::spawn::{Held, Lines, Plan as SpawnPlan, Spawn};
use hive_claude::launch::stream::{MASKED, UNSEARCHED};
use hive_claude::launch::{
    COMMAND_LINE_MOST, Refused, Start, command_line_length, folder, is_uuid, native, plan,
};
use hive_claude::render::{RoleDefinition, agents, connectors_file, connectors_folder};
use hive_claude::setup::launched::Launched;
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_claude::steer::{DENIED, QUESTION_TOOL};
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock};
use hive_core::cost::{MAX_EXACT, Money};
use hive_core::event::agent::StoppedBy;
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::session::CarryHow;
use hive_core::event::{Data, Event, EventId, EventKey, KindName, Source, permission};
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId, TurnId, WorkspaceId,
};
use hive_core::name::RoleName;
use hive_core::place::System;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{AgentOutcome, EndCause};
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_testkit::fake::args::{DIALECT, HOME, VARIABLES};
use hive_testkit::fake::claude::HARNESS;
use hive_testkit::fake::install::Folder;
use hive_testkit::fake::script::{Awaited, SCRIPT, Script, Step, Timed};
use hive_testkit::runner::process::Deadline;
use hive_testkit::scrub::{Class, Rules, Scrubber};
use proptest::prelude::*;
use serde_json::{Value, json};

/// The flags that the canary of B24 refuses and that no variant of the launch can give.
const NEVER: &[&str] = &[
    "--bare",
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--allowedTools",
    "--allowed-tools",
    "--plugin-dir",
    "--plugin-url",
    "--system-prompt",
    "--system-prompt-file",
    "--append-system-prompt",
    "--append-system-prompt-file",
    "--ide",
    "--chrome",
    "--remote-control",
    "--rc",
    "--permission-prompts",
];

/// The id of a new session.
const NEW: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
/// The id of the session that a resume or a fork goes on from.
const OLD: &str = "6fa459ea-ee8a-4ca4-894e-db77e160355e";

fn id(text: &str) -> ExternalId {
    ExternalId::from_reported(text).unwrap()
}

fn dial(text: &str) -> DialSetting {
    DialSetting::from_reported(text).unwrap()
}

fn role(name: &str) -> RoleName {
    name.parse().unwrap()
}

/// Every variant of [`Arg`], each with every value that changes what it does. The `match` names
/// every variant, so a variant added to the list fails to compile here until it is drawn.
fn palette() -> Vec<Arg> {
    let every = |arg: &Arg| match arg {
        Arg::Print
        | Arg::InputStreamJson
        | Arg::OutputStreamJson
        | Arg::Verbose
        | Arg::ReplayUserMessages
        | Arg::IncludeHookEvents
        | Arg::SessionId(_)
        | Arg::Resume(_)
        | Arg::ForkSession
        | Arg::Model(_)
        | Arg::Effort(_)
        | Arg::MaxBudget(_)
        | Arg::PermissionMode(_)
        | Arg::PermissionPromptStdio
        | Arg::Agents(_)
        | Arg::Agent(_)
        | Arg::AddDir(_)
        | Arg::McpConfig(_)
        | Arg::Settings(_)
        | Arg::StrictMcpConfig => (),
    };
    let mut args = vec![
        Arg::Print,
        Arg::InputStreamJson,
        Arg::OutputStreamJson,
        Arg::Verbose,
        Arg::ReplayUserMessages,
        Arg::IncludeHookEvents,
        Arg::SessionId(id(NEW)),
        Arg::Resume(id(OLD)),
        Arg::ForkSession,
        Arg::Model(dial("claude-opus-4-5")),
        Arg::Effort(dial("high")),
        Arg::MaxBudget(Money::from_micros(2_500_000).unwrap()),
        Arg::PermissionPromptStdio,
        Arg::Agents(r#"{"reviewer":{"description":"Reviews"}}"#.into()),
        Arg::Agent(role("reviewer")),
        Arg::AddDir("elsewhere".into()),
        Arg::McpConfig("mcp.json".into()),
        Arg::Settings("hooks.json".into()),
        Arg::StrictMcpConfig,
    ];
    args.extend(Mode::ALL.into_iter().map(Arg::PermissionMode));
    args.iter().for_each(every);
    args
}

/// Every widening, each once.
fn widenings() -> Vec<Widening> {
    vec![
        Widening::Mode(Mode::AcceptEdits),
        Widening::Mode(Mode::Auto),
        Widening::Mode(Mode::BypassPermissions),
        Widening::Agents,
        Widening::AddDir,
        Widening::McpConfig,
    ]
}

/// The widening that a flag and its value give, read from the words alone and from no function of
/// the crate: the oracle of the properties below.
fn widening_of(flag: &str, value: Option<&str>) -> Option<Widening> {
    match (flag, value) {
        ("--permission-mode", Some("acceptEdits")) => Some(Widening::Mode(Mode::AcceptEdits)),
        ("--permission-mode", Some("auto")) => Some(Widening::Mode(Mode::Auto)),
        ("--permission-mode", Some("bypassPermissions")) => {
            Some(Widening::Mode(Mode::BypassPermissions))
        }
        ("--agents", _) => Some(Widening::Agents),
        ("--add-dir", _) => Some(Widening::AddDir),
        ("--mcp-config", _) => Some(Widening::McpConfig),
        _ => None,
    }
}

/// The widening of one flag, from its words alone.
fn widening_of_arg(arg: &Arg) -> Option<Widening> {
    let words = arg.words().unwrap();
    widening_of(&words[0], words.get(1).map(String::as_str))
}

#[test]
fn no_variant_renders_a_flag_that_is_never_given() {
    let everything = Definition {
        role: None,
        widens: widenings(),
        connectors: None,
    };
    let words = render(&palette(), &Asked::by(&everything)).unwrap();
    for never in NEVER {
        assert!(!words.iter().any(|word| word == never), "{never}");
    }
    assert!(
        words
            .windows(2)
            .filter(|pair| pair[0] == "--permission-prompt-tool")
            .all(|pair| pair[1] == "stdio"),
        "the prompt tool is Hive's own, on standard input"
    );
    for arg in palette() {
        assert_eq!(
            arg.effect() == Effect::Narrows || arg.effect() == Effect::Neutral,
            widening_of_arg(&arg).is_none(),
            "{arg:?} is marked as the words say"
        );
    }
}

/// The settings of a profile as Hive's setup leaves them, on settings that held `before`.
fn set_up(before: &Value) -> Vec<u8> {
    let entries = Entries {
        binary: "/opt/hive/bin/hive".into(),
        status_line: format!("/opt/hive/bin/hive{STATUS_WORDS}fedcba9876543210"),
        home: None,
        form: Form::Command,
    };
    let before = serde_json::to_vec_pretty(before).unwrap();
    hive_claude::setup::plan(Some(&before), &entries)
        .unwrap()
        .after
}

/// The settings of a launch whose workspace has no settings files.
fn profile(bytes: Vec<u8>) -> Settings {
    Settings {
        profile: Some(bytes),
        ..Settings::default()
    }
}

/// A program of the harness by an absolute path on this system.
fn program() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\tools\claude.exe")
    } else {
        PathBuf::from("/opt/tools/claude")
    }
}

/// The folder of the launched sessions, with a space, a quote and a dollar in its name.
fn sessions() -> PathBuf {
    let base = if cfg!(windows) {
        r"C:\hive"
    } else {
        "/srv/hive"
    };
    Path::new(base).join("sessions of 'one' $HOME")
}

/// A launch placed on a model with this effort.
fn launch(effort: Option<&str>) -> Launch {
    launch_on("claude-opus-4-5", effort)
}

/// A launch placed on this model with this effort.
fn launch_on(model: &str, effort: Option<&str>) -> Launch {
    let at = Timestamp::from_unix_millis(1_766_000_000_000).unwrap();
    let placement = Placement::new(PlacementFields::Observed {
        harness: harness(),
        node: NodeId::new(at, [3; RANDOM_BYTES]),
        workspace: WorkspaceId::new(at, [4; RANDOM_BYTES]),
        model: Some(dial(model)),
        effort: effort.map(dial),
        account: None,
    })
    .unwrap();
    Launch::new(
        SessionId::derived(&harness(), None, &id(NEW)),
        placement,
        "workspace".into(),
        "profile".into(),
        "the brief".into(),
    )
}

/// The plan of a launch of a new session on a profile that is set up.
fn planned(
    launch: &Launch,
    start: &Start,
    definition: &Definition,
) -> Result<Vec<String>, Refused> {
    plan(
        launch,
        start,
        definition,
        Login::Profile,
        &profile(set_up(&json!({}))),
        &program(),
        &sessions(),
    )
    .map(|plan| plan.args)
}

/// The values that follow a flag in the words, each time it is given.
fn values<'a>(words: &'a [String], flag: &str) -> Vec<&'a str> {
    words
        .windows(2)
        .filter(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
        .collect()
}

#[test]
fn the_effort_is_set_once_as_a_flag_and_by_no_variable() {
    let definition = Definition::default();
    let start = Start::New(id(NEW));
    let words = planned(&launch(Some("high")), &start, &definition).unwrap();
    assert_eq!(values(&words, "--effort"), ["high"]);
    assert_eq!(values(&words, "--model"), ["claude-opus-4-5"]);
    let words = planned(&launch(None), &start, &definition).unwrap();
    assert!(!words.iter().any(|word| word == "--effort"), "{words:?}");
    let plan = plan(
        &launch(Some("high")),
        &start,
        &definition,
        Login::Profile,
        &profile(set_up(&json!({}))),
        &program(),
        &sessions(),
    )
    .unwrap();
    for name in ["CLAUDE_CODE_EFFORT_LEVEL", "MAX_THINKING_TOKENS"] {
        assert!(plan.env.remove.contains(&name), "{name} is removed");
    }
    let set: Vec<&str> = plan.env.set.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        set,
        [CONFIG_DIR, ANTHROPIC_CONFIG, WATCHES, STATES],
        "no variable is set but the profile, the folder of Anthropic profiles, the word on the mods and the one on the state"
    );
}

/// However a session starts, the harness gets the whole cap once and as a plain number, a session without one
/// gets no flag of it, and one that could spend nothing does not start.
#[test]
fn a_cap_is_given_to_the_harness_at_each_start_and_a_cap_of_nothing_starts_nothing() {
    let definition = Definition::default();
    let capped = |micros: Option<u64>| {
        let mut launch = launch(Some("high"));
        launch.cap = micros.map(|micros| Money::from_micros(micros).unwrap());
        launch
    };
    for start in [
        Start::New(id(NEW)),
        Start::Resume(id(OLD)),
        Start::Fork {
            from: id(OLD),
            id: id(NEW),
        },
    ] {
        for (micros, said) in [
            (1, "0.000001"),
            (1_250_000, "1.250000"),
            (2_000_000, "2.000000"),
            (MAX_EXACT, "9007199254.740991"),
        ] {
            let words = planned(&capped(Some(micros)), &start, &definition).unwrap();
            assert_eq!(values(&words, "--max-budget-usd"), [said], "{start:?}");
        }
        let words = planned(&capped(None), &start, &definition).unwrap();
        assert!(
            !words.iter().any(|word| word == "--max-budget-usd"),
            "{words:?}"
        );
        assert_eq!(
            planned(&capped(Some(0)), &start, &definition),
            Err(Refused::NothingLeft),
            "{start:?}"
        );
    }
}

/// The harness looks for the login of a profile that a variable names in another place than for that
/// of the default one, so a launch on the default profile names none.
#[test]
fn a_launch_on_the_default_profile_names_it_by_no_variable() {
    let settings = Settings {
        default: true,
        ..profile(set_up(&json!({})))
    };
    let plan = plan(
        &launch(Some("high")),
        &Start::New(id(NEW)),
        &Definition::default(),
        Login::Profile,
        &settings,
        &program(),
        &sessions(),
    )
    .unwrap();
    let set: Vec<&str> = plan.env.set.iter().map(|(name, _)| *name).collect();
    assert_eq!(set, [ANTHROPIC_CONFIG, WATCHES, STATES]);
    assert!(
        plan.env.remove.contains(&CONFIG_DIR),
        "one of the daemon's own goes along"
    );
}

#[test]
fn a_profile_that_sets_an_override_refuses_the_launch_naming_it() {
    let start = Start::New(id(NEW));
    for (name, _) in OVERRIDES.iter().chain(LOGINS) {
        for spelt in [name.to_string(), name.to_ascii_lowercase()] {
            let mut env = serde_json::Map::new();
            env.insert("PATH_EXTRA".into(), json!("x"));
            env.insert(spelt.clone(), json!("x"));
            let settings = set_up(&json!({ "env": env }));
            let refused = plan(
                &launch(Some("high")),
                &start,
                &Definition::default(),
                Login::Profile,
                &profile(settings),
                &program(),
                &sessions(),
            )
            .unwrap_err();
            assert_eq!(
                refused,
                Refused::Overridden(Where::Profile, name),
                "{spelt}"
            );
            assert!(refused.to_string().contains(name), "{refused}");
        }
    }
    let settings =
        set_up(&json!({"env": {"PATH_EXTRA": "x", "CLAUDE_CODE_MAX_OUTPUT_TOKENS": "8"}}));
    assert!(
        plan(
            &launch(Some("high")),
            &start,
            &Definition::default(),
            Login::Profile,
            &profile(settings),
            &program(),
            &sessions(),
        )
        .is_ok(),
        "a variable that overrides nothing of the launch stays"
    );
}

#[test]
fn a_profile_without_the_setup_of_hive_refuses_the_launch() {
    let whole = set_up(&json!({}));
    let mut one_point_short: Value = serde_json::from_slice(&whole).unwrap();
    one_point_short["hooks"]
        .as_object_mut()
        .unwrap()
        .remove("Stop")
        .unwrap();
    let one_point_short = serde_json::to_vec(&one_point_short).unwrap();
    let with_bom = [b"\xEF\xBB\xBF".as_slice(), &whole].concat();
    let start = Start::New(id(NEW));
    let refused = |settings: Option<&[u8]>| {
        plan(
            &launch(Some("high")),
            &start,
            &Definition::default(),
            Login::Profile,
            &Settings {
                profile: settings.map(<[u8]>::to_vec),
                ..Settings::default()
            },
            &program(),
            &sessions(),
        )
        .err()
    };
    assert_eq!(refused(None), Some(Refused::NotSetUp), "no settings");
    assert_eq!(
        refused(Some(b"{")),
        Some(Refused::Unread(Where::Profile)),
        "no JSON"
    );
    assert_eq!(refused(Some(b"{}")), Some(Refused::NotSetUp), "no hooks");
    assert_eq!(
        refused(Some(&one_point_short)),
        Some(Refused::NotSetUp),
        "a point without Hive's hook"
    );
    assert_eq!(refused(Some(&whole)), None, "set up");
    assert_eq!(
        refused(Some(&with_bom)),
        None,
        "set up, with a byte order mark"
    );
}

#[test]
fn a_shim_or_a_program_by_a_relative_path_is_refused() {
    let start = Start::New(id(NEW));
    let refused = |program: &Path| {
        plan(
            &launch(Some("high")),
            &start,
            &Definition::default(),
            Login::Profile,
            &profile(set_up(&json!({}))),
            program,
            &sessions(),
        )
        .err()
    };
    let folder = program().parent().unwrap().to_path_buf();
    for shim in [
        "claude.cmd",
        "claude.CMD",
        "claude.bat",
        "claude.ps1",
        "claude.cmd ",
        "claude.cmd.",
        "claude.BAT. .",
    ] {
        assert_eq!(refused(&folder.join(shim)), Some(Refused::Shim), "{shim}");
    }
    assert_eq!(refused(Path::new("claude")), Some(Refused::NotAbsolute));
    assert_eq!(refused(&program()), None);
}

/// A name without its ending is refused on Windows, where the start and the question for the
/// version would run different files for it, and both ask the one rule.
#[test]
fn a_program_without_its_ending_is_refused_by_the_plan_and_before_the_version_is_asked() {
    let folder = program().parent().unwrap().to_path_buf();
    // Both refusals of a file that is not the binary say the same of what to give in its place.
    let [shim, no_ending] = [Refused::Shim, Refused::NoEnding].map(|refused| {
        let words = refused.to_string();
        words.split_once(": ").expect("what to give").1.to_owned()
    });
    assert_eq!(shim, no_ending);
    for (name, on_windows) in [
        ("claude", Some(Refused::NoEnding)),
        ("claude.2", Some(Refused::NoEnding)),
        ("claude.exe.", Some(Refused::NoEnding)),
        ("claude.exe", None),
        ("claude.EXE", None),
    ] {
        let named = folder.join(name);
        let expected = on_windows.filter(|_| cfg!(windows));
        assert_eq!(native(&named).err(), expected, "{name}");
        let planned = plan(
            &launch(Some("high")),
            &Start::New(id(NEW)),
            &Definition::default(),
            Login::Profile,
            &profile(set_up(&json!({}))),
            &named,
            &sessions(),
        );
        assert_eq!(planned.err(), expected, "{name}");

        let scratch = Scratch::new("ending");
        let recorder = Recorder::reporting(Some(VERSION));
        let installed = control_over(&scratch, recorder.clone(), named, &[]).installed();
        assert_eq!(installed.is_err(), expected.is_some(), "{name}");
        assert_eq!(recorder.seen().is_empty(), expected.is_some(), "{name}");
    }
}

#[test]
fn an_id_that_is_no_uuid_names_no_session_and_no_folder() {
    for text in [
        "../escape",
        "1b4e28ba-2fa1-41d2-883f-0016d3cca42",
        "1b4e28ba-2fa1-41d2-883f-0016d3cca4277",
        "1b4e28bc_2fa1_41d2_883f_0016d3cca427",
        "1b4e28ba-2fa1-41d2-883f-0016d3cca42g",
        "--resume",
    ] {
        assert!(!is_uuid(text), "{text}");
        let bad = id(text);
        for start in [
            Start::New(bad.clone()),
            Start::Resume(bad.clone()),
            Start::Fork {
                from: bad.clone(),
                id: id(NEW),
            },
            Start::Fork {
                from: id(OLD),
                id: bad.clone(),
            },
        ] {
            assert_eq!(
                planned(&launch(None), &start, &Definition::default()),
                Err(Refused::Id),
                "{start:?}"
            );
        }
    }
    assert!(is_uuid(NEW) && is_uuid(&NEW.to_ascii_uppercase()));
}

#[test]
fn a_resume_gives_no_session_id_and_a_fork_gives_the_new_one() {
    let definition = Definition::default();
    let new = planned(&launch(None), &Start::New(id(NEW)), &definition).unwrap();
    assert_eq!(values(&new, "--session-id"), [NEW]);
    assert!(values(&new, "--resume").is_empty());
    let resume = planned(&launch(None), &Start::Resume(id(OLD)), &definition).unwrap();
    assert_eq!(values(&resume, "--resume"), [OLD]);
    assert!(values(&resume, "--session-id").is_empty(), "{resume:?}");
    assert!(!resume.iter().any(|word| word == "--fork-session"));
    let fork = Start::Fork {
        from: id(OLD),
        id: id(NEW),
    };
    let forked = planned(&launch(None), &fork, &definition).unwrap();
    assert_eq!(values(&forked, "--resume"), [OLD]);
    assert_eq!(values(&forked, "--session-id"), [NEW]);
    assert!(forked.iter().any(|word| word == "--fork-session"));
    assert_eq!(fork.session(), &id(NEW), "the fork runs as the new session");
}

#[test]
fn a_role_is_rendered_as_its_json_in_one_word() {
    let reviewer = RoleDefinition {
        name: role("reviewer"),
        description: "Reviews a change".into(),
        body: "Review the diff.".into(),
        tools: None,
    };
    let definition = Definition {
        role: Some(reviewer),
        widens: Vec::new(),
        connectors: None,
    };
    let mut with_role = launch(None);
    with_role.role = Some(role("reviewer"));
    let start = Start::New(id(NEW));
    let words = planned(&with_role, &start, &definition).unwrap();
    let json = agents(definition.role.as_ref().unwrap());
    assert_eq!(values(&words, "--agents"), [json.as_str()]);
    assert_eq!(values(&words, "--agent"), ["reviewer"]);
    assert_eq!(
        planned(&launch(None), &start, &definition),
        Err(Refused::Role),
        "the definition renders a role the launch does not have"
    );
    let mut other = launch(None);
    other.role = Some(role("writer"));
    assert_eq!(planned(&other, &start, &definition), Err(Refused::Role));
    assert_eq!(
        planned(&with_role, &start, &Definition::default()),
        Err(Refused::Role),
        "the launch has a role that the definition does not render"
    );
}

#[test]
fn a_key_reaches_the_plan_as_its_variable_and_no_word() {
    let secret = "sk-planted-1c9d";
    let mut plan = plan(
        &launch(Some("high")),
        &Start::New(id(NEW)),
        &Definition::default(),
        Login::Key,
        &profile(set_up(&json!({}))),
        &program(),
        &sessions(),
    )
    .unwrap();
    let of_a_key = |plan: &SpawnPlan| {
        let set = plan.env.set.iter();
        set.filter(|(_, value)| matches!(value, EnvValue::Key(_)))
            .count()
    };
    assert_eq!(
        of_a_key(&plan),
        0,
        "no key is asked for before the plan stands"
    );
    // Without the key the process would pay by another login, so the plan is not handed on.
    let lacks = plan.env.handed().unwrap_err().to_string();
    assert!(lacks.contains("ANTHROPIC_API_KEY"), "{lacks}");
    plan.env.signs_in(KeyValue::new(secret.into()));
    assert!(plan.env.handed().is_ok());
    assert!(!plan.args.iter().any(|word| word.contains(secret)));
    assert!(!format!("{plan:?}").contains(secret));
    let keys: Vec<&str> = plan
        .env
        .set
        .iter()
        .filter(|(_, value)| matches!(value, EnvValue::Key(_)))
        .map(|(name, _)| *name)
        .collect();
    assert_eq!(keys, ["ANTHROPIC_API_KEY"]);
}

proptest! {
    #![proptest_config(config())]

    /// A list of flags renders where every flag that widens was asked for by the definition, and is
    /// refused naming the first widening that was not asked for otherwise. Which flag widens is
    /// read from its words, and not from the crate's marking of it.
    #[test]
    fn a_flag_that_widens_is_refused_unless_the_definition_asks_for_it(
        picks in proptest::collection::vec(0..palette().len(), 0..12),
        asked in proptest::collection::vec(0..widenings().len(), 0..4),
    ) {
        let palette = palette();
        let widenings = widenings();
        let args: Vec<Arg> = picks.iter().map(|pick| palette[*pick].clone()).collect();
        let definition = Definition {
            role: None,
            widens: asked.iter().map(|pick| widenings[*pick]).collect(),
            connectors: None,
        };
        let asked: Vec<Widening> = definition.widens.clone();
        let unasked = args
            .iter()
            .filter_map(widening_of_arg)
            .find(|widening| !asked.contains(widening));
        let unpaired = args.iter().any(|arg| matches!(arg, Arg::Agent(_)))
            != args.iter().any(|arg| matches!(arg, Arg::Agents(_)));
        match (render(&args, &Asked::by(&definition)), unasked) {
            (Err(Refused::Unpaired), None) if unpaired => {}
            (Ok(words), None) if !unpaired => {
                let expected: Vec<String> =
                    args.iter().flat_map(|arg| arg.words().unwrap()).collect();
                prop_assert_eq!(words, expected);
            }
            (Err(Refused::Widens(widening)), Some(first)) => prop_assert_eq!(widening, first),
            (rendered, unasked) => {
                prop_assert!(false, "rendered {rendered:?} where {unasked:?} was not asked for");
            }
        }
    }

    /// Nothing asked, nothing widens: every list that renders holds no flag that widens.
    #[test]
    fn nothing_asked_renders_nothing_that_widens(
        picks in proptest::collection::vec(0..palette().len(), 0..12),
    ) {
        let palette = palette();
        let args: Vec<Arg> = picks.iter().map(|pick| palette[*pick].clone()).collect();
        let widens = args.iter().any(|arg| widening_of_arg(arg).is_some());
        match render(&args, &Asked::nothing()) {
            Ok(words) => {
                prop_assert!(!widens);
                for (at, word) in words.iter().enumerate() {
                    let value = words.get(at + 1).map(String::as_str);
                    prop_assert_eq!(widening_of(word, value), None);
                }
            }
            Err(refused) => prop_assert!(
                widens || refused == Refused::Unpaired,
                "{refused}"
            ),
        }
    }

    /// A value that begins with `-`, or a path that is empty, is refused naming its flag, so that no
    /// value is read as a flag of its own.
    #[test]
    fn a_value_that_reads_as_a_flag_is_refused(tail in "[a-z-]{0,20}") {
        let flagged = format!("-{tail}");
        let everything = Asked::by(&Definition { role: None, widens: widenings(), connectors: None });
        for arg in [
            Arg::Model(dial(&flagged)),
            Arg::Effort(dial(&flagged)),
            Arg::SessionId(id(&flagged)),
            Arg::Resume(id(&flagged)),
            Arg::AddDir(flagged.clone().into()),
            Arg::McpConfig(PathBuf::new()),
            Arg::Agents(String::new()),
        ] {
            prop_assert_eq!(render(&[Arg::Print, arg.clone()], &everything), Err(Refused::Value(arg.flag())));
        }
    }
}

#[test]
fn a_settings_file_of_the_workspace_that_sets_an_override_or_does_not_read_refuses_the_launch() {
    let start = Start::New(id(NEW));
    let refused = |settings: &Settings| {
        plan(
            &launch(Some("high")),
            &start,
            &Definition::default(),
            Login::Profile,
            settings,
            &program(),
            &sessions(),
        )
        .err()
    };
    let with = |at: Where, bytes: &[u8]| {
        let mut settings = profile(set_up(&json!({})));
        match at {
            Where::Project => settings.project = Some(bytes.to_vec()),
            Where::RootLocal => settings.root_local = Some(bytes.to_vec()),
            _ => settings.local = Some(bytes.to_vec()),
        }
        settings
    };
    for (at, file, spelt, name) in [
        (
            Where::Project,
            PROJECT,
            "ANTHROPIC_MODEL",
            "ANTHROPIC_MODEL",
        ),
        (
            Where::Local,
            LOCAL,
            "claude_code_effort_level",
            "CLAUDE_CODE_EFFORT_LEVEL",
        ),
        (
            Where::RootLocal,
            LOCAL,
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_BASE_URL",
        ),
    ] {
        let mut env = serde_json::Map::new();
        env.insert("PATH_EXTRA".into(), json!("x"));
        env.insert(spelt.into(), json!("x"));
        let sets = serde_json::to_vec(&json!({ "env": env })).unwrap();
        let refusal = refused(&with(at, &sets)).unwrap();
        assert_eq!(refusal, Refused::Overridden(at, name), "{file}");
        assert!(refusal.to_string().contains(file), "{refusal}");
        assert!(refusal.to_string().contains(name), "{refusal}");
        assert_eq!(
            refused(&with(at, b"{\"env\":{},}")),
            Some(Refused::Unread(at)),
            "{file} does not read"
        );
        for not_an_object in [&b"[]"[..], br#""text""#, b"null", b"3"] {
            assert_eq!(
                refused(&with(at, not_an_object)),
                Some(Refused::Unread(at)),
                "{file} reads as JSON that is not an object"
            );
        }
        assert_eq!(
            refused(&with(at, br#"{"env":{"PATH_EXTRA":"x"}}"#)),
            None,
            "{file} sets nothing that overrides"
        );
    }
}

/// A settings file of the workspace that sets `apiKeyHelper` refuses the launch, naming the file,
/// whatever its value; the profile's own settings may set it, and a launch on the key of an API
/// account is refused the same way.
#[test]
fn a_settings_file_of_the_workspace_that_sets_a_key_helper_refuses_the_launch() {
    let refused = |settings: &Settings, login: Login| {
        plan(
            &launch(Some("high")),
            &Start::New(id(NEW)),
            &Definition::default(),
            login,
            settings,
            &program(),
            &sessions(),
        )
        .err()
    };
    for (at, file) in [
        (Where::Project, PROJECT),
        (Where::Local, LOCAL),
        (Where::RootLocal, LOCAL),
    ] {
        for value in [json!("print-a-key"), json!(""), json!(null)] {
            let mut settings = profile(set_up(&json!({})));
            let bytes = serde_json::to_vec(&json!({ HELPER: value })).unwrap();
            match at {
                Where::Project => settings.project = Some(bytes),
                Where::RootLocal => settings.root_local = Some(bytes),
                _ => settings.local = Some(bytes),
            }
            for login in [Login::Profile, Login::Key] {
                let refusal = refused(&settings, login);
                assert_eq!(refusal, Some(Refused::Helper(at)), "{file} {value}");
                let text = refusal.unwrap().to_string();
                assert!(text.contains(file) && text.contains(HELPER), "{text}");
            }
        }
    }
    let mut settings = profile(set_up(&json!({ HELPER: "print-a-key" })));
    settings.project = Some(br#"{"apiKeyHelperNote":"x","env":{}}"#.to_vec());
    assert_eq!(
        refused(&settings, Login::Profile),
        None,
        "the profile's own helper and another key of the workspace are no refusal"
    );
}

/// A settings file of the workspace that names a proxy, or whom the session trusts, could lead the key of an API
/// account to another machine. So it refuses a launch by a key, whatever the value and the case of the name. The
/// profile's settings are the person's own and may name one, and so may the workspace's where no key is given.
#[test]
fn a_settings_file_of_the_workspace_that_leads_the_key_elsewhere_refuses_the_launch() {
    let refused = |settings: &Settings, login: Login| {
        let launch = launch(Some("high"));
        let (start, asks) = (Start::New(id(NEW)), Definition::default());
        plan(
            &launch,
            &start,
            &asks,
            login,
            settings,
            &program(),
            &sessions(),
        )
        .err()
    };
    assert!(PROXIES.iter().all(|proxy| REROUTES.contains(proxy)));
    for name in REROUTES {
        let env = |name: &str| json!({ "env": { "PLANTED_NOTE": "x", name: "" } });
        let of_the_profile = || profile(set_up(&env(name)));
        assert_eq!(refused(&of_the_profile(), Login::Key), None, "{name}");
        for (at, file) in [
            (Where::Project, PROJECT),
            (Where::Local, LOCAL),
            (Where::RootLocal, LOCAL),
        ] {
            for spelt in [name.to_owned(), name.to_ascii_lowercase()] {
                let mut settings = profile(set_up(&json!({})));
                let bytes = serde_json::to_vec(&env(&spelt)).unwrap();
                match at {
                    Where::Project => settings.project = Some(bytes),
                    Where::RootLocal => settings.root_local = Some(bytes),
                    _ => settings.local = Some(bytes),
                }
                assert_eq!(refused(&settings, Login::Profile), None, "{file} {spelt}");
                let refusal = refused(&settings, Login::Key);
                assert_eq!(refusal, Some(Refused::Rerouted(at, name)), "{file} {spelt}");
                let text = refusal.unwrap().to_string();
                assert!(text.contains(file) && text.contains(name), "{text}");
            }
        }
    }
}

/// The harness loads no mod again while a launched session runs, since the launch says so by a variable. A
/// settings file may say the same. One that says anything else refuses the launch, wherever it stands and in
/// whatever case it writes the name.
#[test]
fn a_settings_file_that_has_a_mod_loaded_again_refuses_the_launch() {
    let refused = |settings: &Settings| {
        plan(
            &launch(Some("high")),
            &Start::New(id(NEW)),
            &Definition::default(),
            Login::Profile,
            settings,
            &program(),
            &sessions(),
        )
        .err()
    };
    let settings = |at: Where, env: &Value| {
        let bytes = || Some(serde_json::to_vec(&json!({ "env": env })).unwrap());
        let mut settings = profile(set_up(&match at {
            Where::Profile => json!({ "env": env }),
            _ => json!({}),
        }));
        match at {
            Where::Project => settings.project = bytes(),
            Where::Local => settings.local = bytes(),
            Where::RootLocal => settings.root_local = bytes(),
            _ => {}
        }
        settings
    };
    let small = WATCHES.to_ascii_lowercase();
    for at in [
        Where::Profile,
        Where::Project,
        Where::Local,
        Where::RootLocal,
    ] {
        for value in [
            json!("1"),
            json!("true"),
            json!(""),
            json!(" 0"),
            json!(1),
            json!(0),
            json!(null),
        ] {
            for name in [WATCHES, small.as_str()] {
                assert_eq!(
                    refused(&settings(at, &json!({ name: value }))),
                    Some(Refused::Overridden(at, WATCHES)),
                    "{name} {value}"
                );
            }
        }
        for name in [WATCHES, small.as_str()] {
            assert_eq!(
                refused(&settings(at, &json!({ name: "0" }))),
                None,
                "{name}"
            );
        }
        assert_eq!(
            refused(&settings(at, &json!({ WATCHES: "0", small.as_str(): "1" }))),
            Some(Refused::Overridden(at, WATCHES)),
            "one name in two cases"
        );
        assert_eq!(
            refused(&settings(
                at,
                &json!({ WATCHES: "0", "MAX_THINKING_TOKENS": "0" })
            )),
            Some(Refused::Overridden(at, "MAX_THINKING_TOKENS")),
            "what is allowed is one value of one name"
        );
    }
}

/// Every variable that the vendor's reference of the variables of Claude Code, its page of
/// authentication and the reference of the federation of the identity of a workload name as moving
/// the model, the effort, the reasoning or the account of a session, or as starting it without the hooks of its
/// launch, is one that a launch removes and refuses, so that a name taken out of the lists fails here.
#[test]
fn every_variable_that_moves_the_model_the_effort_or_the_account_is_scrubbed() {
    let overrides = [
        "CLAUDE_CODE_EFFORT_LEVEL",
        "ANTHROPIC_MODEL",
        "CLAUDE_CODE_SUBAGENT_MODEL",
        "ANTHROPIC_DEFAULT_OPUS_MODEL",
        "ANTHROPIC_DEFAULT_SONNET_MODEL",
        "ANTHROPIC_DEFAULT_HAIKU_MODEL",
        "ANTHROPIC_DEFAULT_FABLE_MODEL",
        "ANTHROPIC_DEFAULT_MODEL",
        "ANTHROPIC_SMALL_FAST_MODEL",
        "CLAUDE_CODE_SUBAGENT_EFFORT",
        "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
        "MAX_THINKING_TOKENS",
        "CLAUDE_CODE_WEB_SEARCH_MODEL",
        "CLAUDE_CODE_AUTO_MODE_MODEL",
        "CLAUDE_CODE_EXTRA_BODY",
        "CLAUDE_CODE_DISABLE_THINKING",
        "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING",
        "CLAUDE_CODE_SAFE_MODE",
        "CLAUDE_CODE_SIMPLE",
    ];
    let logins = [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_REFRESH_TOKEN",
        "ANTHROPIC_BASE_URL",
        "ANTHROPIC_CUSTOM_HEADERS",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_USE_ANTHROPIC_AWS",
        "CLAUDE_CODE_USE_ANTHROPIC_GOOGLE_CLOUD",
        "CLAUDE_CODE_USE_MANTLE",
        "ANTHROPIC_PROFILE",
        "ANTHROPIC_FEDERATION_RULE_ID",
        "ANTHROPIC_ORGANIZATION_ID",
        "ANTHROPIC_AWS_API_KEY",
        "ANTHROPIC_FOUNDRY_API_KEY",
        "ANTHROPIC_FOUNDRY_AUTH_TOKEN",
        "AWS_BEARER_TOKEN_BEDROCK",
        "ANTHROPIC_CONFIG_DIR",
        "ANTHROPIC_IDENTITY_TOKEN",
        "ANTHROPIC_IDENTITY_TOKEN_FILE",
        "ANTHROPIC_WORKSPACE_ID",
        "ANTHROPIC_SERVICE_ACCOUNT_ID",
        "ANTHROPIC_AWS_BASE_URL",
        "ANTHROPIC_AWS_WORKSPACE_ID",
        "ANTHROPIC_BEDROCK_BASE_URL",
        "ANTHROPIC_BEDROCK_MANTLE_BASE_URL",
        "ANTHROPIC_FOUNDRY_BASE_URL",
        "ANTHROPIC_FOUNDRY_RESOURCE",
        "ANTHROPIC_GOOGLE_CLOUD_BASE_URL",
        "ANTHROPIC_GOOGLE_CLOUD_LOCATION",
        "ANTHROPIC_GOOGLE_CLOUD_PROJECT",
        "ANTHROPIC_GOOGLE_CLOUD_WORKSPACE_ID",
        "ANTHROPIC_VERTEX_BASE_URL",
        "ANTHROPIC_VERTEX_PROJECT_ID",
    ];
    let names = |list: &[(&str, &str)]| -> Vec<String> {
        let mut names: Vec<String> = list.iter().map(|(name, _)| (*name).to_owned()).collect();
        names.sort();
        names
    };
    let sorted = |list: &[&str]| -> Vec<String> {
        let mut names: Vec<String> = list.iter().map(|name| (*name).to_owned()).collect();
        names.sort();
        names
    };
    assert_eq!(names(OVERRIDES), sorted(&overrides));
    assert_eq!(names(LOGINS), sorted(&logins));
}

/// A folder of the test's own under the folder of temporary files, gone at the end of the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new(what: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("hive-claude-launch-{what}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Self(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A launch names a folder of Anthropic profiles of the session's own, which it makes for its user
/// alone and holding no profile, so that no active profile of the machine's default folder ranks
/// above the login of the placement's profile; a folder that holds a profile is refused.
#[test]
fn the_folder_of_anthropic_profiles_is_the_session_s_own_and_holds_no_profile() {
    let plan = plan(
        &launch(Some("high")),
        &Start::New(id(NEW)),
        &Definition::default(),
        Login::Profile,
        &profile(set_up(&json!({}))),
        &program(),
        &sessions(),
    )
    .unwrap();
    let named = plan
        .env
        .set
        .iter()
        .find(|(name, _)| *name == ANTHROPIC_CONFIG)
        .map(|(_, value)| value);
    let Some(EnvValue::Path(named)) = named else {
        panic!("the folder of Anthropic profiles is named by a path: {named:?}");
    };
    assert_eq!(*named, sessions().join(NEW).join("anthropic"));
    assert_eq!(*named, anthropic_folder(&plan.folder));
    assert!(plan.env.remove.contains(&ANTHROPIC_CONFIG));

    let scratch = Scratch::new("anthropic");
    let folder = anthropic_folder(&scratch.0.join("sessions").join(NEW));
    // A folder made as the system makes one takes the rights that its folder hands down: on
    // Windows those of the folder of temporary files, which name more principals than its user.
    fs::create_dir_all(&folder).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(
        !only_its_user(&folder).unwrap(),
        "a folder made as the system makes one is not its user's alone"
    );
    make_anthropic_folder(&folder).expect("a folder that is there and empty is taken");
    assert!(
        only_its_user(&folder).unwrap(),
        "a folder that was there is made its user's alone"
    );
    let fresh = anthropic_folder(&scratch.0.join("sessions").join(OLD));
    make_anthropic_folder(&fresh).unwrap();
    assert!(fresh.is_dir());
    assert_eq!(fs::read_dir(&fresh).unwrap().count(), 0, "it holds nothing");
    assert!(only_its_user(&fresh).unwrap(), "for its user alone");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&fresh).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "for its user alone");
    }
    make_anthropic_folder(&fresh).expect("a resume finds its folder empty and takes it");
    for planted in ["active_config", "configs"] {
        let path = folder.join(planted);
        if planted == "configs" {
            fs::create_dir(&path).unwrap();
            fs::write(path.join("default.json"), "{}").unwrap();
        } else {
            fs::write(&path, "work").unwrap();
        }
        let refused = make_anthropic_folder(&folder).unwrap_err();
        assert!(refused.to_string().contains(planted), "{refused}");
        if planted == "configs" {
            fs::remove_dir_all(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
    }
}

/// The checks of a plan come in their one order: a launch that fails every check is refused for
/// the first, and each one mended brings the next, until the plan stands.
#[test]
fn a_launch_is_refused_for_the_first_check_that_fails_in_their_order() {
    struct Case {
        model: &'static str,
        body: String,
        role_defined: bool,
        id: &'static str,
        fork_of_itself: bool,
        connectors: &'static str,
        program: PathBuf,
        settings: Settings,
    }
    let refused = |case: &Case| {
        let mut with_role = launch_on(case.model, None);
        with_role.role = Some(role("reviewer"));
        let definition = Definition {
            role: case.role_defined.then(|| RoleDefinition {
                name: role("reviewer"),
                description: "Reviews a change".into(),
                body: case.body.clone(),
                tools: None,
            }),
            widens: Vec::new(),
            connectors: Some(case.connectors.to_owned()),
        };
        let start = if case.fork_of_itself {
            Start::Fork {
                from: id(case.id),
                id: id(case.id),
            }
        } else {
            Start::New(id(case.id))
        };
        plan(
            &with_role,
            &start,
            &definition,
            Login::Profile,
            &case.settings,
            &case.program,
            &sessions(),
        )
        .err()
    };
    let mut case = Case {
        model: "-x",
        body: "x".repeat(COMMAND_LINE_MOST),
        role_defined: false,
        id: "not-a-uuid",
        fork_of_itself: true,
        connectors: "[]",
        program: PathBuf::from("claude.cmd"),
        settings: Settings {
            profile: None,
            project: Some(b"{,}".to_vec()),
            local: None,
            root_local: None,
            managed: Vec::new(),
            served: None,
            policy: None,
            default: false,
        },
    };
    let mut seen = Vec::new();
    let mut mend = |case: &mut Case, step: &dyn Fn(&mut Case)| {
        seen.push(refused(case));
        step(case);
    };
    mend(&mut case, &|case: &mut Case| {
        case.program = PathBuf::from("claude")
    });
    mend(&mut case, &|case: &mut Case| case.program = program());
    mend(&mut case, &|case: &mut Case| case.id = NEW);
    mend(&mut case, &|case: &mut Case| case.fork_of_itself = false);
    mend(&mut case, &|case: &mut Case| case.role_defined = true);
    mend(&mut case, &|case: &mut Case| {
        case.connectors = r#"{"mcpServers":{}}"#
    });
    mend(&mut case, &|case: &mut Case| {
        case.settings.profile = Some(b"{}".to_vec())
    });
    mend(&mut case, &|case: &mut Case| {
        case.settings.project = Some(br#"{"apiKeyHelper":"x"}"#.to_vec())
    });
    mend(&mut case, &|case: &mut Case| {
        case.settings.profile = Some(set_up(&json!({ "env": { "ANTHROPIC_MODEL": "x" } })));
    });
    mend(&mut case, &|case: &mut Case| {
        case.settings.profile = Some(set_up(&json!({})))
    });
    mend(&mut case, &|case: &mut Case| {
        case.settings.project = Some(b"{}".to_vec())
    });
    mend(&mut case, &|case: &mut Case| case.model = "claude-opus-4-5");
    mend(&mut case, &|case: &mut Case| {
        case.body = "Review the change.".into()
    });
    seen.push(refused(&case));
    // The length past the bound is held by the test of the bound below.
    let seen: Vec<Option<Refused>> = seen
        .into_iter()
        .map(|refusal| match refusal {
            Some(Refused::TooLong(length)) if length > COMMAND_LINE_MOST => {
                Some(Refused::TooLong(COMMAND_LINE_MOST + 1))
            }
            other => other,
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            Some(Refused::Shim),
            Some(Refused::NotAbsolute),
            Some(Refused::Id),
            Some(Refused::ForkOfItself),
            Some(Refused::Role),
            Some(Refused::Connectors),
            Some(Refused::NotSetUp),
            Some(Refused::Unread(Where::Project)),
            Some(Refused::NotSetUp),
            Some(Refused::Overridden(Where::Profile, "ANTHROPIC_MODEL")),
            Some(Refused::Helper(Where::Project)),
            Some(Refused::Value("--model")),
            Some(Refused::TooLong(COMMAND_LINE_MOST + 1)),
            None,
        ],
        "the checks of plan in crates/hive-claude/src/launch/mod.rs came in another order"
    );
}

#[test]
fn a_role_too_long_for_a_command_line_of_windows_is_refused() {
    let with_body = |body: String| {
        let mut with_role = launch(None);
        with_role.role = Some(role("reviewer"));
        let definition = Definition {
            role: Some(RoleDefinition {
                name: role("reviewer"),
                description: "Reviews a change".into(),
                body,
                tools: None,
            }),
            widens: Vec::new(),
            connectors: None,
        };
        plan(
            &with_role,
            &Start::New(id(NEW)),
            &definition,
            Login::Profile,
            &profile(set_up(&json!({}))),
            &program(),
            &sessions(),
        )
    };
    let empty = with_body(String::new()).unwrap();
    let room = COMMAND_LINE_MOST - command_line_length(&program(), &empty.args);
    let at_the_bound = with_body("x".repeat(room)).unwrap();
    assert_eq!(
        command_line_length(&program(), &at_the_bound.args),
        COMMAND_LINE_MOST
    );
    let refusal = with_body("x".repeat(room + 1)).unwrap_err();
    assert_eq!(refusal, Refused::TooLong(COMMAND_LINE_MOST + 1));
    assert!(
        refusal.to_string().contains(&COMMAND_LINE_MOST.to_string()),
        "{refusal}"
    );
}

/// The variable under which this test binary, started again by a test below, writes the
/// arguments that reached it.
const ECHO: &str = "HIVE_LAUNCH_TEST_ECHO";

/// The mark around what the binary started again writes.
const MARK: &str = "=====echo=====";

/// The words with which a test below starts this binary again, to run the test that echoes.
const AGAIN: [&str; 4] = [
    "--exact",
    "echo_the_arguments_where_asked",
    "--nocapture",
    "--test-threads=1",
];

/// No test of its own: where [`ECHO`] is set, it writes the arguments that reached this process on
/// standard error, as JSON between two marks, for the test that started it.
#[test]
fn echo_the_arguments_where_asked() {
    if std::env::var_os(ECHO).is_none() {
        return;
    }
    let words: Vec<String> = std::env::args().collect();
    let text = serde_json::to_string(&words).unwrap();
    std::io::stderr()
        .write_all(format!("\n{MARK}{text}{MARK}\n").as_bytes())
        .unwrap();
}

/// A role's definition reaches a process that the standard library starts as one argument, with
/// its quotes, spaces, tabs, backslashes and letters outside ASCII as they were: on Windows, where
/// the library quotes a command line for the process to read back, as on the other systems.
#[test]
fn a_role_reaches_the_process_as_one_argument_with_its_quotes_spaces_and_letters() {
    let reviewer = RoleDefinition {
        name: role("reviewer"),
        description: "Prüft «eine» Änderung, 検査".into(),
        body: "Say \"done\" in C:\\dir\\ and \\\"twice\\\\\"\tthen a tab, and end on a backslash\\"
            .into(),
        tools: Some(vec!["Read".into(), "Grep".into()]),
    };
    let definition = Definition {
        role: Some(reviewer.clone()),
        widens: Vec::new(),
        connectors: None,
    };
    let json = agents(&reviewer);
    let words = render(
        &[Arg::Agents(json.clone()), Arg::Agent(role("reviewer"))],
        &Asked::by(&definition),
    )
    .unwrap();
    assert_eq!(words, ["--agents", json.as_str(), "--agent", "reviewer"]);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(AGAIN)
        .arg(&words[1])
        .env(ECHO, "1")
        .output()
        .unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    let echoed = errors
        .split(MARK)
        .nth(1)
        .unwrap_or_else(|| panic!("{errors}"));
    let reached: Vec<String> = serde_json::from_str(echoed).unwrap();
    assert_eq!(
        reached.last(),
        Some(&json),
        "the argument reached the process whole"
    );
    let read: Value = serde_json::from_str(reached.last().unwrap()).unwrap();
    assert_eq!(read["reviewer"]["prompt"], json!(reviewer.body));
    assert_eq!(read["reviewer"]["description"], json!(reviewer.description));
}

/// The count of a command line is the count that Windows holds to: a line of
/// [`COMMAND_LINE_MOST`] characters starts, and a line of one more does not. The line holds a
/// character outside the basic plane, two units of UTF-16, and a quoted word that ends in
/// backslashes, which the quoting doubles.
#[cfg(windows)]
#[test]
fn a_command_line_at_the_bound_starts_on_windows_and_one_past_it_does_not() {
    let exe = std::env::current_exe().unwrap();
    let words = |fill: usize| {
        let mut words: Vec<String> = AGAIN.iter().map(|word| (*word).to_owned()).collect();
        words.push("Pr\u{fc}ft \u{1f41d}".to_owned());
        words.push(r"a folder\\".to_owned());
        words.push(format!(
            "{{\"q\": \"a \\\"b\\\\\\\" {}\"}}",
            "x".repeat(fill)
        ));
        words
    };
    let fill = COMMAND_LINE_MOST - command_line_length(&exe, &words(0));
    let start = |words: &[String]| Command::new(&exe).args(words).output();
    let at_the_bound = words(fill);
    assert_eq!(command_line_length(&exe, &at_the_bound), COMMAND_LINE_MOST);
    assert!(start(&at_the_bound).is_ok(), "a line at the bound starts");
    let past = words(fill + 1);
    assert!(
        start(&past).is_err(),
        "a line one past the bound does not start"
    );
}

/// `--agent` and `--agents` come together or not at all: `--agent` alone would run the session
/// as an agent that Hive did not render, and `--agents` alone hands it a role it does not run as.
#[test]
fn the_agent_and_its_definition_come_together_or_not_at_all() {
    let asked = Asked::by(&Definition {
        role: Some(RoleDefinition {
            name: role("reviewer"),
            description: "Reviews a change".into(),
            body: "Review the diff.".into(),
            tools: None,
        }),
        widens: Vec::new(),
        connectors: None,
    });
    let agent = Arg::Agent(role("reviewer"));
    let agents = Arg::Agents(r#"{"reviewer":{"description":"d","prompt":"p"}}"#.into());
    assert_eq!(
        render(std::slice::from_ref(&agent), &asked),
        Err(Refused::Unpaired)
    );
    assert_eq!(
        render(std::slice::from_ref(&agents), &asked),
        Err(Refused::Unpaired)
    );
    assert_eq!(
        render(&[agents, Arg::Print, agent], &asked).map(|words| words.len()),
        Ok(5)
    );
}

// The control of a launch, over a seam that records what reaches it.

/// What reached the recording seam, in order.
#[derive(Default)]
struct Recorder {
    /// The version that the program reports.
    version: Option<String>,
    /// What reached it.
    seen: Mutex<Vec<String>>,
    /// Whether a send to it fails, as to a process whose input closed.
    deaf: bool,
    /// What the session writes during the next send to it, and the kind of the error of that send,
    /// where it fails.
    refusing: Mutex<Option<(Option<std::io::ErrorKind>, Option<Value>)>>,
    /// What the session writes before its next start returns.
    at_once: Mutex<Option<Value>>,
    /// How many ends from now fail.
    end_fails: Mutex<u32>,
    /// What the test does during the next send to it.
    meanwhile: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Where the lines of the latest process that it started or reached go.
    lines: Mutex<Option<Arc<dyn Lines>>>,
    /// The kind of the error of each attach from now, where one fails.
    attach_fails: Mutex<Option<std::io::ErrorKind>>,
    /// The texts that the environment of the latest process that it started states.
    stated: Mutex<Vec<(String, String)>>,
    /// The keys that each process that it started was given, each with its variable.
    keys: Mutex<Vec<(&'static str, KeyValue)>>,
    /// The variables that each process it was asked for is not given, since each may hold a secret.
    left_out: Mutex<Vec<Vec<String>>>,
    /// Of each process that it was asked for, whether the variable of the profile is removed and whether it is
    /// set.
    profile: Mutex<Vec<(bool, bool)>>,
    /// How many bytes of whole lines it says that a process has written.
    written: AtomicU64,
    /// The lines of a process that ended, which the next attach gives.
    left: Mutex<Option<Vec<Vec<u8>>>>,
    /// The policy that the keys of the user hold, or the kind of the error where nobody can say whether they
    /// hold one. Nothing here says that they hold none.
    policy: Mutex<Option<Result<String, std::io::ErrorKind>>>,
}

impl Recorder {
    fn reporting(version: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            version: version.map(str::to_owned),
            seen: Mutex::default(),
            deaf: false,
            refusing: Mutex::default(),
            at_once: Mutex::default(),
            end_fails: Mutex::default(),
            meanwhile: Mutex::default(),
            lines: Mutex::default(),
            attach_fails: Mutex::default(),
            stated: Mutex::default(),
            keys: Mutex::default(),
            left_out: Mutex::default(),
            profile: Mutex::default(),
            written: AtomicU64::new(0),
            left: Mutex::default(),
            policy: Mutex::default(),
        })
    }

    /// A seam as [`Recorder::reporting`] gives it, to which every send fails.
    fn deaf(version: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            version: version.map(str::to_owned),
            seen: Mutex::default(),
            deaf: true,
            refusing: Mutex::default(),
            at_once: Mutex::default(),
            end_fails: Mutex::default(),
            meanwhile: Mutex::default(),
            lines: Mutex::default(),
            attach_fails: Mutex::default(),
            stated: Mutex::default(),
            keys: Mutex::default(),
            left_out: Mutex::default(),
            profile: Mutex::default(),
            written: AtomicU64::new(0),
            left: Mutex::default(),
            policy: Mutex::default(),
        })
    }

    /// Notes what the plan makes of the variable of the profile.
    fn names_the_profile(&self, env: &EnvPlan) {
        let removes = env.remove.contains(&CONFIG_DIR);
        let sets = env.set.iter().any(|(name, _)| *name == CONFIG_DIR);
        self.profile.lock().unwrap().push((removes, sets));
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    fn see(&self, what: String) {
        self.seen.lock().unwrap().push(what);
    }

    /// Writes a line as the latest process that it started or reached writes it.
    fn write(&self, line: &Value) {
        write_to(&self.latest(), line);
    }

    /// Where the lines of the latest process that it started or reached go.
    fn latest(&self) -> Arc<dyn Lines> {
        self.lines.lock().unwrap().clone().unwrap()
    }

    /// Makes the next send fail, once, with an error of this kind, after the session wrote this
    /// line.
    fn fail_next(&self, kind: std::io::ErrorKind, writes: Option<Value>) {
        *self.refusing.lock().unwrap() = Some((Some(kind), writes));
    }

    /// Makes the session write this line during the next send, which does not fail.
    fn write_during_next(&self, line: Value) {
        *self.refusing.lock().unwrap() = Some((None, Some(line)));
    }
}

/// Writes a line as the process whose lines go to `lines` writes it.
fn write_to(lines: &Arc<dyn Lines>, line: &Value) {
    lines.line(0, &serde_json::to_vec(line).unwrap());
}

impl Spawn for Recorder {
    fn policy(&self) -> std::io::Result<Option<String>> {
        let policy = self.policy.lock().unwrap().clone();
        policy.transpose().map_err(Into::into)
    }

    fn version(&self, _program: &Path, env: &EnvPlan) -> std::io::Result<Option<String>> {
        let folder = env.set.iter().find_map(|(name, value)| match value {
            EnvValue::Path(path) if *name == ANTHROPIC_CONFIG => Some(path.clone()),
            _ => None,
        });
        // The folder of Anthropic profiles is there, for its user alone and empty, before the
        // program is asked anything.
        let made = folder.is_some_and(|folder| {
            only_its_user(&folder).unwrap_or(false)
                && fs::read_dir(&folder).is_ok_and(|mut read| read.next().is_none())
        });
        self.see(format!("version, folder made: {made}"));
        self.left_out.lock().unwrap().push(env.left_out.clone());
        self.names_the_profile(env);
        Ok(self.version.clone())
    }

    fn start(&self, plan: &SpawnPlan, lines: Arc<dyn Lines>) -> std::io::Result<String> {
        *self.stated.lock().unwrap() = plan
            .env
            .set
            .iter()
            .filter_map(|(name, value)| match value {
                EnvValue::Text(text) => Some(((*name).to_owned(), text.clone())),
                _ => None,
            })
            .collect();
        self.keys
            .lock()
            .unwrap()
            .extend(plan.env.set.iter().filter_map(|(name, value)| match value {
                EnvValue::Key(key) => Some((*name, key.clone())),
                _ => None,
            }));
        self.see(format!("start {}", plan.args.join(" ")));
        self.left_out
            .lock()
            .unwrap()
            .push(plan.env.left_out.clone());
        self.names_the_profile(&plan.env);
        *self.lines.lock().unwrap() = Some(lines);
        let at_once = self.at_once.lock().unwrap().take();
        if let Some(line) = at_once {
            self.write(&line);
        }
        Ok("process-1".into())
    }

    fn send(&self, process: &str, line: &str) -> std::io::Result<()> {
        self.see(format!("send {process} {line}"));
        if self.deaf {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        let meanwhile = self.meanwhile.lock().unwrap().take();
        if let Some(meanwhile) = meanwhile {
            meanwhile();
        }
        let refusing = self.refusing.lock().unwrap().take();
        if let Some((kind, writes)) = refusing {
            if let Some(line) = writes {
                self.write(&line);
            }
            if let Some(kind) = kind {
                return Err(kind.into());
            }
        }
        Ok(())
    }

    fn end(&self, process: &str) -> std::io::Result<()> {
        self.see(format!("end {process}"));
        let mut fails = self.end_fails.lock().unwrap();
        if *fails > 0 {
            *fails -= 1;
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        Ok(())
    }

    fn written(&self, _process: &str) -> std::io::Result<u64> {
        Ok(self.written.load(Ordering::SeqCst))
    }

    fn attach(&self, process: &str, from: u64, lines: Arc<dyn Lines>) -> std::io::Result<()> {
        self.see(format!("attach {process} {from}"));
        if let Some(left) = self.left.lock().unwrap().take() {
            lines.over();
            let mut at = 0;
            for line in left {
                lines.line(at, &line);
                at += line.len() as u64 + 1;
            }
            lines.left();
            return Err(std::io::ErrorKind::NotConnected.into());
        }
        if let Some(kind) = *self.attach_fails.lock().unwrap() {
            return Err(kind.into());
        }
        *self.lines.lock().unwrap() = Some(lines);
        Ok(())
    }
}

/// The login of every account is the profile's own.
struct OwnLogin;

impl Logins for OwnLogin {
    fn login(&self, _account: Option<&AccountRef>) -> std::io::Result<Login> {
        Ok(Login::Profile)
    }
}

/// The person's definitions ask for nothing and give no role.
struct NoRole;

impl Definitions for NoRole {
    fn definition(&self, _launch: &Launch) -> std::io::Result<Definition> {
        Ok(Definition::default())
    }
}

/// A sink that takes nothing.
struct Nowhere;

impl Sink for Nowhere {
    fn take(&self, _observed: Observed) {}
}

/// A sink that keeps what it takes.
#[derive(Default)]
struct Kept(Mutex<Vec<Observed>>);

impl Sink for Kept {
    fn take(&self, observed: Observed) {
        self.0.lock().unwrap().push(observed);
    }
}

/// Hive knows nothing of any session.
struct Unknown;

impl Known for Unknown {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The context of the tests: a clock that stands at the start of the tests, entropy of a seed, and
/// a daemon that knows nothing of any session.
struct Standing;

impl Observing for Standing {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).unwrap();
        let clock = SimulatedClock::new(at);
        let entropy = SeededEntropy::new(7);
        observe(&Cx::new(
            NodeId::new(at, [7; RANDOM_BYTES]),
            &clock,
            &entropy,
            &Unknown,
        ));
    }
}

/// The version that the tokens of these tests are for.
const VERSION: &str = "2.1.347";

/// A token of this version.
fn token(version: &str) -> Tested {
    declaration()
        .tested(&HarnessVersion::from_reported(version).unwrap())
        .unwrap()
}

/// A control over a recording seam, in a scratch folder that holds a profile set up for Hive and
/// a workspace, with the capabilities of a launched session that the third part steers.
fn control(scratch: &Scratch, spawn: Arc<Recorder>) -> ClaudeControl {
    control_with(
        scratch,
        spawn,
        &[Capability::FollowUp, Capability::Interrupt],
    )
}

/// A control as [`control`] makes it, whose declaration names these capabilities.
fn control_with(
    scratch: &Scratch,
    spawn: Arc<Recorder>,
    capabilities: &[Capability],
) -> ClaudeControl {
    control_over(scratch, spawn, program(), capabilities)
}

/// A control as [`control_with`] makes it, over this seam and this program.
fn control_over(
    scratch: &Scratch,
    spawn: Arc<dyn Spawn>,
    program: PathBuf,
    capabilities: &[Capability],
) -> ClaudeControl {
    control_seeing(scratch, spawn, program, capabilities, Arc::new(Standing))
}

/// A control as [`control_over`] makes it, whose lines are observed in this context.
fn control_seeing(
    scratch: &Scratch,
    spawn: Arc<dyn Spawn>,
    program: PathBuf,
    capabilities: &[Capability],
    observing: Arc<dyn Observing>,
) -> ClaudeControl {
    control_of(
        scratch,
        spawn,
        program,
        capabilities,
        (observing, Arc::new(OwnLogin)),
    )
}

/// A control as [`control`] makes it, whose accounts sign in by this seam.
fn control_signing_in(
    scratch: &Scratch,
    spawn: Arc<dyn Spawn>,
    logins: Arc<dyn Logins>,
) -> ClaudeControl {
    control_of(scratch, spawn, program(), &[], (Arc::new(Standing), logins))
}

/// A control of a test over its seams.
fn control_of(
    scratch: &Scratch,
    spawn: Arc<dyn Spawn>,
    program: PathBuf,
    capabilities: &[Capability],
    (observing, logins): (Arc<dyn Observing>, Arc<dyn Logins>),
) -> ClaudeControl {
    let mut declared = declaration();
    for &capability in capabilities {
        declared
            .capabilities
            .insert(capability, BTreeSet::from([AdapterLevel::Exec]));
    }
    fs::create_dir_all(scratch.0.join("profile")).unwrap();
    fs::create_dir_all(scratch.0.join("workspace")).unwrap();
    fs::write(
        scratch.0.join("profile").join("settings.json"),
        set_up(&json!({})),
    )
    .unwrap();
    ClaudeControl::new(
        declared,
        Seams {
            spawn,
            logins,
            definitions: Arc::new(NoRole),
            program,
            sessions: scratch.0.join("sessions"),
            hook: hook(scratch),
            managed: Vec::new(),
            observing,
        },
    )
}

/// What the hooks of a session of these tests run, by paths with a space.
fn hook(scratch: &Scratch) -> Hook {
    Hook {
        binary: scratch.0.join("the program").join("hive"),
        home: scratch.0.join("the home"),
    }
}

/// A launch in the scratch folder, under the harness id `NEW`, whose brief has the id `OLD`.
fn launch_in(scratch: &Scratch) -> Launch {
    let mut launch = launch(Some("high"));
    launch.workspace = scratch.0.join("workspace");
    launch.profile = scratch.0.join("profile");
    launch.harness_id = Some(id(NEW));
    launch.prompt = Some(id(OLD));
    launch
}

/// The line of a `send`, as JSON.
fn sent(seen: &str) -> Value {
    let line = seen.splitn(3, ' ').nth(2).unwrap();
    serde_json::from_str(line).unwrap()
}

/// The seam of a test for an account that pays by a key: it says so, and gives the key or says why not, each once it
/// is asked.
struct ByKey {
    spawn: Arc<Recorder>,
    gives: Result<&'static str, &'static str>,
}

impl Logins for ByKey {
    fn login(&self, _account: Option<&AccountRef>) -> std::io::Result<Login> {
        self.spawn.see("login".into());
        Ok(Login::Key)
    }

    fn key(&self, launch: &Launch) -> std::io::Result<KeyValue> {
        self.spawn.see(format!("key for {}", launch.session));
        let given = self.gives.map_err(std::io::Error::other)?;
        Ok(KeyValue::new(given.into()))
    }
}

/// A launch on an account that pays by a key asks for the key last: the program was asked for its version without
/// it, every file that the session reads is there, and nothing is left that could refuse the launch. The process is
/// given it, and where there is none nothing starts.
#[test]
fn the_key_of_an_account_is_asked_for_right_before_the_process_starts() {
    const PLANTED: &str = "sk-planted-5b1a";
    let by = |scratch: &Scratch, spawn: &Arc<Recorder>, gives| {
        let logins = Arc::new(ByKey {
            spawn: Arc::clone(spawn),
            gives,
        });
        let control = control_signing_in(scratch, Arc::clone(spawn) as Arc<dyn Spawn>, logins);
        control.launch(launch_in(scratch), &token(VERSION), Arc::new(Nowhere))
    };
    let launch = launch(Some("high"));
    let asked = format!("key for {}", launch.session);

    let scratch = Scratch::new("control-key");
    let spawn = Recorder::reporting(Some(VERSION));
    by(&scratch, &spawn, Ok(PLANTED)).unwrap();
    let seen = spawn.seen();
    assert_eq!(seen.len(), 5, "{seen:#?}");
    assert_eq!(seen[0], "login");
    assert!(seen[1].starts_with("version, "), "{}", seen[1]);
    assert_eq!(seen[2], asked);
    assert!(seen[3].starts_with("start -p "), "{}", seen[3]);
    assert!(seen[4].starts_with("send process-1 "), "{}", seen[4]);
    assert!(!seen.concat().contains(PLANTED), "the key is no word");
    assert_eq!(
        *spawn.keys.lock().unwrap(),
        [(API_KEY, KeyValue::from(PLANTED))]
    );

    // Another version is refused before anybody is asked for a key.
    let scratch = Scratch::new("control-key-version");
    let spawn = Recorder::reporting(Some("2.1.1"));
    by(&scratch, &spawn, Ok(PLANTED)).unwrap_err();
    assert!(!spawn.seen().contains(&asked), "{:#?}", spawn.seen());

    let scratch = Scratch::new("control-no-key");
    let spawn = Recorder::reporting(Some(VERSION));
    let error = by(&scratch, &spawn, Err("the vault is locked")).unwrap_err();
    assert!(error.to_string().contains("the vault is locked"), "{error}");
    assert_eq!(spawn.seen().last(), Some(&asked), "nothing was started");
}

/// A context as [`Standing`] is, which keeps what it is told of a session that pays by another login.
#[derive(Default)]
struct HearsOfLogins(Mutex<Vec<(ExternalId, Option<String>)>>);

impl Observing for HearsOfLogins {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        Standing.with(observe);
    }

    fn another_login(&self, session: &ExternalId, source: Option<&str>) {
        let told = (session.clone(), source.map(str::to_owned));
        self.0.lock().unwrap().push(told);
    }
}

/// A launch that its key ends, since there is none or since the session signed in with another one, leaves nothing by
/// which its session could count as one that Hive reads.
#[test]
fn a_launch_that_its_key_ends_is_read_no_more() {
    let another = json!({
        "type": "system", "subtype": "init", "session_id": NEW,
        "claude_code_version": VERSION, "apiKeySource": "none",
    });
    for (name, gives, at_once) in [
        ("control-unread-key", Err("the vault is locked"), None),
        ("control-unread-login", Ok("sk-planted-5b1a"), Some(another)),
    ] {
        let scratch = Scratch::new(name);
        let spawn = Recorder::reporting(Some(VERSION));
        *spawn.at_once.lock().unwrap() = at_once;
        let logins = Arc::new(ByKey {
            spawn: Arc::clone(&spawn),
            gives,
        });
        let control = control_signing_in(&scratch, Arc::clone(&spawn) as Arc<dyn Spawn>, logins);
        let launched = control.launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere));
        launched.unwrap_err();
        let held = Held {
            session: NEW.to_owned(),
            version: VERSION.to_owned(),
            process: "process-1".to_owned(),
        };
        let reach = Reach::new(serde_json::to_string(&held).unwrap());
        assert_eq!(control.busy(&reach), Some(Busy::Unheld), "{name}");
    }
}

/// A session on an account that pays by a key says in its first line where it has its key from. Where that is not the
/// variable that the launch set, its process is ended and the context hears of it. The person's own login is asked
/// nothing of the kind.
#[test]
fn a_session_that_pays_by_another_login_than_its_key_is_ended() {
    let init = |source: Option<&str>, session: &str| {
        json!({
            "type": "system", "subtype": "init", "session_id": session,
            "claude_code_version": VERSION, "apiKeySource": source,
        })
    };
    let started = |name: &str, login: Login, at_once: Option<Value>| {
        let scratch = Scratch::new(name);
        let spawn = Recorder::reporting(Some(VERSION));
        *spawn.at_once.lock().unwrap() = at_once;
        let logins: Arc<dyn Logins> = match login {
            Login::Profile => Arc::new(OwnLogin),
            Login::Key => Arc::new(ByKey {
                spawn: Arc::clone(&spawn),
                gives: Ok("sk-planted-5b1a"),
            }),
        };
        let hears = Arc::new(HearsOfLogins::default());
        let seams = (Arc::clone(&hears) as Arc<dyn Observing>, logins);
        let of_the_seam = Arc::clone(&spawn) as Arc<dyn Spawn>;
        let control = control_of(&scratch, of_the_seam, program(), &[], seams);
        let launched = control.launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere));
        (
            scratch,
            spawn,
            hears,
            launched.map_err(|error| error.to_string()),
        )
    };
    let is_ended = |spawn: &Recorder| spawn.seen().contains(&"end process-1".to_owned());

    let (_scratch, spawn, hears, launched) = started("control-source", Login::Key, None);
    launched.unwrap();
    spawn.write(&init(Some(API_KEY), NEW));
    // The line of another session says nothing of this one.
    spawn.write(&init(Some("none"), OLD));
    assert_eq!(*hears.0.lock().unwrap(), []);
    assert!(!is_ended(&spawn));

    for (at, source) in [
        Some("none"),
        Some("apiKeyHelper"),
        Some("/login managed key"),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        let (_scratch, spawn, hears, launched) =
            started(&format!("control-source-{at}"), Login::Key, None);
        launched.unwrap();
        spawn.write(&init(source, NEW));
        let told = (id(NEW), source.map(str::to_owned));
        assert_eq!(*hears.0.lock().unwrap(), [told], "{source:?}");
        let deadline = Deadline::after(Duration::from_secs(30));
        while !is_ended(&spawn) {
            assert!(!deadline.passed(), "{source:?}: the process runs on");
            thread::yield_now();
        }
    }

    // An end that fails is tried again with a later line of any kind, until one is done.
    let (_scratch, spawn, _, launched) = started("control-source-again", Login::Key, None);
    launched.unwrap();
    *spawn.end_fails.lock().unwrap() = 2;
    spawn.write(&init(Some("none"), NEW));
    let ends = || {
        spawn
            .seen()
            .iter()
            .filter(|one| *one == "end process-1")
            .count()
    };
    let line = json!({"type": "keep_alive", "session_id": NEW});
    let deadline = Deadline::after(Duration::from_secs(30));
    while ends() < 3 {
        assert!(!deadline.passed(), "{} ends were asked for", ends());
        spawn.write(&line);
        thread::yield_now();
    }
    for _ in 0..100 {
        spawn.write(&line);
    }
    assert_eq!(ends(), 3, "a session that ended is ended again");

    // Said before the process has a name here, it ends the launch, and no brief is sent.
    let early = Some(init(Some("none"), NEW));
    let (_scratch, spawn, hears, launched) = started("control-source-early", Login::Key, early);
    let why = launched.unwrap_err();
    assert!(why.ends_with(&AnotherLogin.to_string()), "{why}");
    assert_eq!(hears.0.lock().unwrap().len(), 1);
    assert_eq!(spawn.seen().last().unwrap(), "end process-1");
    assert!(!spawn.seen().iter().any(|seen| seen.starts_with("send ")));

    let (_scratch, spawn, hears, launched) = started("control-source-own", Login::Profile, None);
    launched.unwrap();
    spawn.write(&init(Some("none"), NEW));
    assert_eq!(*hears.0.lock().unwrap(), []);
    assert!(!is_ended(&spawn));
}

/// A launch makes the session's folder of Anthropic profiles before it asks the program anything,
/// holds the version of the program against the token, starts the process with the plan's flags,
/// and sends the brief as the first prompt under the id that Hive gave it.
#[test]
fn a_launch_makes_its_folder_first_and_sends_the_brief_under_its_id() {
    let scratch = Scratch::new("control-launch");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let launched = control
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .unwrap();
    assert_eq!(launched.harness_id, id(NEW));
    let seen = spawn.seen();
    assert_eq!(seen.len(), 3, "{seen:#?}");
    assert_eq!(
        seen[0], "version, folder made: true",
        "the folder of Anthropic profiles was not made, for its user alone and empty, before the program was asked: look at start in crates/hive-claude/src/launch/control.rs"
    );
    assert!(
        seen[1].starts_with("start -p ") && seen[1].contains(&format!("--session-id {NEW}")),
        "{}",
        seen[1]
    );
    assert!(seen[2].starts_with("send process-1 "), "{}", seen[2]);
    let brief = sent(&seen[2]);
    assert_eq!(
        (
            brief["type"].as_str(),
            brief["message"]["content"].as_str(),
            brief["uuid"].as_str()
        ),
        (Some("user"), Some("the brief"), Some(OLD)),
        "the brief is the first prompt, under the id that Hive gave it"
    );
    let held: Held = serde_json::from_str(launched.reach.as_str()).unwrap();
    assert_eq!(
        held,
        Held {
            session: NEW.into(),
            version: VERSION.into(),
            process: "process-1".into(),
        }
    );
}

/// The hooks that a launch gives its session: at each point where a rule can act, one command
/// that the harness waits for, which names the daemon's own program and home whatever the profile
/// names, in a file for its user alone that is there before the process starts, and is written
/// again at a resume. At a call and at a prompt the harness stops where that hook fails, since it would go
/// on otherwise with what nobody judged.
#[test]
fn a_launch_gives_its_session_a_hook_that_waits_at_each_point_of_a_rule() {
    let scratch = Scratch::new("control-rules");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    control
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .unwrap();
    let file = rules::file(&folder(&scratch.0.join("sessions"), &id(NEW)));
    let hook = hook(&scratch);
    let goes_on = json!([{ "hooks": [{
        "type": "command",
        "command": hook.binary,
        "args": ["hook", "claude-code", "--launched", "--home", hook.home],
        "timeout": 5,
    }] }]);
    let stops = json!([{ "hooks": [{
        "type": "command",
        "command": hook.binary,
        "args": ["hook", "claude-code", "--launched", "--home", hook.home],
        "timeout": 10,
        "onFailure": "block",
    }] }]);
    // At the point before the harness takes changed settings over, with no matcher, so that a skill comes by it too.
    let keeps = json!([{ "hooks": [{
        "type": "command",
        "command": hook.binary,
        "args": ["hook", "claude-code", "--launched", "--keep-settings", "--home", hook.home],
        "timeout": 10,
        "onFailure": "block",
    }] }]);
    let written: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    // The harness takes a settings file over that changed while the session runs, and this one ranks above those
    // that a session can write.
    assert_eq!(
        written,
        json!({ "disableAllHooks": false, "disableSkillShellExecution": true, "hooks": {
            "UserPromptSubmit": stops,
            "PreToolUse": stops,
            "PermissionRequest": goes_on,
            "PostToolUse": goes_on,
            "SubagentStart": goes_on,
            "SubagentStop": goes_on,
            "Stop": goes_on,
            "ConfigChange": keeps,
        } }),
        "look at settings in crates/hive-claude/src/launch/rules.rs"
    );
    let handler = &written["hooks"]["PreToolUse"][0]["hooks"][0];
    assert!(
        !hive_claude::setup::is_hive_handler(handler),
        "setup takes the hook of a launch for one of its own: look at hook_words in crates/hive-claude/src/setup/mod.rs"
    );
    assert!(
        only_its_user(file.parent().unwrap()).unwrap(),
        "the folder of the hooks is not for its user alone: look at write in crates/hive-claude/src/launch/rules.rs"
    );
    let seen = spawn.seen();
    assert!(
        seen[1].contains(&format!("--settings {}", file.display())),
        "{}",
        seen[1]
    );
    assert_eq!(
        *spawn.stated.lock().unwrap(),
        [
            (WATCHES.to_owned(), "0".to_owned()),
            (STATES.to_owned(), "1".to_owned()),
            ("HIVE_HARNESS_VERSION".to_owned(), VERSION.to_owned()),
            ("HIVE_LAUNCHED_SESSION".to_owned(), stated(&scratch, NEW)),
        ],
        "look at launched in crates/hive-claude/src/launch/env.rs"
    );
    // The hook of setup reads it, and stands down where the launch gave a hook and nowhere else.
    let said = Launched::read(&stated(&scratch, NEW)).expect("the hook of setup reads it");
    for point in HookPoint::READ {
        assert_eq!(
            said.gives(*point),
            written["hooks"].get(point.name()).is_some(),
            "{}: look at points in crates/hive-claude/src/launch/rules.rs",
            point.name()
        );
    }
}

/// Each release that a launch starts reads `onFailure`. One that does not would go on with a call whose hook
/// it cancelled, and no word of the file would say so.
#[test]
fn every_release_that_a_launch_starts_stops_where_a_hook_fails() {
    let from = HarnessVersion::from_reported(rules::STOPS_FROM).expect("a release");
    for (first, _) in hive_claude::versions::TESTED {
        let first = HarnessVersion::from_reported(first).expect("a release");
        assert!(
            first >= from,
            "{first} goes on with a call whose hook it cancelled: refuse its launch where a rule closes the call, \
             or test Hive with no release before {}",
            rules::STOPS_FROM
        );
    }
}

/// What a launch states to the hooks of the session `session`: its id, its own folder, and the
/// points at which it has a hook of the launch.
fn stated(scratch: &Scratch, session: &str) -> String {
    let own = folder(&scratch.0.join("sessions"), &id(session));
    let own = own.to_str().expect("the folder is a text");
    Launched::new(session, own, rules::points()).text()
}

/// The id that a session states to its hooks is the one that they then state: the old id of a
/// resume, and the new one of a fork.
#[test]
fn a_resume_and_a_fork_state_the_id_under_which_their_session_runs() {
    for (fork, under) in [(false, OLD), (true, NEW)] {
        let scratch = Scratch::new(if fork { "rules-fork" } else { "rules-resume" });
        let spawn = Recorder::reporting(Some(VERSION));
        let _ = control(&scratch, Arc::clone(&spawn));
        let mut declared = declaration();
        for capability in [Capability::Resume, Capability::Fork] {
            declared
                .capabilities
                .insert(capability, BTreeSet::from([AdapterLevel::Exec]));
        }
        let control = ClaudeControl::new(
            declared,
            Seams {
                spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
                logins: Arc::new(OwnLogin),
                definitions: Arc::new(NoRole),
                program: program(),
                sessions: scratch.0.join("sessions"),
                hook: hook(&scratch),
                managed: Vec::new(),
                observing: Arc::new(Standing),
            },
        );
        let mut launch = launch_in(&scratch);
        launch.harness_id = fork.then(|| id(NEW));
        let launched = control
            .carry(
                CarryOver::Resume {
                    launch,
                    from: id(OLD),
                    fork,
                },
                &token(VERSION),
                Arc::new(Nowhere),
            )
            .unwrap();
        assert_eq!(launched.harness_id, id(under));
        let said = spawn.stated.lock().unwrap().clone();
        assert!(
            said.contains(&("HIVE_LAUNCHED_SESSION".to_owned(), stated(&scratch, under))),
            "fork: {fork}, {said:?}"
        );
        assert!(rules::file(&folder(&scratch.0.join("sessions"), &id(under))).is_file());
    }
}

/// A settings file that keeps the hooks from running refuses the launch and is named: no hook
/// would report the session, and no rule would act in it.
#[test]
fn settings_that_turn_the_hooks_off_refuse_the_launch() {
    let refused = |settings: &Settings| {
        plan(
            &launch(None),
            &Start::New(id(NEW)),
            &Definition::default(),
            Login::Profile,
            settings,
            &program(),
            &sessions(),
        )
        .err()
    };
    let set = |key: &str, value: bool| serde_json::to_vec(&json!({ key: value })).unwrap();
    let own = || profile(set_up(&json!({})));
    for (off, at) in [(true, Some(Where::Profile)), (false, None)] {
        let settings = profile(set_up(&json!({ "disableAllHooks": off })));
        assert_eq!(refused(&settings), at.map(Refused::HooksOff));
    }
    for (at, settings) in [
        (
            Where::Project,
            Settings {
                project: Some(set("disableAllHooks", true)),
                ..own()
            },
        ),
        (
            Where::Local,
            Settings {
                local: Some(set("disableAllHooks", true)),
                ..own()
            },
        ),
        (
            Where::RootLocal,
            Settings {
                root_local: Some(set("disableAllHooks", true)),
                ..own()
            },
        ),
    ] {
        assert_eq!(refused(&settings), Some(Refused::HooksOff(at)));
        assert!(Refused::HooksOff(at).to_string().contains(&at.to_string()));
    }
    let managed = |bytes: Vec<u8>| Settings {
        managed: vec![b"{}".to_vec(), bytes],
        ..own()
    };
    assert_eq!(
        refused(&managed(set("disableAllHooks", true))),
        Some(Refused::Takes(Where::Managed, "disableAllHooks")),
        "the second of the files is looked at"
    );
    assert_eq!(refused(&managed(b"{,}".to_vec())), None);
    // Outside the managed settings the harness reads no such key.
    let project = Settings {
        project: Some(set("allowManagedHooksOnly", true)),
        ..own()
    };
    assert_eq!(refused(&project), None);
}

/// A settings file that sets what the launch states to its hooks refuses the launch.
#[test]
fn settings_that_state_a_launch_of_their_own_refuse_the_launch() {
    for name in ["HIVE_HARNESS_VERSION", "HIVE_LAUNCHED_SESSION"] {
        let refusal = plan(
            &launch(None),
            &Start::New(id(NEW)),
            &Definition::default(),
            Login::Profile,
            &profile(set_up(&json!({ "env": { name: "x" } }))),
            &program(),
            &sessions(),
        )
        .err();
        assert_eq!(refusal, Some(Refused::Overridden(Where::Profile, name)));
    }
}

/// A launch whose brief is empty sends no first prompt: the session waits for its first prompt,
/// and no empty user message reaches it.
#[test]
fn a_launch_with_an_empty_brief_sends_no_first_prompt() {
    let scratch = Scratch::new("control-no-brief");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let mut launch = launch_in(&scratch);
    launch.brief = String::new();
    control
        .launch(launch, &token(VERSION), Arc::new(Nowhere))
        .unwrap();
    let seen = spawn.seen();
    assert_eq!(seen.len(), 2, "{seen:#?}");
    assert!(seen[1].starts_with("start -p "), "{}", seen[1]);
    assert!(
        !seen.iter().any(|line| line.starts_with("send ")),
        "a launch with an empty brief sent a first prompt: look at first_prompt in crates/hive-claude/src/render/mod.rs: {seen:#?}"
    );
}

/// The sources of managed settings that a launch can see: the files of the administrator, and the two that the
/// user can write, and so a session.
const MANAGED: [Where; 3] = [Where::Managed, Where::Served, Where::OfUser];

/// What a launch with this text in this source of managed settings is refused for.
fn refused_under(at: Where, text: &str) -> Option<Refused> {
    let mut settings = profile(set_up(&json!({})));
    match at {
        Where::Managed => settings.managed = vec![text.into()],
        Where::Served => settings.served = Some(text.into()),
        Where::OfUser => settings.policy = Some(text.to_owned()),
        other => panic!("{other} is no source of managed settings"),
    }
    plan(
        &launch(None),
        &Start::New(id(NEW)),
        &Definition::default(),
        Login::Profile,
        &settings,
        &program(),
        &sessions(),
    )
    .err()
}

/// Managed settings rank above the file of a launch. A key by which they take back what that file or the
/// profile gives refuses the launch, in every source of them. The harness takes a value that it cannot read for
/// the restrictive one, but for `disableAllHooks`, which it drops.
#[test]
fn managed_settings_that_take_back_what_a_launch_gives_refuse_it() {
    let rows: [(&str, &[&str], &[&str]); 4] = [
        (
            "disableAllHooks",
            &["true"],
            &["false", "null", "\"true\"", "1", "[]"],
        ),
        (
            "allowManagedHooksOnly",
            &["true", "\"true\"", "1", "0", "\"yes\"", "\"\"", "[]", "{}"],
            &["false", "\"false\"", "null"],
        ),
        (
            "strictPluginOnlyCustomization",
            &[
                "true",
                "[\"hooks\"]",
                "[\"skills\", \"hooks\"]",
                "\"hooks\"",
                "\"false\"",
                "0",
                "{}",
            ],
            &[
                "false",
                "null",
                "[]",
                "[\"skills\", \"agents\", \"mcp\"]",
                "[\"another\", 1]",
            ],
        ),
        (
            "disableSkillShellExecution",
            &["false", "\"false\"", "\"true\"", "0", "[]"],
            &["true", "null"],
        ),
    ];
    for at in MANAGED {
        for (key, takes, leaves) in rows {
            for (values, said) in [(takes, Some(Refused::Takes(at, key))), (leaves, None)] {
                for value in values {
                    let text = format!("{{\"model\": \"x\", \"{key}\": {value}}}");
                    assert_eq!(refused_under(at, &text), said, "{at}: {text}");
                }
            }
        }
        for start in ["\u{feff}", "\n\t "] {
            let text = format!("{start}{{\"disableAllHooks\": true}}");
            let said = Some(Refused::Takes(at, "disableAllHooks"));
            assert_eq!(refused_under(at, &text), said, "{at}: {text}");
        }
        let twice = r#"{"disableAllHooks": false, "disableAllHooks": true}"#;
        assert_eq!(
            refused_under(at, twice),
            Some(Refused::Takes(at, "disableAllHooks")),
            "{at}: the last one counts, as in the parser of the harness"
        );
    }
    let named: Vec<&str> = TAKES.iter().map(|(key, _)| *key).collect();
    assert_eq!(named, rows.map(|(key, _, _)| key), "each key has its rows");
}

/// Each member of the file of a launch says something that managed settings can take back, so each has its key in
/// the table. The hooks of managed settings run beside those of the launch and take none away.
#[test]
fn no_managed_settings_take_back_a_member_of_the_file_of_a_launch() {
    let scratch = Scratch::new("rules-members");
    let own: Value = serde_json::from_str(&rules::settings(&hook(&scratch)).unwrap()).unwrap();
    for (key, value) in own.as_object().unwrap() {
        if key == "hooks" {
            continue;
        }
        let Value::Bool(says) = value else {
            panic!("say here what takes `{key}` of the file of a launch back");
        };
        let (key, _) = (TAKES.iter().find(|(known, _)| known == key))
            .unwrap_or_else(|| panic!("managed settings can take `{key}` back"));
        for at in MANAGED {
            let of = |says: bool| refused_under(at, &json!({ *key: says }).to_string());
            assert_eq!(of(!says), Some(Refused::Takes(at, key)), "{at}: {key}");
            assert_eq!(of(*says), None, "{at}: {key}");
        }
    }
}

/// A variable that takes the hooks of the launch away, or tells them of another session, refuses in every source
/// of managed settings. One of the model or the login refuses where the user can write, since a session that
/// left it there could send the next one elsewhere. An administrator may set it.
#[test]
fn managed_settings_that_set_a_variable_of_a_launch_refuse_it() {
    let of = |at, name: &str, value: &str| {
        refused_under(
            at,
            &json!({ "env": { "PATH_EXTRA": "x", name: value } }).to_string(),
        )
    };
    let unhooks = [
        "CLAUDE_CODE_SAFE_MODE",
        "CLAUDE_CODE_SIMPLE",
        "CLAUDE_CODE_PLUGIN_DIR_WATCH",
        "HIVE_HARNESS_VERSION",
        "HIVE_LAUNCHED_SESSION",
    ];
    assert_eq!(UNHOOKS, unhooks);
    for at in MANAGED {
        for name in UNHOOKS {
            let said = Some(Refused::Overridden(at, name));
            assert_eq!(of(at, name, "1"), said, "{at}");
            assert_eq!(of(at, &name.to_ascii_lowercase(), "1"), said, "{at}");
        }
        assert_eq!(of(at, WATCHES, "0"), None, "{at}: as a launch sets it");
        for (name, _) in OVERRIDES.iter().chain(LOGINS) {
            if !UNHOOKS.contains(name) {
                let said = (at != Where::Managed).then_some(Refused::Overridden(at, name));
                assert_eq!(of(at, name, "x"), said, "{at}");
            }
        }
    }
}

/// Of the managed settings that the user can write, one that does not read refuses the launch, since nobody can
/// say what it takes away. One with nothing in it does not. The harness itself does not start over a file of
/// the administrator that does not read, so such a one is passed over.
#[test]
fn managed_settings_of_the_user_that_do_not_read_refuse_the_launch() {
    for text in [
        "{,}",
        "[]",
        "null",
        "true",
        "{\"disableAllHooks\": true",
        "{}\0{}",
        "\u{feff}",
    ] {
        assert_eq!(refused_under(Where::Managed, text), None, "{text:?}");
        for at in [Where::Served, Where::OfUser] {
            let said = Some(Refused::Unread(at));
            assert_eq!(refused_under(at, text), said, "{at}: {text:?}");
        }
    }
    for at in MANAGED {
        for nothing in ["", " \r\n\t", "{}", r#"{"env": {"PATH_EXTRA": "x"}}"#] {
            assert_eq!(refused_under(at, nothing), None, "{at}: {nothing:?}");
        }
    }
}

/// A refusal for managed settings names the place and the key, and whom to ask: the administrator, the
/// organisation of the login, or the person, who learns that a session may have written it.
#[test]
fn a_refusal_for_managed_settings_says_where_to_look() {
    let registry = r"HKCU\SOFTWARE\Policies\ClaudeCode";
    for (at, words) in [
        (
            Where::Managed,
            &["managed settings of the machine", "administrator"][..],
        ),
        (
            Where::Served,
            &[
                "remote-settings.json",
                "server of the organisation",
                "a session among them",
            ],
        ),
        (
            Where::OfUser,
            &[registry, "`Settings`", "a session among them"],
        ),
    ] {
        let mut refusals: Vec<(Refused, &str)> = TAKES
            .iter()
            .map(|(key, _)| (Refused::Takes(at, key), *key))
            .collect();
        refusals.push((Refused::Overridden(at, UNHOOKS[0]), UNHOOKS[0]));
        if at != Where::Managed {
            refusals.push((Refused::Unread(at), "does not read as JSON"));
        }
        if at == Where::OfUser {
            let why = "the value is of another type";
            refusals.push((Refused::PolicyUnread(why.to_owned()), why));
        }
        for (refusal, names) in refusals {
            let text = refusal.to_string();
            for word in words.iter().chain([&names]) {
                assert!(text.contains(word), "it does not say {word}: {text}");
            }
        }
    }
}

/// Every way to start a session reads the managed settings that the user can write anew: a launch, a resume, a
/// fork and a fresh session from a handoff. One that refuses, and one of which nobody can say whether it is
/// there, asks the program nothing and starts nothing.
#[test]
fn each_start_of_a_session_reads_the_managed_settings_of_the_user() {
    let scratch = Scratch::new("control-policy");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let served = scratch.0.join("profile").join(SERVED);
    let tested = token(VERSION);
    let resume = |fork| {
        let launch = launch_in(&scratch);
        CarryOver::Resume {
            launch,
            from: id(OLD),
            fork,
        }
    };
    let fresh = || CarryOver::Fresh {
        launch: launch_in(&scratch),
        how: CarryHow::Handoff,
    };
    let starts: [(&str, &dyn Fn() -> Result<_, ControlError>); 4] = [
        ("launch", &|| {
            control.launch(launch_in(&scratch), &tested, Arc::new(Nowhere))
        }),
        ("resume", &|| {
            control.carry(resume(false), &tested, Arc::new(Nowhere))
        }),
        ("fork", &|| {
            control.carry(resume(true), &tested, Arc::new(Nowhere))
        }),
        ("fresh", &|| {
            control.carry(fresh(), &tested, Arc::new(Nowhere))
        }),
    ];
    for (how, start) in starts {
        for (policy, said) in [
            (
                Ok(r#"{"disableAllHooks": true}"#.to_owned()),
                Refused::Takes(Where::OfUser, "disableAllHooks"),
            ),
            (Ok("{,}".to_owned()), Refused::Unread(Where::OfUser)),
            (
                Err(std::io::ErrorKind::PermissionDenied),
                Refused::PolicyUnread(std::io::ErrorKind::PermissionDenied.to_string()),
            ),
        ] {
            *spawn.policy.lock().unwrap() = Some(policy);
            let before = spawn.seen().len();
            let refused = start().map(|_| ()).expect_err(how);
            assert_eq!(refused.to_string(), harness_says(&said), "{how}");
            assert_eq!(spawn.seen().len(), before, "{how}: the program was asked");
        }
        *spawn.policy.lock().unwrap() = Some(Ok("{}".to_owned()));
        for (text, said) in [
            (
                r#"{"allowManagedHooksOnly": true}"#,
                Refused::Takes(Where::Served, "allowManagedHooksOnly"),
            ),
            ("{,}", Refused::Unread(Where::Served)),
        ] {
            fs::write(&served, text).unwrap();
            let before = spawn.seen().len();
            let refused = start().map(|_| ()).expect_err(how);
            assert_eq!(refused.to_string(), harness_says(&said), "{how}");
            assert_eq!(spawn.seen().len(), before, "{how}: the program was asked");
        }
        fs::write(&served, "{}").unwrap();
        let before = spawn.seen().len();
        assert!(start().is_ok(), "{how}");
        assert!(spawn.seen().len() > before, "{how}");
    }
}

/// The copy of what a server manages is read from the profile. One that is there and cannot be opened refuses,
/// since nobody can say what it holds, and one that is not there says nothing.
#[test]
fn the_copy_of_a_servers_settings_is_read_from_the_profile() {
    let scratch = Scratch::new("served");
    let launch = launch_in(&scratch);
    let read = || settings(&launch.profile, &launch.workspace).map(|read| read.served);
    let at = launch.profile.join(SERVED);
    fs::create_dir_all(&launch.profile).unwrap();
    assert_eq!(read(), Ok(None));
    fs::write(&at, "{}").unwrap();
    assert_eq!(read(), Ok(Some(b"{}".to_vec())));
    fs::remove_file(&at).unwrap();
    fs::create_dir(&at).unwrap();
    assert_eq!(read(), Err(Refused::Unread(Where::Served)));
}

/// The words of a control that refuses for this reason.
fn harness_says(refused: &Refused) -> String {
    ControlError::Harness(Box::new(refused.clone())).to_string()
}

/// A program that reports another version than the token's, or none, starts no process of the
/// session, and a launch that the plan refuses asks the program nothing and makes no folder.
#[test]
fn a_launch_of_another_version_or_a_refused_plan_starts_nothing() {
    let scratch = Scratch::new("control-refused");
    let other = Recorder::reporting(Some("2.1.346"));
    let refused = control(&scratch, Arc::clone(&other))
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .unwrap_err();
    assert!(
        matches!(&refused, ControlError::Untested(untested) if untested.version.to_string() == "2.1.346"),
        "{refused:?}"
    );
    assert_eq!(other.seen(), ["version, folder made: true"]);

    let none = Recorder::reporting(None);
    let refused = control(&scratch, Arc::clone(&none))
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .unwrap_err();
    assert!(matches!(refused, ControlError::Harness(_)), "{refused:?}");
    assert_eq!(none.seen(), ["version, folder made: true"]);

    let helper = Scratch::new("control-helper");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&helper, Arc::clone(&spawn));
    fs::create_dir_all(helper.0.join("workspace").join(".claude")).unwrap();
    fs::write(
        helper.0.join("workspace").join(PROJECT),
        br#"{"apiKeyHelper":"/opt/tools/key"}"#,
    )
    .unwrap();
    let refused = control
        .launch(launch_in(&helper), &token(VERSION), Arc::new(Nowhere))
        .unwrap_err();
    assert!(
        refused.to_string().contains("apiKeyHelper"),
        "the refusal names what refused it: {refused}"
    );
    assert_eq!(spawn.seen(), Vec::<String>::new());
    assert!(
        !helper.0.join("sessions").exists(),
        "a refused plan makes no folder"
    );
}

/// The harness says of each command when it takes it up. Of a prompt that Hive gave, the brief among them,
/// the sink hears that it reached its session, once, also where the harness says so before the sending
/// returns. It hears nothing of a prompt that waits, of a command that the harness made by itself, and of a
/// prompt whose session was stopped.
#[test]
fn a_prompt_that_the_harness_takes_up_is_heard_of_once_and_no_other_command_is() {
    let scratch = Scratch::new("control-reached");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let sink = Arc::new(Kept::default());
    let heard = {
        let sink = Arc::clone(&sink);
        move || -> Vec<String> {
            let taken = std::mem::take(&mut *sink.0.lock().unwrap());
            (taken.into_iter().flat_map(|observed| observed.events))
                .filter_map(|event| match &event.data {
                    Data::SessionPromptReached(reached) => Some(reached.harness_id.to_string()),
                    _ => None,
                })
                .collect()
        }
    };
    let says = |state: &str, id: &str| {
        spawn.write(&json!({ "type": "command_lifecycle", "command_uuid": id, "state": state }));
    };
    let into: Arc<dyn Sink> = Arc::clone(&sink) as Arc<dyn Sink>;
    let reach = control
        .launch(launch_in(&scratch), &tested, into)
        .unwrap()
        .reach;
    says("queued", OLD);
    assert_eq!(heard(), Vec::<String>::new(), "the brief waits");
    says("started", OLD);
    assert_eq!(heard(), [OLD], "the brief");
    says("started", OLD);
    says("completed", OLD);
    says("started", "made-by-the-harness");
    assert_eq!(heard(), Vec::<String>::new(), "again, and another's");

    let prompt = |prompt: &str| Steer::Prompt {
        text: "Go on.".into(),
        prompt: id(prompt),
    };
    let begins =
        json!({ "type": "command_lifecycle", "command_uuid": "prompt-2", "state": "started" });
    *spawn.refusing.lock().unwrap() = Some((None, Some(begins)));
    control.steer(&reach, prompt("prompt-2"), &tested).unwrap();
    assert_eq!(heard(), ["prompt-2"], "while it is sent");

    control.steer(&reach, prompt("prompt-3"), &tested).unwrap();
    control.steer(&reach, prompt("prompt-4"), &tested).unwrap();
    says("started", "prompt-4");
    assert_eq!(heard(), ["prompt-4"], "each by its own id");
    says("started", "made-by-the-harness");
    assert_eq!(heard(), Vec::<String>::new(), "another's, while one waits");
    control.stop(&reach, &tested).unwrap();
    says("started", "prompt-3");
    assert_eq!(heard(), Vec::<String>::new(), "its session was stopped");
}

/// What the stream of a session says of its rest, as the control has it: of a session that it launched or took up, once
/// the reading came to the end that the stream had then, and of no other. A prompt on its way holds it, and one that
/// did not reach it does not.
#[test]
fn a_session_rests_by_the_stream_that_the_control_reads() {
    let scratch = Scratch::new("control-rest");
    let spawn = Recorder::reporting(Some(SAYS[0]));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(SAYS[0]);
    let nowhere = || Arc::new(Nowhere) as Arc<dyn Sink>;
    let reach = (control
        .launch(launch_in(&scratch), &tested, nowhere())
        .unwrap())
    .reach;
    let system = |subtype: &str, more: Value| {
        let mut line = json!({ "type": "system", "subtype": subtype });
        for (key, value) in more.as_object().unwrap() {
            line[key] = value.clone();
        }
        line
    };
    let taken = |prompt: &str| json!({ "type": "command_lifecycle", "command_uuid": prompt, "state": "started" });
    let state = |state: &str| system("session_state_changed", json!({ "state": state }));
    let hook = |subtype: &str| system(subtype, json!({ "hook_id": "h1", "hook_event": "Stop" }));
    let ends = |code: i64| {
        let mut line = hook("hook_response");
        line["exit_code"] = json!(code);
        line
    };
    let begins = init(&scratch.0.join("workspace"), SAYS[0]);
    let rests = || {
        [
            begins.clone(),
            taken(OLD),
            hook("hook_started"),
            ends(0),
            state("idle"),
        ]
    };
    assert_eq!(
        control.busy(&reach),
        Some(Busy::Version(None)),
        "it wrote nothing yet"
    );
    spawn.write(&begins);
    assert_eq!(control.busy(&reach), Some(Busy::Prompted), "its brief");
    rests().iter().for_each(|line| spawn.write(line));
    assert_eq!(control.busy(&reach), None);

    let prompt = |prompt: &str| Steer::Prompt {
        text: "Go on.".into(),
        prompt: id(prompt),
    };
    control.steer(&reach, prompt(NEW), &tested).unwrap();
    assert_eq!(control.busy(&reach), Some(Busy::Prompted));
    spawn.write(&taken(NEW));
    spawn.write(&state("idle"));
    assert_eq!(control.busy(&reach), None);
    *spawn.refusing.lock().unwrap() = Some((Some(std::io::ErrorKind::BrokenPipe), None));
    assert!(control.steer(&reach, prompt("prompt-3"), &tested).is_err());
    assert_eq!(control.busy(&reach), None, "it did not reach the session");
    *spawn.refusing.lock().unwrap() = Some((Some(std::io::ErrorKind::TimedOut), None));
    assert!(control.steer(&reach, prompt("prompt-4"), &tested).is_err());
    assert_eq!(
        control.busy(&reach),
        Some(Busy::Prompted),
        "nobody knows whether it did"
    );
    control.lets_go(&reach, &id("prompt-4"));
    assert_eq!(control.busy(&reach), None, "Hive gives it no more");
    // No line names a prompt without an id.
    *spawn.refusing.lock().unwrap() = None;
    let unnamed = Steer::FollowUp("Go on.".into());
    control.steer(&reach, unnamed, &tested).unwrap();
    assert_eq!(control.busy(&reach), Some(Busy::Works));
    spawn.write(&state("idle"));
    assert_eq!(control.busy(&reach), None);
    // The program was renewed since the launch asked it for its version.
    spawn.write(&init(&scratch.0.join("workspace"), VERSION));
    let renewed = HarnessVersion::from_reported(VERSION).unwrap();
    assert_eq!(control.busy(&reach), Some(Busy::Version(Some(renewed))));

    // A control made again after a restart reads the stream from its first line, and says nothing before its end.
    let again = crate::control(&scratch, Arc::clone(&spawn));
    assert_eq!(
        again.busy(&reach),
        Some(Busy::Unheld),
        "it did not take it up"
    );
    let lines: Vec<String> = rests().iter().map(Value::to_string).collect();
    let length = |lines: &[String]| lines.iter().map(|line| line.len() as u64 + 1).sum::<u64>();
    spawn.written.store(length(&lines), Ordering::SeqCst);
    again.reattach(&reach, nowhere()).unwrap();
    let reader = spawn.latest();
    for (nth, line) in lines.iter().enumerate() {
        assert_eq!(again.busy(&reach), Some(Busy::Behind), "{nth}");
        reader.line(length(&lines[..nth]), line.as_bytes());
    }
    assert_eq!(again.busy(&reach), None);
    // One that was made while another reader had the session forgets nothing of the one that has it now.
    again.reattach(&reach, nowhere()).unwrap();
    reader.left();
    assert_eq!(again.busy(&reach), Some(Busy::Behind));
    spawn.latest().left();
    assert_eq!(
        again.busy(&reach),
        Some(Busy::Unheld),
        "nobody reads its stream any more"
    );
    control.stop(&reach, &tested).unwrap();
    assert_eq!(control.busy(&reach), Some(Busy::Unheld), "it was stopped");

    // A hook that may wake the agent is over. By the clock of the control that holds the session for a while, both where
    // it reads the line as it comes and where it reads the stream again, and without a clock for good.
    let clock = Arc::new(SimulatedClock::new(
        Timestamp::from_unix_millis(1_790_000_000_000).unwrap(),
    ));
    let passes = |millis| clock.advance(hive_core::time::Duration::from_millis(millis).unwrap());
    let mut wakes = rests().to_vec();
    wakes[3] = ends(2);
    let lines: Vec<String> = wakes.iter().map(Value::to_string).collect();
    spawn.written.store(length(&lines), Ordering::SeqCst);
    for has_clock in [true, false] {
        let mut control = crate::control(&scratch, Arc::clone(&spawn));
        if has_clock {
            control = control.with_clock(Arc::clone(&clock) as Arc<dyn Clock>);
        }
        control.reattach(&reach, nowhere()).unwrap();
        for (nth, line) in lines.iter().enumerate() {
            let reader = spawn.latest();
            reader.line(length(&lines[..nth]), line.as_bytes());
        }
        assert_eq!(control.busy(&reach), Some(Busy::Woken));
        passes(WAKES_WITHIN - 1);
        assert_eq!(control.busy(&reach), Some(Busy::Woken));
        passes(1);
        let woken = (!has_clock).then_some(Busy::Woken);
        assert_eq!(control.busy(&reach), woken, "a clock: {has_clock}");
    }
}

/// A follow-up is a prompt, a prompt under an id carries its id, and an interrupt is a control
/// request: each one line. A steer of another version than the session's, one whose capability is
/// not declared, one that waits for the fourth part, and one of a reach that does not read send
/// nothing.
#[test]
fn a_steer_sends_one_line_and_a_prompt_carries_its_id() {
    let scratch = Scratch::new("control-steer");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let reach = control
        .launch(launch_in(&scratch), &tested, Arc::new(Nowhere))
        .unwrap()
        .reach;
    let before = spawn.seen().len();
    control
        .steer(&reach, Steer::FollowUp("Add the tests.".into()), &tested)
        .unwrap();
    control
        .steer(
            &reach,
            Steer::Prompt {
                text: "Go on.".into(),
                prompt: id(NEW),
            },
            &tested,
        )
        .unwrap();
    control.steer(&reach, Steer::Interrupt, &tested).unwrap();
    let lines: Vec<Value> = spawn.seen()[before..]
        .iter()
        .map(|seen| sent(seen))
        .collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["message"]["content"], "Add the tests.");
    assert_eq!(lines[0].get("uuid"), None);
    assert_eq!(
        (
            lines[1]["message"]["content"].as_str(),
            lines[1]["uuid"].as_str()
        ),
        (Some("Go on."), Some(NEW)),
        "a prompt under an id is sent with its id: look at steer in crates/hive-claude/src/launch/control.rs"
    );
    let interrupt = lines[2]["request_id"].as_str().unwrap_or_default();
    assert_eq!(
        (
            lines[2]["type"].as_str(),
            lines[2]["request"]["subtype"].as_str(),
            interrupt.starts_with("hive-") && interrupt.ends_with("-1")
        ),
        (Some("control_request"), Some("interrupt"), true),
        "{interrupt}"
    );
    let again = crate::control(&scratch, Arc::clone(&spawn));
    again.steer(&reach, Steer::Interrupt, &tested).unwrap();
    let seen = spawn.seen();
    let other = sent(seen.last().expect("a line was sent"));
    assert_ne!(
        other["request_id"].as_str(),
        Some(interrupt),
        "a control made again, as after a restart, repeats the id of a request: look at request in crates/hive-claude/src/launch/control.rs"
    );

    let sent_before = spawn.seen().len();
    let question = Steer::AnswerQuestion {
        question: id(OLD),
        text: "Yes.".into(),
    };
    assert!(matches!(
        control.steer(&reach, question, &tested),
        Err(ControlError::Cannot)
    ));
    let other = token("2.1.346");
    assert!(matches!(
        control.steer(&reach, Steer::Interrupt, &other),
        Err(ControlError::Untested(_))
    ));
    assert!(matches!(
        control.steer(&Reach::new("no reach".into()), Steer::Interrupt, &tested),
        Err(ControlError::Gone)
    ));
    assert_eq!(
        spawn.seen().len(),
        sent_before,
        "a refused steer sent nothing"
    );

    // A prompt under an id needs what a follow-up needs (#475): where the declaration does not
    // name it, it is refused and sends nothing.
    let plain = ClaudeControl::new(
        declaration(),
        Seams {
            spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
            logins: Arc::new(OwnLogin),
            definitions: Arc::new(NoRole),
            program: program(),
            sessions: scratch.0.join("sessions"),
            hook: hook(&scratch),
            managed: Vec::new(),
            observing: Arc::new(Standing),
        },
    );
    let prompt = Steer::Prompt {
        text: "Go on.".into(),
        prompt: id(NEW),
    };
    assert!(matches!(
        plain.steer(&reach, prompt, &tested),
        Err(ControlError::Cannot)
    ));
    assert_eq!(spawn.seen().len(), sent_before);
}

/// A stop ends the process of the session, and a reattach takes it up again from the start of its
/// stream.
#[test]
fn a_stop_ends_the_process_and_a_reattach_takes_it_up() {
    let scratch = Scratch::new("control-stop");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let reach = control
        .launch(launch_in(&scratch), &tested, Arc::new(Nowhere))
        .unwrap()
        .reach;
    control.reattach(&reach, Arc::new(Nowhere)).unwrap();
    control.stop(&reach, &tested).unwrap();
    let seen = spawn.seen();
    assert_eq!(
        seen[seen.len() - 2..],
        ["attach process-1 0", "end process-1"]
    );
}

/// A reattach is `Gone` only where the spawn says that the process no longer runs. A process that
/// was not reached, as one that did not answer, may still run: that is the harness's error, so
/// that the daemon keeps the session and asks again, and does not take it for gone.
#[test]
fn a_reattach_is_gone_only_where_the_process_no_longer_runs() {
    let scratch = Scratch::new("control-reattach-gone");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let reach = control
        .launch(launch_in(&scratch), &tested, Arc::new(Nowhere))
        .unwrap()
        .reach;
    for kind in [
        std::io::ErrorKind::NotConnected,
        std::io::ErrorKind::TimedOut,
        std::io::ErrorKind::ConnectionAborted,
        std::io::ErrorKind::ConnectionReset,
        std::io::ErrorKind::Other,
    ] {
        *spawn.attach_fails.lock().unwrap() = Some(kind);
        let refused = control
            .reattach(&reach, Arc::new(Nowhere))
            .expect_err("an attach that fails is no reattach");
        if kind == std::io::ErrorKind::NotConnected {
            assert!(
                matches!(refused, ControlError::Gone),
                "a process that no longer runs is not gone: {refused:?}"
            );
        } else {
            assert!(
                matches!(refused, ControlError::Harness(_)),
                "a process not reached ({kind:?}) is taken for gone: look at attached in crates/hive-claude/src/launch/control.rs"
            );
        }
    }
}

/// A resume goes on under the id of the session resumed, a fork under the new id, and a fresh
/// session from a handoff under its own.
#[test]
fn a_carry_over_resumes_forks_or_starts_fresh() {
    let scratch = Scratch::new("control-carry");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let mut cases = Vec::new();
    for (fork, how) in [
        (Some(false), None),
        (Some(true), None),
        (None, Some(CarryHow::Handoff)),
    ] {
        let launch = launch_in(&scratch);
        let carry = match (fork, how) {
            (Some(fork), _) => CarryOver::Resume {
                launch,
                from: id(OLD),
                fork,
            },
            (None, Some(how)) => CarryOver::Fresh { launch, how },
            _ => unreachable!(),
        };
        let launched = control.carry(carry, &tested, Arc::new(Nowhere)).unwrap();
        let start = spawn
            .seen()
            .into_iter()
            .rev()
            .find(|seen| seen.starts_with("start "))
            .unwrap();
        let words: Vec<String> = start.split(' ').map(str::to_owned).collect();
        cases.push((
            launched.harness_id.reported().into_owned(),
            values(&words, "--resume").join(","),
            values(&words, "--session-id").join(","),
            words.iter().any(|word| word == "--fork-session"),
        ));
    }
    assert_eq!(
        cases,
        [
            (OLD.to_owned(), OLD.to_owned(), String::new(), false),
            (NEW.to_owned(), OLD.to_owned(), NEW.to_owned(), true),
            (NEW.to_owned(), String::new(), NEW.to_owned(), false),
        ]
    );
}

/// The process of a launch that names a cap is started with it in every way that a session starts: none runs
/// without the cap that its launch names.
#[test]
fn no_session_whose_launch_names_a_cap_starts_without_it() {
    let scratch = Scratch::new("control-cap");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let tested = token(VERSION);
    let capped = || {
        let mut launch = launch_in(&scratch);
        launch.cap = Some(Money::from_micros(2_500_000).unwrap());
        launch
    };
    let resumes = |fork| CarryOver::Resume {
        launch: capped(),
        from: id(OLD),
        fork,
    };
    let fresh = CarryOver::Fresh {
        launch: capped(),
        how: CarryHow::Handoff,
    };
    control
        .launch(capped(), &tested, Arc::new(Nowhere))
        .unwrap();
    for carry in [resumes(false), resumes(true), fresh] {
        control.carry(carry, &tested, Arc::new(Nowhere)).unwrap();
    }
    let seen = spawn.seen();
    let starts: Vec<&String> = (seen.iter())
        .filter(|seen| seen.starts_with("start "))
        .collect();
    assert_eq!(starts.len(), 4, "{seen:#?}");
    for start in starts {
        let words: Vec<String> = start.split(' ').map(str::to_owned).collect();
        assert_eq!(values(&words, "--max-budget-usd"), ["2.500000"], "{start}");
    }
}

/// A brief that does not reach the process ends the process, and the launch fails.
#[test]
fn a_brief_that_does_not_reach_the_process_ends_it() {
    let scratch = Scratch::new("control-deaf");
    let spawn = Recorder::deaf(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let failed = control
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .is_err();
    let seen = spawn.seen();
    assert_eq!(
        (failed, seen.last().and_then(|last| last.split(' ').next())),
        (true, Some("end")),
        "a launch whose brief did not reach the process left the process: look at start in crates/hive-claude/src/launch/control.rs: {seen:?}"
    );
}

/// The control reads the local settings at the root of the workspace's repository, the main
/// checkout's where the workspace is a worktree, beside the one under the workspace, so a helper
/// there refuses the launch; a folder below the root of a checkout reads the root's file, and a
/// folder outside a repository reads none.
#[test]
fn the_control_reads_the_local_settings_at_the_root_of_the_repository() {
    let scratch = Scratch::new("control-root");
    let main = scratch.0.join("main");
    let worktree = scratch.0.join("worktree");
    let below = main.join("below");
    fs::create_dir_all(main.join(".git").join("worktrees").join("w")).unwrap();
    fs::create_dir_all(main.join(".claude")).unwrap();
    fs::create_dir_all(&worktree).unwrap();
    fs::create_dir_all(&below).unwrap();
    fs::write(
        main.join(".git")
            .join("worktrees")
            .join("w")
            .join("commondir"),
        "../..\n",
    )
    .unwrap();
    fs::write(
        worktree.join(".git"),
        format!(
            "gitdir: {}\n",
            main.join(".git").join("worktrees").join("w").display()
        ),
    )
    .unwrap();
    fs::write(main.join(LOCAL), br#"{"apiKeyHelper":"/opt/tools/key"}"#).unwrap();
    let main = fs::canonicalize(&main).unwrap();
    assert_eq!(
        repository_root(&worktree)
            .unwrap()
            .map(|root| fs::canonicalize(root).unwrap()),
        Some(main.clone())
    );
    assert_eq!(
        repository_root(&below).unwrap(),
        Some(scratch.0.join("main"))
    );
    for workspace in [&worktree, &below] {
        let read = settings(&scratch.0.join("no profile"), workspace).unwrap();
        assert!(read.root_local.is_some(), "{}", workspace.display());
        assert_eq!(read.local, None);
    }
    let outside = scratch.0.join("outside");
    fs::create_dir_all(&outside).unwrap();
    assert_eq!(settings(&outside, &outside).unwrap().root_local, None);

    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let mut launch = launch_in(&scratch);
    launch.workspace = worktree;
    let refused = control
        .launch(launch, &token(VERSION), Arc::new(Nowhere))
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("root of the workspace's repository"),
        "{refused}"
    );
    assert_eq!(spawn.seen(), Vec::<String>::new());

    // A `.git` file whose folder of git has no `commondir`, as in a submodule: the root is the
    // folder that holds the file, and its local settings refuse a launch from a folder below it.
    let module = scratch.0.join("module");
    let module_git = scratch.0.join("module-git");
    fs::create_dir_all(module.join(".claude")).unwrap();
    fs::create_dir_all(module.join("below")).unwrap();
    fs::create_dir_all(&module_git).unwrap();
    fs::write(
        module.join(".git"),
        format!("gitdir: {}\n", module_git.display()),
    )
    .unwrap();
    fs::write(module.join(LOCAL), br#"{"apiKeyHelper":"/opt/tools/key"}"#).unwrap();
    assert_eq!(
        repository_root(&module.join("below")).unwrap(),
        Some(module.clone()),
        "a .git file without commondir gives no root: look at repository_root in crates/hive-claude/src/launch/root.rs"
    );
    let mut launch = launch_in(&scratch);
    launch.workspace = module.join("below");
    let refused = control
        .launch(launch, &token(VERSION), Arc::new(Nowhere))
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("root of the workspace's repository"),
        "{refused}"
    );
    assert_eq!(spawn.seen(), Vec::<String>::new());

    // A `.git` file that does not read leaves the root unknown, and so does the `commondir` to which one
    // leads. The refusal names these two, and not the settings, which nobody has asked for.
    let no_text = [0xff_u8, 0xfe, 0x00];
    let (unread, linked) = (scratch.0.join("unread"), scratch.0.join("linked"));
    for made in [&unread, &linked] {
        fs::create_dir_all(made.join("below")).unwrap();
    }
    fs::write(unread.join(".git"), no_text).unwrap();
    fs::write(linked.join(".git"), "gitdir: own\n").unwrap();
    fs::create_dir_all(linked.join("own")).unwrap();
    fs::write(linked.join("own").join("commondir"), no_text).unwrap();
    for top in [unread, linked] {
        let refused = settings(&outside, &top.join("below")).unwrap_err();
        assert_eq!(
            refused,
            Refused::UnreadGit,
            "{top:?}: a file of git does not read: look at settings in crates/hive-claude/src/launch/control.rs"
        );
        let said = refused.to_string();
        assert!(
            said.contains("`.git`") && said.contains("`commondir`"),
            "{said}"
        );
        assert!(!said.contains(LOCAL), "{said}");
    }

    // A `.git` file that leads to a device leaves the root unknown too, and says so. A repository on
    // another machine is refused alike, which the tests of `launch::root` hold with no disk.
    let away = scratch.0.join("away");
    fs::create_dir_all(away.join("below")).unwrap();
    let device = match System::here() {
        System::Windows => "NUL",
        System::MacOs => "/dev/fd/0",
        System::Linux => "/proc/self",
    };
    fs::write(away.join(".git"), format!("gitdir: {device}\n")).unwrap();
    let refused = settings(&outside, &away.join("below")).unwrap_err();
    assert_eq!(
        refused,
        Refused::Elsewhere,
        "a .git file that leads to a device lets the launch through: look at settings in crates/hive-claude/src/launch/control.rs"
    );
    // The folder may also be one that the person may not look at, so the words name that and what helps.
    let said = refused.to_string();
    for words in [
        "another machine",
        "you may not look at",
        "the right to look at",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }

    // So does a workspace whose own path can be read in more than one way.
    let unsure = match System::here() {
        System::Windows => {
            let below = format!(r"\\?\{}\foo \shop", scratch.0.display());
            fs::create_dir_all(Path::new(&below).join(".git")).unwrap();
            Some(scratch.0.join(r"foo \shop"))
        }
        System::Linux => Some(PathBuf::from("/proc/sys")),
        System::MacOs => None,
    };
    if let Some(unsure) = unsure {
        assert!(
            matches!(settings(&outside, &unsure), Err(Refused::Unsure)),
            "{unsure:?} lets the launch through: look at settings in crates/hive-claude/src/launch/control.rs"
        );
    }
}

/// The settings of a workspace whose `.claude` is a link to a folder of this node are those that the
/// folder holds. A file that leads to a device refuses the launch, and so does one that leads to another
/// machine, which the tests of `launch::root` hold with no disk.
#[test]
fn the_settings_behind_a_link_are_read_where_they_lie_on_this_node() {
    let look = "look at settings in crates/hive-claude/src/launch/control.rs";
    let scratch = Scratch::new("settings-link");
    let (kept, workspace) = (scratch.0.join("kept"), scratch.0.join("shop"));
    for made in [&kept, &workspace] {
        fs::create_dir_all(made).unwrap();
    }
    fs::write(kept.join("settings.json"), b"{}").unwrap();
    let link = workspace.join(".claude");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&kept, &link).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/D", "/C", "mklink", "/J"])
            .args([&link, &kept])
            .output()
            .unwrap();
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
    let nowhere = scratch.0.join("no profile");
    let read = settings(&nowhere, &workspace).unwrap();
    assert_eq!(read.project.as_deref(), Some(&b"{}"[..]), "{look}");
    assert_eq!(read.local, None, "{look}");

    #[cfg(unix)]
    {
        let device = match System::here() {
            System::Linux => "/proc/self/status",
            _ => "/dev/fd/0",
        };
        std::os::unix::fs::symlink(device, kept.join("settings.local.json")).unwrap();
        let refused = settings(&nowhere, &workspace).unwrap_err();
        assert_eq!(refused, Refused::Away(Where::Local), "{look}");
        assert!(refused.to_string().contains(LOCAL), "{refused}");

        // For a workspace below, the same file is the one at the root of the repository.
        fs::create_dir_all(workspace.join(".git")).unwrap();
        let below = workspace.join("below");
        fs::create_dir_all(&below).unwrap();
        let refused = settings(&nowhere, &below).unwrap_err();
        assert_eq!(refused, Refused::Away(Where::RootLocal), "{look}");

        // The project's own file is judged alike.
        fs::remove_file(kept.join("settings.json")).unwrap();
        std::os::unix::fs::symlink(device, kept.join("settings.json")).unwrap();
        let refused = settings(&nowhere, &workspace).unwrap_err();
        assert_eq!(refused, Refused::Away(Where::Project), "{look}");
        assert!(refused.to_string().contains(PROJECT), "{refused}");
    }
}

/// A seam over the fake harness of the test kit, installed in a folder and speaking the dialect of
/// Claude Code: each process of a session is the kit's program, started with the plan's flags,
/// environment and folder, and with a home of the kit of its own. Each line that the process
/// writes on its standard output goes to the lines of its launch and to the test.
struct KitSpawn {
    /// The folder of the installed fake harness.
    home: PathBuf,
    /// The processes that it started, by what it gave for each.
    processes: Mutex<BTreeMap<String, KitProcess>>,
    /// The count of the processes that it started, which names the next one.
    count: AtomicU64,
    /// Where the test hears each line that a process wrote, as JSON.
    heard: Mutex<Sender<Value>>,
    /// The exit codes of the processes that it ended.
    ended: Mutex<Vec<Option<i32>>>,
    /// The lines that it sent, in their order.
    sent: Mutex<Vec<String>>,
}

/// The bound of each wait of the test over the fake harness: a line of the session, and the end of
/// its process.
const KIT_WAIT: Duration = Duration::from_secs(60);

/// Whether a line of the session says what goes on in it alone: its state, its hooks, its background or a prompt that
/// it takes up.
fn says_what_goes_on(line: &Value) -> bool {
    let named = [&line["subtype"], &line["type"]].map(|name| name.as_str().unwrap_or_default());
    named[0].starts_with("hook_")
        || ["session_state_changed", "background_tasks_changed"].contains(&named[0])
        || named[1] == "command_lifecycle"
}

/// Waits for `child` to end within [`KIT_WAIT`], looking again after each short pause, and kills
/// one that has not ended by then.
fn ended_within(child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
    let deadline = Deadline::after(KIT_WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if deadline.passed() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("the kit's program did not end within {KIT_WAIT:?} of its stop"),
            ));
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

impl Drop for KitSpawn {
    /// Ends every process that it started and did not end, as a test that fails leaves them.
    fn drop(&mut self) {
        let processes = std::mem::take(
            self.processes
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for (_, mut kit) in processes {
            let _ = kit.child.kill();
            let _ = kit.child.wait();
            if let Some(reader) = kit.reader.take() {
                let _ = reader.join();
            }
        }
    }
}

/// One process of the kit's program that [`KitSpawn`] started.
struct KitProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    /// Reads its standard output to its end.
    reader: Option<JoinHandle<()>>,
}

impl KitSpawn {
    /// A seam over the harness installed in `home`, and what the test hears of it.
    fn new(home: PathBuf) -> (Arc<Self>, Receiver<Value>) {
        let (heard, hears) = mpsc::channel();
        let spawn = Arc::new(Self {
            home,
            processes: Mutex::default(),
            count: AtomicU64::new(0),
            heard: Mutex::new(heard),
            ended: Mutex::default(),
            sent: Mutex::default(),
        });
        (spawn, hears)
    }

    /// The program, with the environment of the plan, the home and the dialect of the kit, and
    /// none of the kit's variables that the test inherited.
    fn command(&self, program: &Path, env: &EnvPlan) -> Command {
        let mut command = Command::new(program);
        for name in VARIABLES {
            command.env_remove(name);
        }
        env.apply(&mut command);
        command.env(HOME, &self.home).env(DIALECT, HARNESS);
        command
    }
}

impl Spawn for KitSpawn {
    fn version(&self, program: &Path, env: &EnvPlan) -> std::io::Result<Option<String>> {
        let output = self
            .command(program, env)
            .arg("--version")
            .stdin(Stdio::null())
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        // The word of the answer that reads as a version, wherever the program puts its name.
        Ok(text
            .split_whitespace()
            .find(|word| word.starts_with(|first: char| first.is_ascii_digit()))
            .map(str::to_owned))
    }

    fn start(&self, plan: &SpawnPlan, lines: Arc<dyn Lines>) -> std::io::Result<String> {
        let mut child = self
            .command(&plan.program, &plan.env)
            .args(&plan.args)
            .current_dir(&plan.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let stdin = child.stdin.take();
        let output = child.stdout.take().map(BufReader::new);
        let heard = self.heard.lock().unwrap().clone();
        let reader = thread::spawn(move || {
            let Some(mut output) = output else {
                return;
            };
            let mut at = 0_u64;
            let mut line = Vec::new();
            while output
                .read_until(b'\n', &mut line)
                .is_ok_and(|read| read > 0)
            {
                let text = line.trim_ascii_end();
                lines.line(at, text);
                if let Ok(value) = serde_json::from_slice(text) {
                    let _ = heard.send(value);
                }
                at += line.len() as u64;
                line.clear();
            }
        });
        let process = format!("kit-{}", self.count.fetch_add(1, Ordering::Relaxed) + 1);
        self.processes.lock().unwrap().insert(
            process.clone(),
            KitProcess {
                child,
                stdin,
                reader: Some(reader),
            },
        );
        Ok(process)
    }

    fn send(&self, process: &str, line: &str) -> std::io::Result<()> {
        let mut processes = self.processes.lock().unwrap();
        let stdin = processes
            .get_mut(process)
            .and_then(|kit| kit.stdin.as_mut())
            .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
        stdin.write_all(format!("{line}\n").as_bytes())?;
        stdin.flush()?;
        self.sent.lock().unwrap().push(line.to_owned());
        Ok(())
    }

    fn end(&self, process: &str) -> std::io::Result<()> {
        let Some(mut kit) = self.processes.lock().unwrap().remove(process) else {
            return Err(std::io::ErrorKind::NotFound.into());
        };
        if let Some(mut stdin) = kit.stdin.take() {
            // The kit's own stop, which the dialect of Claude Code takes; a process that ended
            // already takes nothing.
            let _ = stdin.write_all(b"{\"stop\":true}\n");
        }
        let status = ended_within(&mut kit.child)?;
        if let Some(reader) = kit.reader.take() {
            let _ = reader.join();
        }
        self.ended.lock().unwrap().push(status.code());
        Ok(())
    }

    fn attach(&self, _process: &str, _from: u64, _lines: Arc<dyn Lines>) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

/// A launch over the fake harness of the test kit, which speaks the stream of Claude Code: the
/// program reports the version of the token, takes the plan's flags, takes the brief as the
/// prompt that its session waits for, and answers the interrupt that a steer sends under the id
/// of its request; a stop ends it with the code of its script.
#[test]
fn a_launch_over_the_fake_harness_sends_the_brief_and_its_interrupt_is_answered() {
    let scratch = Scratch::new("control-kit");
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = Folder::with_dialect(scratch.0.join("kit"), kit.clone(), HARNESS)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let installed = folder.installed();
    installed.install(Some(VERSION)).unwrap();
    let steps = [
        Step::Start { resumed_from: None },
        Step::Await(Awaited::FollowUp),
        Step::Await(Awaited::Interrupt),
        Step::End { exit: 0 },
    ];
    installed
        .put(&Script {
            script: SCRIPT,
            harness: HARNESS.into(),
            version: Some(VERSION.into()),
            session: NEW.into(),
            parent: None,
            model: "claude-orchard-1".into(),
            workspace: "orchard".into(),
            start_ms: 1_790_000_000_000,
            steps: steps
                .into_iter()
                .zip(0..)
                .map(|(step, turn_of)| Timed {
                    at_ms: turn_of * 1000,
                    turn_of,
                    step,
                })
                .collect(),
        })
        .unwrap();
    let (spawn, heard) = KitSpawn::new(installed.folder().to_path_buf());
    let control = control_over(
        &scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        kit,
        &[Capability::FollowUp, Capability::Interrupt],
    );
    let tested = token(VERSION);
    let mut launch = launch_in(&scratch);
    launch.brief = "Review the change.".into();
    let reach = control
        .launch(launch, &tested, Arc::new(Nowhere))
        .unwrap_or_else(|error| panic!("the launch over the fake harness: {error}"))
        .reach;
    let next = |what: &str| {
        let mut lines = std::iter::repeat_with(|| {
            heard.recv_timeout(KIT_WAIT).unwrap_or_else(|why| {
                panic!("the session wrote no {what} within {KIT_WAIT:?} ({why}): look at the fake harness of the test kit and at start in crates/hive-claude/src/launch/control.rs")
            })
        });
        (lines.find(|line| !says_what_goes_on(line))).expect("a line")
    };
    let init = next("`init` line");
    assert_eq!(
        (
            init["type"].as_str(),
            init["subtype"].as_str(),
            init["session_id"].as_str()
        ),
        (Some("system"), Some("init"), Some(NEW))
    );
    let prompt = next("replay of the brief");
    assert_eq!(
        (
            prompt["type"].as_str(),
            prompt["message"]["content"].as_str()
        ),
        (Some("user"), Some("Review the change.")),
        "the session did not take the brief as its prompt: look at start in crates/hive-claude/src/launch/control.rs"
    );
    let brief = spawn
        .sent
        .lock()
        .unwrap()
        .first()
        .and_then(|line| serde_json::from_str::<Value>(line).ok());
    assert_eq!(
        brief.as_ref().and_then(|line| line["uuid"].as_str()),
        Some(OLD),
        "the brief was not sent under the id that Hive gave it: look at start in crates/hive-claude/src/launch/control.rs"
    );
    control.steer(&reach, Steer::Interrupt, &tested).unwrap();
    let interrupt = spawn
        .sent
        .lock()
        .unwrap()
        .last()
        .and_then(|line| serde_json::from_str::<Value>(line).ok());
    let answered = next("answer to the interrupt");
    assert_eq!(
        (
            answered["type"].as_str(),
            answered["response"]["subtype"].as_str(),
            answered["response"]["request_id"].as_str()
        ),
        (
            Some("control_response"),
            Some("success"),
            interrupt
                .as_ref()
                .and_then(|line| line["request_id"].as_str())
        )
    );
    control.stop(&reach, &tested).unwrap();
    assert_eq!(*spawn.ended.lock().unwrap(), [Some(0)]);
}

// The stream of a launched session, over the recording seam.

/// The `init` line of the session `NEW`, in this folder, as the harness of this version writes it.
fn init(folder: &Path, version: &str) -> Value {
    json!({
        "type": "system",
        "subtype": "init",
        "cwd": folder,
        "session_id": NEW,
        "tools": ["Bash", "Read"],
        "mcp_servers": [],
        "model": "claude-orchard-1",
        "permissionMode": "default",
        "apiKeySource": "none",
        "claude_code_version": version,
        "skills": [],
    })
}

/// The end of a turn, as the stream says it.
fn result() -> Value {
    json!({ "type": "result", "subtype": "success", "session_id": NEW })
}

/// Each line that a launched session writes reaches the sink of its launch as what the stream of
/// the launch made of it: the `init` starts the session from the stream, and every line has the
/// token of the version that the launch read from the program.
#[test]
fn the_lines_of_a_launched_session_reach_its_sink_with_the_token_of_its_version() {
    let scratch = Scratch::new("control-stream");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let kept = Arc::new(Kept::default());
    control
        .launch(
            launch_in(&scratch),
            &token(VERSION),
            Arc::clone(&kept) as Arc<dyn Sink>,
        )
        .unwrap();
    spawn.write(&init(&scratch.0.join("workspace"), VERSION));
    spawn.write(&result());
    let kept = kept.0.lock().unwrap();
    let [started, ended] = &kept[..] else {
        panic!("two lines taken: {kept:?}");
    };
    assert!(
        started
            .events
            .iter()
            .any(|event| matches!(event.data, Data::SessionStarted(_))
                && event.source == Source::LaunchStream),
        "{started:?}"
    );
    for observed in [started, ended] {
        assert_eq!(
            observed
                .tested
                .as_ref()
                .map(|tested| tested.version().to_string()),
            Some(VERSION.to_owned())
        );
    }
    assert_eq!(ended.events, []);
}

/// An interrupt kills the workers of a session and their commands, and no hook tells it. The end of each worker is
/// told once, under the id that the hook of its stop would give it, and no end of a command is told as one of a
/// worker: the line of the end does not say which it was. A session that is taken up is read again from its
/// beginning and tells the same.
#[test]
fn a_worker_that_an_interrupt_killed_ends_by_the_stream() {
    let task = |subtype: &str, id: &str, own: Value| {
        let mut line = json!({
            "type": "system", "subtype": subtype, "task_id": id, "tool_use_id": "toolu_1",
            "uuid": "0b8f6f0e-3a5c-4d7e-9f10-2c4b6a8d0e12", "session_id": NEW,
        });
        for (key, value) in own.as_object().unwrap() {
            line[key.as_str()] = value.clone();
        }
        line
    };
    let began = |id: &str, kind: &str| {
        let own = json!({
            "task_type": kind, "subagent_type": "general-purpose", "description": "count the apples",
            "prompt": "Count the apples.", "is_backgrounded": false,
        });
        task("task_started", id, own)
    };
    let told = |id: &str, status: &str| {
        let own = json!({ "status": status, "summary": "count the apples", "output_file": "" });
        task("task_notification", id, own)
    };
    let changed = |id: &str, status: &str| {
        let own = json!({ "patch": { "status": status, "end_time": 1_790_000_000_000_i64 } });
        task("task_updated", id, own)
    };
    let lines = [
        began("a11", "local_agent"),
        began("a22", "local_agent"),
        began("a33", "local_agent"),
        began("b11", "local_bash"),
        // One that came to its own end is the hook's.
        changed("a33", "completed"),
        told("a33", "completed"),
        told("b11", "stopped"),
        changed("a11", "killed"),
        told("a11", "stopped"),
        told("a22", "stopped"),
        // Nobody saw this one begin.
        told("a44", "stopped"),
    ];
    let scratch = Scratch::new("control-killed");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let ends = |kept: &Kept| -> Vec<(EventId, String, AgentOutcome)> {
        let kept = kept.0.lock().unwrap();
        let events = kept.iter().flat_map(|observed| &observed.events);
        events
            .map(|event| {
                let Data::AgentFinished(end) = &event.data else {
                    panic!("{event:?} is no end of a worker");
                };
                let worker = end.worker.as_ref().unwrap();
                assert_eq!(event.source, Source::LaunchStream);
                assert_eq!(
                    event.agent,
                    Some(AgentId::worker(worker.session, &worker.harness_id))
                );
                assert_eq!((event.session, event.turn), (None, None));
                // Nobody is named, the person least of all.
                assert_eq!(
                    (end.stopped_by, &event.actor),
                    (Some(StoppedBy::Unknown), &None)
                );
                let key = EventKey {
                    session: worker.session,
                    kind: KindName::of::<hive_core::event::agent::Finished>(),
                    harness_id: worker.harness_id.clone(),
                };
                assert_eq!(event.id, EventId::derived(&key));
                (event.id, worker.harness_id.as_str().to_owned(), end.outcome)
            })
            .collect()
    };
    let first = Arc::new(Kept::default());
    let sink = Arc::clone(&first) as Arc<dyn Sink>;
    let launched = control
        .launch(launch_in(&scratch), &token(VERSION), sink)
        .unwrap();
    for line in &lines {
        spawn.write(line);
    }
    let told = ends(&first);
    let by_name: Vec<_> = told
        .iter()
        .map(|(_, worker, how)| (worker.as_str(), *how))
        .collect();
    assert_eq!(
        by_name,
        [
            ("a11", AgentOutcome::Stopped),
            ("a22", AgentOutcome::Stopped)
        ]
    );
    let again = Arc::new(Kept::default());
    control
        .reattach(&launched.reach, Arc::clone(&again) as Arc<dyn Sink>)
        .unwrap();
    for line in &lines {
        spawn.write(line);
    }
    assert_eq!(ends(&again), told);
}

/// A session taken up again reads its lines with the version that its reach holds, into the sink
/// that the reattach gives.
#[test]
fn a_session_taken_up_again_reads_its_lines_into_the_new_sink() {
    let scratch = Scratch::new("control-restream");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let reach = control
        .launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere))
        .unwrap()
        .reach;
    let kept = Arc::new(Kept::default());
    control
        .reattach(&reach, Arc::clone(&kept) as Arc<dyn Sink>)
        .unwrap();
    spawn.write(&result());
    let kept = kept.0.lock().unwrap();
    let [observed] = &kept[..] else {
        panic!("one line taken: {kept:?}");
    };
    assert!(observed.tested.is_some(), "{observed:?}");
}

/// A session whose own `init` names another version than the launch read gives no token of the
/// version read, on the `init` and on every line after it: an untested version gives none.
#[test]
fn a_session_whose_init_names_an_untested_version_gives_no_token() {
    let scratch = Scratch::new("control-other-version");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let kept = Arc::new(Kept::default());
    control
        .launch(
            launch_in(&scratch),
            &token(VERSION),
            Arc::clone(&kept) as Arc<dyn Sink>,
        )
        .unwrap();
    spawn.write(&init(&scratch.0.join("workspace"), "2.0.1"));
    spawn.write(&result());
    let kept = kept.0.lock().unwrap();
    let [started, ended] = &kept[..] else {
        panic!("two lines taken: {kept:?}");
    };
    for observed in [started, ended] {
        assert!(observed.tested.is_none(), "{observed:?}");
        assert!(!observed.warnings.is_empty(), "{observed:?}");
    }
}

/// Where the session's own `init` names another tested version, its lines give that version's
/// token, and a steer and a stop with it are refused: the reach holds the version read.
#[test]
fn a_session_whose_init_names_another_tested_version_is_not_steered_with_its_token() {
    let scratch = Scratch::new("control-other-tested");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control(&scratch, Arc::clone(&spawn));
    let kept = Arc::new(Kept::default());
    let reach = control
        .launch(
            launch_in(&scratch),
            &token(VERSION),
            Arc::clone(&kept) as Arc<dyn Sink>,
        )
        .unwrap()
        .reach;
    spawn.write(&init(&scratch.0.join("workspace"), "2.1.346"));
    spawn.write(&result());
    let given = {
        let kept = kept.0.lock().unwrap();
        let [_, ended] = &kept[..] else {
            panic!("two lines taken: {kept:?}");
        };
        ended
            .tested
            .clone()
            .expect("the token of the version named")
    };
    assert_eq!(given.version().to_string(), "2.1.346");
    let before = spawn.seen().len();
    assert!(matches!(
        control.steer(&reach, Steer::FollowUp("Go on.".into()), &given),
        Err(ControlError::Untested(_))
    ));
    assert!(matches!(
        control.stop(&reach, &given),
        Err(ControlError::Untested(_))
    ));
    assert_eq!(spawn.seen().len(), before);
}

/// A control that answers permissions and questions, with a session launched over the recording
/// seam: the control, the seam, the token and the reach of the session.
fn answering(scratch: &Scratch) -> (ClaudeControl, Arc<Recorder>, Tested, Reach) {
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_with(
        scratch,
        Arc::clone(&spawn),
        &[Capability::AnswerPermission, Capability::AnswerQuestion],
    );
    let tested = token(VERSION);
    let reach = control
        .launch(launch_in(scratch), &tested, Arc::new(Nowhere))
        .unwrap()
        .reach;
    (control, spawn, tested, reach)
}

/// The `can_use_tool` of the call `call` of the tool `tool`, under the request `request`.
fn can_use(request: &str, tool: &str, call: &str, input: &Value) -> Value {
    json!({
        "type": "control_request",
        "request_id": request,
        "request": {
            "subtype": "can_use_tool",
            "tool_name": tool,
            "input": input,
            "permission_suggestions": [],
            "tool_use_id": call,
        },
    })
}

/// A yes to a permission.
fn yes(call: &str) -> Steer {
    Steer::AnswerPermission {
        request: id(call),
        verdict: PermissionVerdict::Allow,
    }
}

/// A no to a permission.
fn no(call: &str) -> Steer {
    Steer::AnswerPermission {
        request: id(call),
        verdict: PermissionVerdict::Deny,
    }
}

/// An answer to a question.
fn reply(call: &str, text: &str) -> Steer {
    Steer::AnswerQuestion {
        question: id(call),
        text: text.into(),
    }
}

/// A yes, a no and an answer each go to the request that waits under the id of its call, as the
/// `control_response` under its `request_id`, and close it: a second answer to it sends nothing
/// and is refused as `Gone`, as is an answer to a call that never asked and a question's answer to
/// a request of another tool.
#[test]
fn an_answer_goes_to_the_request_of_its_call_and_closes_it() {
    let scratch = Scratch::new("control-answer");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "cargo test", "description": "Run the tests" });
    let questions = json!({ "questions": [{ "question": "Which branch?", "options": [] }] });
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &command));
    spawn.write(&can_use("req-2", QUESTION_TOOL, "toolu_2", &questions));
    spawn.write(&can_use("req-3", "Bash", "toolu_3", &command));
    let before = spawn.seen().len();
    control.steer(&reach, yes("toolu_1"), &tested).unwrap();
    control
        .steer(&reach, reply("toolu_2", "The release branch."), &tested)
        .unwrap();
    control.steer(&reach, no("toolu_3"), &tested).unwrap();
    let lines: Vec<Value> = spawn.seen()[before..]
        .iter()
        .map(|seen| sent(seen))
        .collect();
    let answered: Vec<(&str, &str)> = lines
        .iter()
        .map(|line| {
            (
                line["response"]["request_id"].as_str().unwrap(),
                line["response"]["response"]["behavior"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        answered,
        [("req-1", "allow"), ("req-2", "allow"), ("req-3", "deny")],
        "each answer goes under the request_id of its call: look at steer in crates/hive-claude/src/launch/control.rs"
    );
    assert_eq!(lines[0]["response"]["response"]["updatedInput"], command);
    assert_eq!(
        lines[1]["response"]["response"]["updatedInput"]["answers"],
        json!({ "Which branch?": "The release branch." })
    );
    assert_eq!(lines[2]["response"]["response"]["message"], DENIED);

    spawn.write(&can_use("req-4", "Bash", "toolu_4", &command));
    let sent_before = spawn.seen().len();
    for steer in [
        yes("toolu_1"),
        no("toolu_3"),
        reply("toolu_2", "Again."),
        yes("toolu_9"),
        reply("toolu_4", "A question's answer to a permission."),
    ] {
        let said = format!("{steer:?}");
        assert!(
            matches!(
                control.steer(&reach, steer, &tested),
                Err(ControlError::Gone)
            ),
            "{said} answers no request that waits"
        );
    }
    assert_eq!(
        spawn.seen().len(),
        sent_before,
        "an answer to no request that waits sends nothing"
    );
    control.steer(&reach, yes("toolu_4"), &tested).unwrap();
}

/// A yes to the permission of the tool of questions would give the agent no answer, or let what the agent
/// itself wrote in the place of the answer stand as the person's. By neither way of a yes does anything go
/// out: it is refused with a reason of its own, and the question waits on for its answer.
#[test]
fn a_yes_to_a_question_is_refused_and_the_question_waits_on() {
    let scratch = Scratch::new("control-question");
    let (control, spawn, tested, reach) = answering(&scratch);
    let questions = json!({
        "questions": [{ "question": "Which branch?", "options": [] }],
        "answers": { "Which branch?": "main" },
        "annotations": { "Which branch?": { "notes": "The person agrees." } },
    });
    for (request, call) in [("req-1", "toolu_1"), ("req-2", "toolu_2")] {
        spawn.write(&can_use(request, QUESTION_TOOL, call, &questions));
    }
    let before = spawn.seen().len();
    let judged = Judged::Yes {
        shown: questions.to_string(),
    };
    for refused in [
        control.steer(&reach, yes("toolu_1"), &tested),
        control.answer_permission(&reach, &id("toolu_1"), &judged, &tested, "record-1"),
    ] {
        assert!(
            matches!(&refused, Err(ControlError::Harness(why)) if why.is::<AsksAQuestion>()),
            "look at steer and answer_permission in crates/hive-claude/src/launch/control.rs: {refused:?}"
        );
    }
    assert_eq!(spawn.seen().len(), before, "a yes to a question is sent");
    control
        .steer(&reach, reply("toolu_1", "The release branch."), &tested)
        .unwrap();
    control.steer(&reach, no("toolu_2"), &tested).unwrap();
    let given: Vec<Value> = spawn.seen()[before..]
        .iter()
        .map(|seen| sent(seen)["response"]["response"].clone())
        .collect();
    let input = json!({
        "questions": questions["questions"],
        "answers": { "Which branch?": "The release branch." },
    });
    assert_eq!(
        (&given[0]["behavior"], &given[0]["updatedInput"]),
        (&json!("allow"), &input)
    );
    assert_eq!(given[1]["behavior"], "deny");
    assert_eq!(given.len(), 2);
}

/// The words of the person answer the call of questions that they were shown and no other:
/// for a question asked again with another input, for the same one written in another way, and for a call of
/// another tool, nothing is sent and the call waits on. A question that took its answer takes no second one.
#[test]
fn the_words_of_the_person_answer_the_question_that_was_shown_and_no_other() {
    let scratch = Scratch::new("control-words");
    let (control, spawn, tested, reach) = answering(&scratch);
    let asked = |last: &str| {
        json!({ "questions": [
            { "question": "Which branch?", "options": [{ "label": "main" }, { "label": last }] },
            { "question": "And when?", "options": [] },
        ] })
    };
    spawn.write(&can_use("req-1", QUESTION_TOOL, "toolu_1", &asked("next")));
    spawn.write(&can_use("req-2", "Bash", "toolu_2", &asked("next")));
    let before = spawn.seen().len();
    let give = |call: &str, shown: String| {
        let words = Judged::Words {
            shown,
            text: "main, on Friday".to_owned(),
        };
        control.answer_permission(&reach, &id(call), &words, &tested, "answer")
    };
    let whole = asked("next").to_string();
    for (call, shown) in [
        ("toolu_1", asked("other").to_string()),
        ("toolu_1", whole.replacen(':', ": ", 1)),
        ("toolu_1", String::new()),
        ("toolu_2", whole.clone()),
    ] {
        let refused = give(call, shown.clone());
        assert!(
            matches!(&refused, Err(ControlError::Harness(why)) if why.is::<ShownAnother>()),
            "{call}, {shown}: {refused:?}"
        );
    }
    assert_eq!(spawn.seen().len(), before, "nothing went out");
    give("toolu_1", whole.clone()).expect("the question waits and is the one that was shown");
    let line = sent(&spawn.seen()[before]);
    assert_eq!(line["response"]["request_id"], "req-1");
    let answer = &line["response"]["response"];
    assert_eq!(answer["behavior"], "allow");
    let mut input = asked("next");
    // One text for both questions goes as one reply to the call.
    input["answers"] = json!({});
    input["response"] = json!("main, on Friday");
    assert_eq!(answer["updatedInput"], input);
    assert!(matches!(give("toolu_1", whole), Err(ControlError::Gone)));
    assert_eq!(spawn.seen().len(), before + 1, "it is answered once");
}

/// A yes of the person goes only to a call that waits with the input that they were shown, byte for
/// byte: for another call of the same tool, for the same values written in another way, for a call
/// that was asked again with another input, and for no input at all, nothing is sent and the call
/// waits on. A no names no input.
#[test]
fn a_yes_grants_the_call_that_was_shown_and_no_other() {
    let scratch = Scratch::new("control-shown");
    let (control, spawn, tested, reach) = answering(&scratch);
    let input = |command: &str| json!({ "command": command, "description": "Tidy up" });
    let words = |command: &str| input(command).to_string();
    let yes = |shown: &str| Judged::Yes {
        shown: shown.into(),
    };
    let give = |call: &str, judged: &Judged| {
        control.answer_permission(&reach, &id(call), judged, &tested, "record-1")
    };
    let another = |given: Result<(), ControlError>| matches!(&given, Err(ControlError::Harness(why)) if why.is::<ShownAnother>());
    // Two calls of one tool at once, of which the first asks last.
    spawn.write(&can_use("req-2", "Bash", "toolu_2", &input("rm -r build")));
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &input("ls")));
    let before = spawn.seen().len();
    let spaced = words("rm -r build").replace(':', ": ");
    for shown in [
        &words("ls"),
        &spaced,
        // As long as the call, and the call but for the case of its letters.
        &words("rm -r guild"),
        &words("rm -r Build"),
        &words("rm -r build").to_uppercase(),
        "",
        "null",
        "{}",
    ] {
        assert!(
            another(give("toolu_2", &yes(shown))),
            "a yes to {shown} grants another call: look at answer_permission in crates/hive-claude/src/launch/control.rs"
        );
    }
    // The call asks again, with another input under a new request.
    spawn.write(&can_use("req-3", "Bash", "toolu_1", &input("ls -a")));
    assert!(another(give("toolu_1", &yes(&words("ls")))));
    assert_eq!(spawn.seen().len(), before, "something was sent");

    give("toolu_1", &yes(&words("ls -a"))).unwrap();
    give("toolu_2", &Judged::No).unwrap();
    let answers: Vec<Value> = spawn.seen()[before..]
        .iter()
        .map(|seen| sent(seen)["response"].clone())
        .collect();
    let of = |at: usize| {
        (
            &answers[at]["request_id"],
            &answers[at]["response"]["behavior"],
        )
    };
    assert_eq!(of(0), (&json!("req-3"), &json!("allow")));
    assert_eq!(answers[0]["response"]["updatedInput"], input("ls -a"));
    assert_eq!(of(1), (&json!("req-2"), &json!("deny")));
    let words = Judged::Words {
        shown: "damson".into(),
        text: "quince".into(),
    };
    for judged in [yes("damson"), words] {
        let printed = format!("{judged:?}");
        let quotes = ["damson", "quince"]
            .iter()
            .any(|word| printed.contains(word));
        assert!(!quotes, "{printed}");
    }
}

/// The input of a call in which a secret was masked is not the one that the session asked for: no yes goes
/// to it, whatever the person was shown, and it waits on for a no. A question takes its answer as ever.
#[test]
fn a_yes_to_a_call_in_which_a_secret_was_masked_is_refused_and_the_call_waits_on() {
    let scratch = Scratch::new("control-masked");
    let (control, spawn, tested, reach) = answering(&scratch);
    let input = json!({ "command": "deploy --with vault:shop/api" });
    let mut line = can_use("req-1", "Bash", "toolu_1", &input);
    line[MASKED] = json!(true);
    spawn.write(&line);
    let question =
        json!({ "questions": [{ "question": "Is vault:shop/api the key?", "options": [] }] });
    let mut line = can_use("req-2", QUESTION_TOOL, "toolu_2", &question);
    line[MASKED] = json!(true);
    spawn.write(&line);
    let before = spawn.seen().len();
    let shown = Judged::Yes {
        shown: input.to_string(),
    };
    let answer = |judged: &Judged| {
        control.answer_permission(&reach, &id("toolu_1"), judged, &tested, "record-1")
    };
    // One of which a part could not be searched is refused as well, in words that name no secret.
    let mut line = can_use("req-3", "Bash", "toolu_3", &input);
    line[MASKED] = json!(UNSEARCHED);
    spawn.write(&line);
    let words = "the call holds a secret";
    for (refused, says) in [
        (answer(&shown), words),
        (control.steer(&reach, yes("toolu_1"), &tested), words),
        (
            control.steer(&reach, yes("toolu_3"), &tested),
            "a part of the call could not be searched for secrets",
        ),
    ] {
        assert!(
            matches!(&refused, Err(ControlError::Harness(why)) if why.is::<HoldsASecret>() && why.to_string().starts_with(says)),
            "look at Waiting::masked in crates/hive-claude/src/launch/stream/mod.rs: {refused:?}"
        );
    }
    assert_eq!(spawn.seen().len(), before, "a yes to another call is sent");
    answer(&Judged::No).unwrap();
    control
        .steer(&reach, reply("toolu_2", "Yes, that one."), &tested)
        .unwrap();
    assert_eq!(spawn.seen().len(), before + 2);
}

/// The result of a call, its denial and the end of the turn close what waits, so that no answer
/// goes to them; a reattach starts the session with nothing that waits, and the stream read again
/// from its start opens again what it asks.
#[test]
fn what_the_session_closes_waits_no_longer_and_a_reattach_reads_it_again() {
    let scratch = Scratch::new("control-closed");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "ls" });
    for (request, call) in [
        ("req-1", "toolu_1"),
        ("req-2", "toolu_2"),
        ("req-3", "toolu_3"),
    ] {
        spawn.write(&can_use(request, "Bash", call, &command));
    }
    spawn.write(&json!({
        "type": "user",
        "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "toolu_1", "content": "a", "is_error": false },
        ] },
    }));
    spawn.write(&json!({
        "type": "system",
        "subtype": "permission_denied",
        "session_id": NEW,
        "tool_name": "Bash",
        "tool_use_id": "toolu_2",
    }));
    for call in ["toolu_1", "toolu_2"] {
        assert!(
            matches!(
                control.steer(&reach, yes(call), &tested),
                Err(ControlError::Gone)
            ),
            "{call} was closed by the session"
        );
    }
    spawn.write(&result());
    assert!(
        matches!(
            control.steer(&reach, yes("toolu_3"), &tested),
            Err(ControlError::Gone)
        ),
        "the end of the turn closes what waits"
    );

    spawn.write(&can_use("req-5", "Bash", "toolu_5", &command));
    control.reattach(&reach, Arc::new(Nowhere)).unwrap();
    assert!(
        matches!(
            control.steer(&reach, yes("toolu_5"), &tested),
            Err(ControlError::Gone)
        ),
        "a reattach starts with nothing that waits"
    );
    // The stream read again from its start.
    spawn.write(&can_use("req-5", "Bash", "toolu_5", &command));
    let before = spawn.seen().len();
    control.steer(&reach, yes("toolu_5"), &tested).unwrap();
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-5"
    );
}

/// Hive holds the launched session `NEW` with the call `toolu_1` of `Bash` open, and the request
/// of its permission that the hook `PermissionRequest` opened before the harness asked.
struct HookAsked;

impl HookAsked {
    fn tree() -> Tree {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).unwrap();
        Tree::new(
            RunId::new(at, [1; RANDOM_BYTES]),
            AgentId::new(at, [2; RANDOM_BYTES]),
            SessionId::derived(&harness(), None, &id(NEW)),
        )
    }
}

impl Known for HookAsked {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        (harness_id.as_str() == NEW).then(Self::tree)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        true
    }

    fn standing(&self, session: SessionId) -> hive_adapter::Standing {
        let tree = Self::tree();
        if session != tree.session {
            return hive_adapter::Standing::default();
        }
        let turn = TurnId::derived(tree.session, &id(OLD));
        hive_adapter::Standing::new(
            vec![OpenCall::new(
                Some(id("toolu_1")),
                id("Bash"),
                tree.agent,
                turn,
            )],
            vec![OpenRequest::new(id("Bash"), tree.agent, turn)],
        )
    }

    fn account(&self, _: SessionId) -> Option<AccountRef> {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).unwrap();
        Some(AccountRef::Listed {
            account: AccountId::new(at, [3; RANDOM_BYTES]),
        })
    }
}

/// The context of the tests, in which Hive holds what [`HookAsked`] holds.
struct HookAskedFirst;

impl Observing for HookAskedFirst {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        hook_asked_after(0, observe);
    }
}

/// The context of [`HookAskedFirst`], `millis` milliseconds later.
fn hook_asked_after(millis: u64, observe: &mut dyn FnMut(&Cx<'_>)) {
    let at = Timestamp::from_unix_millis(1_790_000_000_000).unwrap();
    let clock = SimulatedClock::new(at);
    clock.advance(hive_core::time::Duration::from_millis(millis).unwrap());
    let entropy = SeededEntropy::new(7);
    observe(&Cx::new(
        NodeId::new(at, [7; RANDOM_BYTES]),
        &clock,
        &entropy,
        &HookAsked,
    ));
}

/// A sink that answers yes to each request of a permission as soon as it takes it, through the
/// control and under the reach that it is given, and keeps what it took and how each answer went.
#[derive(Default)]
struct AnswersAtOnce {
    to: Mutex<Option<(Weak<ClaudeControl>, Reach, Tested)>>,
    kept: Mutex<Vec<Observed>>,
    answers: Mutex<Vec<Result<(), String>>>,
}

impl Sink for AnswersAtOnce {
    fn take(&self, observed: Observed) {
        let to = self.to.lock().unwrap().clone();
        if let Some((control, reach, tested)) = to {
            let control = control.upgrade().unwrap();
            for event in &observed.events {
                if let Data::PermissionRequested(requested) = &event.data {
                    let call = requested.harness_id.as_ref().unwrap().as_str();
                    let answer = control.steer(&reach, yes(call), &tested);
                    self.answers
                        .lock()
                        .unwrap()
                        .push(answer.map_err(|error| format!("{error:?}")));
                }
            }
        }
        self.kept.lock().unwrap().push(observed);
    }
}

/// T130 as amended: where the hook `PermissionRequest` asked for the call first, the stream still
/// opens its own request, keyed by the call's `tool_use_id` as the hooks key it, and opens it only
/// once the control holds it: an answer given the moment the request is taken goes back to the
/// session under the `request_id` that the stream named. The call is released, and nothing is
/// left waiting.
#[test]
fn the_stream_opens_its_keyed_request_though_the_hook_asked_first_and_its_answer_is_never_early() {
    let scratch = Scratch::new("control-keyed");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = Arc::new(control_seeing(
        &scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        program(),
        &[Capability::AnswerPermission],
        Arc::new(HookAskedFirst),
    ));
    let tested = token(VERSION);
    let sink = Arc::new(AnswersAtOnce::default());
    let reach = control
        .launch(
            launch_in(&scratch),
            &tested,
            Arc::clone(&sink) as Arc<dyn Sink>,
        )
        .unwrap()
        .reach;
    *sink.to.lock().unwrap() = Some((Arc::downgrade(&control), reach.clone(), tested.clone()));
    let before = spawn.seen().len();
    spawn.write(&can_use(
        "req-1",
        "Bash",
        "toolu_1",
        &json!({ "command": "cargo test" }),
    ));
    {
        let kept = sink.kept.lock().unwrap();
        let [observed] = &kept[..] else {
            panic!("one line taken: {kept:?}");
        };
        let [event] = &observed.events[..] else {
            panic!("the stream opens its request: {observed:?}");
        };
        let Data::PermissionRequested(requested) = &event.data else {
            panic!("a request: {event:?}");
        };
        assert_eq!(
            requested.harness_id.as_ref().map(ExternalId::as_str),
            Some("toolu_1")
        );
        assert_eq!(
            event.id,
            EventId::derived(&EventKey {
                session: HookAsked::tree().session,
                kind: KindName::of::<permission::Requested>(),
                harness_id: id("toolu_1"),
            }),
            "keyed by the call, as the hooks key it"
        );
        assert_eq!(observed.skipped, []);
    }
    assert_eq!(
        *sink.answers.lock().unwrap(),
        [Ok(())],
        "the control holds the request before its event is taken: look at Reader::line in crates/hive-claude/src/launch/control.rs"
    );
    let answered = sent(&spawn.seen()[before]);
    assert_eq!(answered["response"]["request_id"], "req-1");
    assert_eq!(answered["response"]["response"]["behavior"], "allow");
    assert!(
        matches!(
            control.steer(&reach, yes("toolu_1"), &tested),
            Err(ControlError::Gone)
        ),
        "the answer released the call, and nothing waits"
    );
}

/// A daemon that holds the call `toolu_1` of the session `NEW` only once it is told so, and has each
/// request before it looked at again.
#[derive(Default)]
struct HeldLater {
    holds: AtomicBool,
    /// How many milliseconds passed by its clock.
    passed: AtomicU64,
    /// How often a stream said that nobody is told of a request.
    unheard: AtomicU64,
    /// Whether it has no request looked at again.
    leaves: AtomicBool,
    /// The requests that waited no longer before anybody was told, each with whether it named its call.
    unasked: Mutex<Vec<(Unheard, bool)>>,
    /// The requests that a reading held back as it was given up.
    left: Mutex<Vec<Unheard>>,
}

impl Observing for HeldLater {
    fn left(&self, request: &Unheard) {
        self.left.lock().unwrap().push(request.clone());
    }

    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        if self.holds.load(Ordering::SeqCst) {
            hook_asked_after(self.passed.load(Ordering::SeqCst), observe);
        } else {
            Standing.with(observe);
        }
    }

    fn unheard(&self) -> bool {
        self.unheard.fetch_add(1, Ordering::SeqCst);
        !self.leaves.load(Ordering::SeqCst)
    }

    fn unasked(&self, request: &Unheard, names: bool) {
        self.unasked.lock().unwrap().push((request.clone(), names));
    }
}

/// The launched session `NEW` in the context `observing`, what its sink takes, and where its lines
/// are written.
fn read_in(
    scratch: &Scratch,
    observing: Arc<dyn Observing>,
) -> (ClaudeControl, Arc<Recorder>, Arc<AnswersAtOnce>) {
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_seeing(
        scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        program(),
        &[Capability::AnswerPermission, Capability::Interrupt],
        observing,
    );
    let sink = Arc::new(AnswersAtOnce::default());
    control
        .launch(
            launch_in(scratch),
            &token(VERSION),
            Arc::clone(&sink) as Arc<dyn Sink>,
        )
        .unwrap();
    (control, spawn, sink)
}

/// The launched session `NEW` in the context `observing`, the spawn that started it, and its reach.
fn launched_in(
    scratch: &Scratch,
    observing: Arc<dyn Observing>,
) -> (ClaudeControl, Arc<Recorder>, Reach) {
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_seeing(
        scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        program(),
        &[Capability::AnswerPermission],
        observing,
    );
    let launched = control.launch(launch_in(scratch), &token(VERSION), Arc::new(Nowhere));
    (control, spawn, launched.unwrap().reach)
}

/// How often the sink took the request of a permission, and the words that came beside each.
fn told_of(sink: &AnswersAtOnce) -> (usize, Vec<String>) {
    let kept = sink.kept.lock().unwrap();
    let events = kept.iter().flat_map(|observed| &observed.events);
    let requests = events
        .filter(|event| matches!(event.data, Data::PermissionRequested(_)))
        .count();
    let words = kept
        .iter()
        .flat_map(|observed| &observed.asked)
        .map(|asked| asked.words.clone())
        .collect();
    (requests, words)
}

/// A request that the stream tells before Hive holds its call is not lost: the control keeps it, says
/// so to its context, and gives it to the sink with its words, once, as soon as a look finds the call.
#[test]
fn a_request_that_is_read_before_its_call_is_told_once_hive_holds_the_call() {
    let scratch = Scratch::new("control-early");
    let daemon = Arc::new(HeldLater::default());
    let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let input = json!({ "command": "ls" });
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &input));
    assert_eq!(told_of(&sink), (0, vec![]));
    assert_eq!(
        daemon.unheard.load(Ordering::SeqCst),
        1,
        "the context is told: look at Reader::line in crates/hive-claude/src/launch/control.rs"
    );
    let waits = Unheard {
        session: id(NEW),
        call: "toolu_1".into(),
    };
    let taken = sink.kept.lock().unwrap().len();
    for _ in 0..2 {
        assert_eq!(control.look_again(&|_| true), std::slice::from_ref(&waits));
    }
    assert_eq!(
        sink.kept.lock().unwrap().len(),
        taken,
        "a look that finds no call gives the sink nothing"
    );
    daemon.holds.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        assert_eq!(control.look_again(&|_| true), []);
        assert_eq!(
            told_of(&sink),
            (1, vec![input.to_string()]),
            "the request is told once, with its words: look at look_again in crates/hive-claude/src/launch/control.rs"
        );
    }
}

/// A request that waits no longer is never told late: one whose call ran or was refused, one that the
/// harness took back, one of a turn that ended and one of a session that nobody holds. So a stream
/// that is read again from its start tells no request of a call that ended long ago. The context hears
/// of each, once, that nobody was told. Where the context has none looked at again, none is kept.
#[test]
fn a_request_that_waits_no_longer_is_not_told_late() {
    let closed = [
        json!({ "type": "user", "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "toolu_1", "content": "" }
        ] } }),
        json!({ "type": "control_cancel_request", "request_id": "req-1" }),
        json!({ "type": "result", "subtype": "success" }),
    ];
    let asks = can_use("req-1", "Bash", "toolu_1", &json!({ "command": "ls" }));
    for line in closed.iter().map(Some).chain([None]) {
        let scratch = Scratch::new("control-early-closed");
        let daemon = Arc::new(HeldLater::default());
        let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        spawn.write(&asks);
        match line {
            Some(line) => spawn.write(line),
            None => assert_eq!(control.look_again(&|session| *session != id(NEW)), []),
        }
        daemon.holds.store(true, Ordering::SeqCst);
        assert_eq!(control.look_again(&|_| true), [], "{line:?}");
        assert_eq!(told_of(&sink).0, 0, "{line:?}");
        for line in &closed {
            spawn.write(line);
        }
        let request = Unheard {
            session: id(NEW),
            call: "toolu_1".into(),
        };
        assert_eq!(
            *daemon.unasked.lock().unwrap(),
            [(request, true)],
            "{line:?}: look at wait in crates/hive-claude/src/launch/control.rs"
        );
    }

    let scratch = Scratch::new("control-early-left");
    let (control, spawn, _) = read_in(&scratch, Arc::new(Standing));
    spawn.write(&asks);
    assert_eq!(control.look_again(&|_| true), []);
}

/// A session that is taken up again gives its stream from the start. A request that closed before the end
/// that the stream had then is told to nobody, though Hive holds its call now, and the context hears of
/// it. One that waits at that end is told there, once, and not before, whatever is looked at meanwhile.
/// Where the reading gives no line that ends there, it is told with the first line after it. That end stays
/// where it was though the stream grows, and what comes after it is told as it comes.
#[test]
fn a_request_of_the_past_is_told_only_where_it_waits_at_the_end_of_the_stream() {
    let asks = |request: &str, call: &str| can_use(request, "Bash", call, &json!({}));
    let closes = json!({ "type": "control_cancel_request", "request_id": "req-1" });
    let past = [asks("req-1", "toolu_1"), closes, asks("req-2", "toolu_1")];
    let past = past.map(|line| serde_json::to_vec(&line).unwrap());
    let given: usize = past.iter().map(|line| line.len() + 1).sum();
    for reached in [true, false] {
        // Where it is not reached, the end counts a line that the reading does not give.
        let end = if reached { given } else { given + 7 };
        let scratch = Scratch::new("control-past");
        let daemon = Arc::new(HeldLater::default());
        daemon.holds.store(true, Ordering::SeqCst);
        let spawn = Recorder::reporting(Some(VERSION));
        let control = control_seeing(
            &scratch,
            Arc::clone(&spawn) as Arc<dyn Spawn>,
            program(),
            &[Capability::AnswerPermission],
            Arc::clone(&daemon) as Arc<dyn Observing>,
        );
        let launched = control.launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere));
        let reach = launched.unwrap().reach;
        spawn.written.store(end as u64, Ordering::SeqCst);
        let sink = Arc::new(AnswersAtOnce::default());
        control
            .reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>)
            .unwrap();
        spawn.written.store(u64::MAX, Ordering::SeqCst);
        let lines = spawn.latest();
        let mut at = 0;
        for (n, line) in past.iter().enumerate() {
            assert_eq!(control.look_again(&|_| true), []);
            assert_eq!(told_of(&sink).0, 0, "before line {n}");
            lines.line(at, line);
            at += line.len() as u64 + 1;
        }
        assert_eq!(
            told_of(&sink).0,
            usize::from(reached),
            "look at caught_up in crates/hive-claude/src/launch/control.rs"
        );
        let request = Unheard {
            session: id(NEW),
            call: "toolu_1".into(),
        };
        assert_eq!(*daemon.unasked.lock().unwrap(), [(request, true)]);
        let closes = json!({ "type": "control_cancel_request", "request_id": "req-2" });
        for (line, told) in [(closes, 1), (asks("req-3", "toolu_1"), 2)] {
            lines.line(end as u64, &serde_json::to_vec(&line).unwrap());
            assert_eq!(told_of(&sink).0, told, "after the end: {line}");
        }
        assert_eq!(control.look_again(&|_| true), []);
        assert_eq!(told_of(&sink).0, 2);
    }
}

/// A request of the past that waits at the end of the stream, and whose call Hive does not hold, is looked
/// at again from then on.
#[test]
fn a_request_of_the_past_whose_call_is_not_held_is_looked_at_from_the_end_on() {
    let scratch = Scratch::new("control-past-early");
    let daemon = Arc::new(HeldLater::default());
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_seeing(
        &scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        program(),
        &[Capability::AnswerPermission],
        Arc::clone(&daemon) as Arc<dyn Observing>,
    );
    let launched = control.launch(launch_in(&scratch), &token(VERSION), Arc::new(Nowhere));
    let reach = launched.unwrap().reach;
    let asks = serde_json::to_vec(&can_use("req-1", "Bash", "toolu_1", &json!({}))).unwrap();
    // One more whole line of two bytes and its line feed.
    spawn.written.store(asks.len() as u64 + 4, Ordering::SeqCst);
    let sink = Arc::new(AnswersAtOnce::default());
    control
        .reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>)
        .unwrap();
    let lines = spawn.latest();
    lines.line(0, &asks);
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(daemon.unheard.load(Ordering::SeqCst), 0);
    lines.line(asks.len() as u64 + 1, b"{}");
    assert_eq!(daemon.unheard.load(Ordering::SeqCst), 1);
    assert_eq!(control.look_again(&|_| true).len(), 1);
    daemon.holds.store(true, Ordering::SeqCst);
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(told_of(&sink).0, 1);
}

/// Nothing waits in the stream of a session that ended while nobody read it: its requests are told to nobody,
/// though Hive holds the call, wherever in the stream they stand, and the context hears of each.
#[test]
fn a_request_of_a_session_that_is_gone_is_told_to_nobody() {
    let scratch = Scratch::new("control-gone-past");
    let daemon = Arc::new(HeldLater::default());
    daemon.holds.store(true, Ordering::SeqCst);
    let (control, spawn, reach) = launched_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let asks = |request: &str, call: &str| {
        serde_json::to_vec(&can_use(request, "Bash", call, &json!({}))).unwrap()
    };
    let past = asks("req-1", "toolu_1");
    // The second was written after the control asked how long the stream is.
    spawn.written.store(past.len() as u64 + 1, Ordering::SeqCst);
    *spawn.left.lock().unwrap() = Some(vec![past, asks("req-2", "toolu_2")]);
    let sink = Arc::new(AnswersAtOnce::default());
    let attached = control.reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>);
    assert!(matches!(attached, Err(ControlError::Gone)));
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(
        told_of(&sink).0,
        0,
        "look at over in crates/hive-claude/src/launch/control.rs"
    );
    let gone = daemon.unasked.lock().unwrap();
    let gone: Vec<&str> = gone
        .iter()
        .map(|(request, _)| request.call.as_str())
        .collect();
    assert_eq!(gone, ["toolu_1", "toolu_2"]);
}

/// A request that waits at the end of the past is told once, though another look tells it at that moment, and
/// the context hears of one that it has not looked at again.
#[test]
fn a_request_at_the_end_of_the_past_is_told_once_or_heard_of() {
    /// A context in which another look comes while the control looks at a request.
    #[derive(Default)]
    struct Looks {
        held: HeldLater,
        /// What looks, after so many further observations.
        next: Mutex<Option<(u64, Arc<ClaudeControl>)>>,
    }
    impl Observing for Looks {
        fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
            let next = self.next.lock().unwrap().take();
            match next {
                Some((0, control)) => {
                    control.look_again(&|_| true);
                }
                Some((more, control)) => *self.next.lock().unwrap() = Some((more - 1, control)),
                None => {}
            }
            self.held.with(observe);
        }

        fn unheard(&self) -> bool {
            self.held.unheard()
        }

        fn unasked(&self, request: &Unheard, names: bool) {
            self.held.unasked(request, names);
        }
    }
    let asks = serde_json::to_vec(&can_use("req-1", "Bash", "toolu_1", &json!({}))).unwrap();
    for holds in [true, false] {
        let scratch = Scratch::new("control-past-once");
        let daemon = Arc::new(Looks::default());
        daemon.held.holds.store(holds, Ordering::SeqCst);
        daemon.held.leaves.store(true, Ordering::SeqCst);
        let (control, spawn, reach) =
            launched_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        let control = Arc::new(control);
        // One more whole line of two bytes and its line feed.
        spawn.written.store(asks.len() as u64 + 4, Ordering::SeqCst);
        let sink = Arc::new(AnswersAtOnce::default());
        control
            .reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>)
            .unwrap();
        let lines = spawn.latest();
        lines.line(0, &asks);
        assert_eq!(told_of(&sink).0, 0);
        // The line that reaches the end is observed first, and the request after it.
        *daemon.next.lock().unwrap() = Some((1, Arc::clone(&control)));
        lines.line(asks.len() as u64 + 1, b"{}");
        assert!(daemon.next.lock().unwrap().is_none(), "another look came");
        assert_eq!(
            told_of(&sink).0,
            usize::from(holds),
            "Hive holds the call: {holds}"
        );
        assert_eq!(
            daemon.held.unasked.lock().unwrap().len(),
            usize::from(!holds)
        );
    }
}

/// The last turn of the session `NEW`, as Hive holds it.
fn last() -> TurnId {
    let session = SessionId::derived(&harness(), None, &id(NEW));
    TurnId::derived(session, &id("prompt-1"))
}

/// A context in which the session closes its request while the control looks at it.
#[derive(Default)]
struct Closes {
    held: HeldLater,
    /// The session that writes the line, in the next look.
    next: Mutex<Option<Arc<Recorder>>>,
}

impl Observing for Closes {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let next = self.next.lock().unwrap().take();
        if let Some(session) = next {
            session.write(&json!({
                "type": "user",
                "message": { "role": "user", "content": [
                    { "type": "tool_result", "tool_use_id": "toolu_1", "content": "" }
                ] },
            }));
        }
        self.held.with(observe);
    }

    fn unheard(&self) -> bool {
        self.held.unheard()
    }
}

/// A request that the session closes while the control looks at it is told to nobody any more, whether
/// the look finds its call or it is raised without it.
#[test]
fn a_request_that_closes_while_it_is_looked_at_is_not_told() {
    for held in [true, false] {
        let scratch = Scratch::new("control-closes");
        let daemon = Arc::new(Closes::default());
        let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        spawn.write(&can_use("req-1", "Bash", "toolu_1", &json!({})));
        let unheard = control.look_again(&|_| true);
        assert_eq!(unheard.len(), 1);
        daemon.held.holds.store(held, Ordering::SeqCst);
        *daemon.next.lock().unwrap() = Some(Arc::clone(&spawn));
        if held {
            control.look_again(&|_| true);
        } else {
            assert_eq!(control.raise(&unheard[0], last()), None);
        }
        assert!(daemon.next.lock().unwrap().is_none(), "no look was made");
        assert_eq!(told_of(&sink).0, 0, "the call was held: {held}");
        assert_eq!(control.look_again(&|_| true), []);
    }
}

/// A daemon whose log holds the handle `1` in place of the secrets `planted` and `hidden`, and nothing of a
/// line where it withholds every line.
#[derive(Default)]
struct Masks(HeldLater, AtomicBool);

impl Observing for Masks {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        self.0.with(observe);
    }

    fn read(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<Observed> {
        let masked = if self.1.load(Ordering::SeqCst) {
            "\"\"".to_owned()
        } else {
            self.masked(std::str::from_utf8(line).unwrap())
        };
        let mut observed = None;
        self.with(&mut |cx| observed = Some(observe(cx, masked.as_bytes())));
        observed
    }

    fn masked(&self, text: &str) -> String {
        text.replace("planted", "1").replace("hidden", "1")
    }

    fn unheard(&self) -> bool {
        self.0.unheard()
    }
}

/// What a line of the stream says is read as the context gives the line, whether the look finds its call or
/// it is raised without it, so that no secret of it reaches the sink but in the words, which the person is
/// shown past a door of their own. An answer names the call as the log does, and lets the call run that the
/// session asked for.
#[test]
fn a_request_is_told_as_the_context_reads_its_line_and_answered_as_the_session_asked() {
    for held in [true, false] {
        let scratch = Scratch::new("control-masks");
        let daemon = Arc::new(Masks::default());
        daemon.0.holds.store(held, Ordering::SeqCst);
        let spawn = Recorder::reporting(Some(VERSION));
        let control = control_seeing(
            &scratch,
            Arc::clone(&spawn) as Arc<dyn Spawn>,
            program(),
            &[Capability::AnswerPermission],
            daemon,
        );
        let sink = Arc::new(AnswersAtOnce::default());
        let given = Arc::clone(&sink) as Arc<dyn Sink>;
        let launched = control.launch(launch_in(&scratch), &token(VERSION), given);
        let reach = launched.unwrap().reach;
        let input = json!({ "command": "echo planted" });
        spawn.write(&can_use("req-1", "Bash", "toolu_planted", &input));
        if !held {
            let unheard = control.look_again(&|_| true);
            assert_eq!(unheard[0].call, "toolu_planted");
            assert_eq!(control.raise(&unheard[0], last()), Some(Raised::Named));
        }
        assert_eq!(told_of(&sink), (1, vec![input.to_string()]), "{held}");
        for event in sink
            .kept
            .lock()
            .unwrap()
            .iter()
            .flat_map(|said| &said.events)
        {
            let Data::PermissionRequested(requested) = &event.data else {
                continue;
            };
            assert_eq!(requested.harness_id, Some(id("toolu_1")), "{held}");
        }
        control
            .steer(&reach, yes("toolu_1"), &token(VERSION))
            .unwrap();
        let sent = spawn.seen().pop().unwrap();
        assert!(sent.contains("echo planted"), "{held}: {sent}");
        let again = control.steer(&reach, yes("toolu_1"), &token(VERSION));
        assert!(matches!(again, Err(ControlError::Gone)), "{held}");
    }
}

/// The reach of the session that [`read_in`] launches.
fn reach_of_the_session() -> Reach {
    let reach = json!({ "session": NEW, "version": VERSION, "process": "process-1" });
    Reach::new(reach.to_string())
}

/// A request that is told by a later look is told as the context reads its line then. An answer that did not
/// reach the session leaves it waiting under the name of the log.
#[test]
fn a_later_look_and_a_second_answer_go_by_the_name_of_the_log() {
    let scratch = Scratch::new("control-masks-later");
    let daemon = Arc::new(Masks::default());
    let given = Arc::clone(&daemon) as Arc<dyn Observing>;
    let (control, spawn, sink) = read_in(&scratch, given);
    spawn.write(&can_use("req-1", "Bash", "toolu_planted", &json!({})));
    assert_eq!(told_of(&sink).0, 0, "its call is not held yet");
    daemon.0.holds.store(true, Ordering::SeqCst);
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(told_of(&sink).0, 1);
    let events: Vec<Event> = (sink.kept.lock().unwrap().iter())
        .flat_map(|said| said.events.clone())
        .collect();
    assert!(!format!("{events:?}").contains("planted"), "{events:?}");
    let reach = reach_of_the_session();
    spawn.fail_next(std::io::ErrorKind::BrokenPipe, None);
    let first = control.steer(&reach, yes("toolu_1"), &token(VERSION));
    first.expect_err("the answer reaches the session");
    let second = control.steer(&reach, yes("toolu_1"), &token(VERSION));
    second.expect("the request still waits");
}

/// Of two calls that the log names alike neither is answered: which of them the person was shown is not known.
#[test]
fn an_answer_to_a_name_of_two_calls_reaches_neither() {
    let scratch = Scratch::new("control-masks-alike");
    let daemon = Arc::new(Masks::default());
    daemon.0.holds.store(true, Ordering::SeqCst);
    let (control, spawn, _sink) = read_in(&scratch, daemon);
    for (request, call) in [("req-1", "toolu_planted"), ("req-2", "toolu_hidden")] {
        spawn.write(&can_use(request, "Bash", call, &json!({})));
    }
    let answer = control.steer(&reach_of_the_session(), yes("toolu_1"), &token(VERSION));
    assert!(matches!(answer, Err(ControlError::Gone)));
}

/// A request of which the context leaves nothing is raised without the name of its call and says so: the
/// person learns that the session waits, and the log holds nothing of the line.
#[test]
fn a_request_that_the_context_withholds_is_raised_without_its_name() {
    let scratch = Scratch::new("control-masks-nothing");
    let daemon = Arc::new(Masks::default());
    daemon.1.store(true, Ordering::SeqCst);
    let (control, spawn, sink) = read_in(&scratch, daemon);
    spawn.write(&can_use(
        "req-1",
        "mcp__planted__read",
        "toolu_planted",
        &json!({}),
    ));
    let unheard = control.look_again(&|_| true);
    assert_eq!(control.raise(&unheard[0], last()), Some(Raised::Unread));
    let kept = sink.kept.lock().unwrap();
    let events: Vec<&Event> = kept.iter().flat_map(|said| &said.events).collect();
    assert_eq!(events.len(), 1);
    assert!(!format!("{events:?}").contains("planted"), "{events:?}");
}

/// Every line of the stream is read as the context gives it, and so is the version that the `init` states
/// beside each line after it: nothing that the sink takes of the `init`, of a denial and of a limit holds
/// the secret, and each line gives its events.
#[test]
fn an_init_a_denial_and_a_limit_are_told_as_the_context_reads_their_lines() {
    let scratch = Scratch::new("control-masks-every");
    let daemon = Arc::new(Masks::default());
    daemon.0.holds.store(true, Ordering::SeqCst);
    let (_control, spawn, sink) = read_in(&scratch, daemon);
    let mut starts = init(&scratch.0, "9.9.9-planted");
    starts["model"] = json!("planted-model");
    starts["tools"] = json!(["Bash", "mcp__planted__read"]);
    let denies = json!({
        "type": "system", "subtype": "permission_denied", "session_id": NEW,
        "tool_name": "Bash", "tool_use_id": "toolu_planted",
    });
    let limits = json!({ "type": "rate_limit_event", "rate_limit_info": {
        "status": "allowed", "rateLimitType": "planted_window", "utilization": 0.5,
        "resetsAt": 1_890_000_000,
    } });
    for line in [&starts, &denies, &limits] {
        spawn.write(line);
    }
    let kept = sink.kept.lock().unwrap();
    let kinds: Vec<Vec<String>> = (kept.iter())
        .map(|said| (said.events.iter().map(|event| event.data.name().to_owned())).collect())
        .collect();
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    for (kinds, kind) in kinds.iter().zip([
        "session.given",
        "permission.decided",
        "account.limit_observed",
    ]) {
        assert!(kinds.iter().any(|told| told == kind), "{kind}: {kinds:?}");
    }
    let told = format!("{kept:?}");
    assert!(told.contains("9.9.9-1"), "the version is stated: {told}");
    assert!(!told.contains("planted"), "{told}");
}

/// A request of a worker is raised under the worker, in the turn of the session, whether the request names it
/// or the line of its call, and by its name in the log.
#[test]
fn a_request_of_a_worker_is_raised_under_that_worker() {
    for by_its_call in [false, true] {
        let scratch = Scratch::new("control-worker-raised");
        let daemon = Arc::new(Masks::default());
        let (control, spawn, sink) = read_in(&scratch, daemon);
        let mut asks = can_use("req-1", "mcp__one__HALF", "toolu_1", &json!({}));
        if by_its_call {
            spawn.write(&calls(Some("worker-planted"), None, "toolu_1"));
        } else {
            asks["request"]["agent_id"] = json!("worker-planted");
        }
        // Half of a character, as JavaScript writes one that was cut.
        let asks = asks.to_string().replace("HALF", r"\ud83d");
        spawn.latest().line(0, asks.as_bytes());
        let unheard = control.look_again(&|_| true);
        assert_eq!(control.raise(&unheard[0], last()), Some(Raised::Named));
        let kept = sink.kept.lock().unwrap();
        let seen = &kept.last().unwrap().seen;
        assert_eq!(seen.len(), 1, "the session of the request is seen");
        let event = &kept.last().unwrap().events[0];
        let worker = AgentId::worker(event.session.unwrap(), &id("worker-1"));
        let of = (event.agent, event.turn);
        assert_eq!(of, (Some(worker), Some(last())), "{by_its_call}");
    }
}

/// A request whose call never reaches Hive, as where its hook failed, is raised without it: under the id
/// that a hook would give it, in the turn that Hive names, with the words of the stream, and once,
/// whatever comes later.
#[test]
fn a_request_whose_call_never_comes_is_raised_in_the_turn_that_runs() {
    let scratch = Scratch::new("control-unheld");
    let daemon = Arc::new(HeldLater::default());
    let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let waits = Unheard {
        session: id(NEW),
        call: "toolu_1".into(),
    };
    assert_eq!(control.raise(&waits, last()), None, "no request waits");
    let input = json!({ "command": "ls" });
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &input));
    assert_eq!(
        control.raise(&waits, last()),
        Some(Raised::Named),
        "look at raise in crates/hive-claude/src/launch/control.rs"
    );
    {
        let kept = sink.kept.lock().unwrap();
        let event = &kept.last().unwrap().events[0];
        assert_eq!(event.turn, Some(last()));
        assert_eq!(
            event.id,
            EventId::derived(&EventKey {
                session: event.session.unwrap(),
                kind: KindName::of::<permission::Requested>(),
                harness_id: id("toolu_1"),
            }),
            "keyed by the call, as the hooks key it"
        );
        assert!(event.agent.is_some() && event.run.is_some(), "{event:?}");
    }
    assert_eq!(told_of(&sink), (1, vec![input.to_string()]));
    daemon.holds.store(true, Ordering::SeqCst);
    assert_eq!(control.raise(&waits, last()), None, "it is raised twice");
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(told_of(&sink).0, 1);
}

/// A request that waits for an answer is told, whatever of its line does not read: an input nested too
/// deep or with a number past every bound, a tool that is empty, and an id or a tool that is too long. One whose call
/// or tool does not read names no call, so that no yes reaches what nobody could be shown.
#[test]
fn a_request_whose_line_does_not_read_whole_is_raised_too() {
    let long = "x".repeat(300);
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    for (tool, call, input, raised) in [
        (
            "Bash",
            "toolu_1",
            format!("{{\"in\":{deep}}}"),
            Raised::Named,
        ),
        (
            "Bash",
            "toolu_1",
            "{\"count\":1e400}".to_owned(),
            Raised::Named,
        ),
        (&long, "toolu_1", "{}".to_owned(), Raised::Unread),
        ("", "toolu_1", "{}".to_owned(), Raised::Unread),
        ("Bash", &long, "{}".to_owned(), Raised::Unread),
    ] {
        let scratch = Scratch::new("control-unread");
        let daemon = Arc::new(HeldLater::default());
        daemon.holds.store(true, Ordering::SeqCst);
        let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        let line = can_use("req-1", tool, call, &json!("the input")).to_string();
        let lines = spawn.latest();
        lines.line(0, line.replace("\"the input\"", &input).as_bytes());
        assert_eq!(told_of(&sink).0, 0, "{tool} {call} {input}");
        assert_eq!(daemon.unheard.load(Ordering::SeqCst), 1);
        let unheard = control.look_again(&|_| true);
        assert_eq!(unheard.len(), 1, "{tool} {call} {input}");
        assert_eq!(control.raise(&unheard[0], last()), Some(raised));
        assert_eq!(told_of(&sink), (1, vec![input.clone()]));
        let kept = sink.kept.lock().unwrap();
        let event = &kept.last().unwrap().events[0];
        let Data::PermissionRequested(asked) = &event.data else {
            panic!("another event: {event:?}");
        };
        let named = asked.harness_id.is_some();
        assert_eq!(named, raised == Raised::Named, "{event:?}");
    }
}

/// A request that lacks what an answer needs waits all the same, and is raised as one that does not read,
/// with all that its line says. Two that name no call wait beside each other, each until it is taken back.
#[test]
fn requests_that_name_no_call_wait_beside_each_other() {
    let scratch = Scratch::new("control-no-call");
    let daemon = Arc::new(HeldLater::default());
    let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let bare = |request: &str| {
        let mut asks = can_use(request, "Bash", "", &json!({}));
        let keys = asks["request"].as_object_mut().unwrap();
        keys.remove("tool_use_id").unwrap();
        asks
    };
    let asked = ["req-1", "req-2", "req-3"].map(bare);
    for line in &asked {
        spawn.write(line);
    }
    spawn.write(&json!({ "type": "control_cancel_request", "request_id": "req-2" }));
    let gone = daemon.unasked.lock().unwrap().clone();
    assert_eq!(
        gone.iter().map(|(_, names)| *names).collect::<Vec<_>>(),
        [false]
    );
    let unheard = control.look_again(&|_| true);
    assert_eq!(
        unheard.len(),
        2,
        "look at wait in crates/hive-claude/src/launch/control.rs"
    );
    for request in &unheard {
        assert_eq!(control.raise(request, last()), Some(Raised::Unread));
    }
    let (told, words) = told_of(&sink);
    let words: Vec<Value> = words
        .iter()
        .map(|words| serde_json::from_str(words).unwrap())
        .collect();
    assert_eq!(
        (told, words),
        (
            2,
            vec![asked[0]["request"].clone(), asked[2]["request"].clone()]
        )
    );
}

/// A request whose own id is no text takes no answer that Hive could give, so it is not told under its call,
/// though Hive holds the call: it is raised as one that does not read. It keeps its event where the stream is
/// read again, also later, and another request has another.
#[test]
fn a_request_whose_id_is_no_text_is_raised_as_one_event_however_often_it_is_read() {
    let raised = |request: u64, passed| {
        let scratch = Scratch::new("control-number");
        let daemon = Arc::new(HeldLater::default());
        daemon.holds.store(true, Ordering::SeqCst);
        daemon.passed.store(passed, Ordering::SeqCst);
        let (control, spawn, sink) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        let mut asks = can_use("req-1", "Bash", "toolu_1", &json!({}));
        asks["request_id"] = json!(request);
        spawn.write(&asks);
        assert_eq!(told_of(&sink).0, 0, "told as one that takes an answer");
        let unheard = control.look_again(&|_| true);
        assert_eq!(control.raise(&unheard[0], last()), Some(Raised::Unread));
        let kept = sink.kept.lock().unwrap();
        kept.last().unwrap().events[0].id
    };
    assert_eq!(
        raised(7, 0),
        raised(7, 60_000),
        "look at made_of in crates/hive-claude/src/launch/stream/mod.rs"
    );
    assert_ne!(raised(7, 0), raised(8, 0));
}

/// Where the reading of the past is given up, the context hears of each request that it held back, and of
/// none that closed before. None is told, since whether it still waits is not known.
#[test]
fn a_request_that_a_reading_held_back_as_it_was_given_up_is_heard_of() {
    let scratch = Scratch::new("control-given-up");
    let daemon = Arc::new(HeldLater::default());
    daemon.holds.store(true, Ordering::SeqCst);
    let (control, spawn, reach) = launched_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    spawn.written.store(100_000, Ordering::SeqCst);
    let sink = Arc::new(AnswersAtOnce::default());
    control
        .reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>)
        .unwrap();
    for line in [
        can_use("req-1", "Bash", "toolu_1", &json!({})),
        can_use("req-2", "Bash", "toolu_2", &json!({})),
        json!({ "type": "control_cancel_request", "request_id": "req-1" }),
    ] {
        spawn.write(&line);
    }
    spawn.latest().left();
    let left = Unheard {
        session: id(NEW),
        call: "toolu_2".into(),
    };
    assert_eq!(*daemon.left.lock().unwrap(), [left]);
    assert_eq!(daemon.unasked.lock().unwrap().len(), 1);
    assert_eq!(control.look_again(&|_| true), []);
    assert_eq!(told_of(&sink).0, 0);
}

/// The context hears of a request of which nobody was told where the session is stopped, and where the
/// context has none looked at again, as for a stream whose session nobody can answer any more.
#[test]
fn a_request_that_a_stop_or_its_context_leaves_is_heard_of() {
    for leaves in [true, false] {
        let scratch = Scratch::new("control-left");
        let daemon = Arc::new(HeldLater::default());
        daemon.leaves.store(leaves, Ordering::SeqCst);
        let spawn = Recorder::reporting(Some(VERSION));
        let control = control_seeing(
            &scratch,
            Arc::clone(&spawn) as Arc<dyn Spawn>,
            program(),
            &[Capability::AnswerPermission],
            Arc::clone(&daemon) as Arc<dyn Observing>,
        );
        let tested = token(VERSION);
        let launched = control.launch(launch_in(&scratch), &tested, Arc::new(Nowhere));
        spawn.write(&can_use("req-1", "Bash", "toolu_1", &json!({})));
        assert_eq!(daemon.unasked.lock().unwrap().len(), usize::from(leaves));
        control.stop(&launched.unwrap().reach, &tested).unwrap();
        assert_eq!(
            daemon.unasked.lock().unwrap().len(),
            1,
            "it leaves it: {leaves}"
        );
    }
}

/// The id of another session, which a second launch on the same control names.
const OTHER: &str = "3c9a6b2e-8f14-4d07-b5e2-9a1c7d3f0e64";

/// An answer reaches only the requests of its own session: with two sessions launched on one
/// control, a yes that names a call waiting in the first, under the reach of the second, sends
/// nothing and is `Gone`, and under the reach of the first it is sent.
#[test]
fn an_answer_reaches_only_the_requests_of_its_own_session() {
    let scratch = Scratch::new("control-two-sessions");
    let (control, spawn, tested, first) = answering(&scratch);
    let of_first = spawn.latest();
    let mut launch = launch_in(&scratch);
    launch.harness_id = Some(id(OTHER));
    let second = control
        .launch(launch, &tested, Arc::new(Nowhere))
        .unwrap()
        .reach;
    write_to(
        &of_first,
        &can_use("req-1", "Bash", "toolu_1", &json!({ "command": "ls" })),
    );
    let before = spawn.seen().len();
    assert!(
        matches!(
            control.steer(&second, yes("toolu_1"), &tested),
            Err(ControlError::Gone)
        ),
        "the call waits in another session: look at take in crates/hive-claude/src/launch/control.rs"
    );
    assert_eq!(
        spawn.seen().len(),
        before,
        "an answer under the reach of another session sends nothing"
    );
    control.steer(&first, yes("toolu_1"), &tested).unwrap();
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-1"
    );
}

/// Where the line of an answer does not reach the session, the answer fails and its request
/// waits again: a second answer goes out under the same `request_id`.
#[test]
fn an_answer_whose_line_fails_leaves_its_request_waiting() {
    let scratch = Scratch::new("control-answer-fails");
    let (control, spawn, tested, reach) = answering(&scratch);
    spawn.write(&can_use(
        "req-1",
        "Bash",
        "toolu_1",
        &json!({ "command": "ls" }),
    ));
    // A pipe that broke tells as little of the line as a write that the system refused.
    for kind in [std::io::ErrorKind::Other, std::io::ErrorKind::BrokenPipe] {
        spawn.fail_next(kind, None);
        let failed = control.steer(&reach, no("toolu_1"), &tested);
        assert!(
            matches!(failed, Err(ControlError::Harness(_))),
            "{failed:?}"
        );
    }
    let before = spawn.seen().len();
    control.steer(&reach, yes("toolu_1"), &tested).expect(
        "the request waits again: look at answer in crates/hive-claude/src/launch/control.rs",
    );
    let again = sent(&spawn.seen()[before]);
    assert_eq!(again["response"]["request_id"], "req-1");
    assert_eq!(again["response"]["response"]["behavior"], "allow");
}

/// A session that closed the request while the line of its answer failed asks for it no longer, and
/// one that asked for the call again meanwhile takes the answer under its new request.
#[test]
fn a_request_that_the_session_closed_while_its_answer_failed_waits_no_longer() {
    let scratch = Scratch::new("control-answer-closed");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "ls" });
    let asked = |request: &str| can_use(request, "Bash", "toolu_1", &command);
    spawn.write(&asked("req-1"));
    let cancelled = json!({ "type": "control_cancel_request", "request_id": "req-1" });
    spawn.fail_next(std::io::ErrorKind::TimedOut, Some(cancelled));
    assert!(control.steer(&reach, no("toolu_1"), &tested).is_err());
    let before = spawn.seen().len();
    assert!(
        matches!(
            control.steer(&reach, no("toolu_1"), &tested),
            Err(ControlError::Gone)
        ),
        "a request that the session closed waits again: look at settle in crates/hive-claude/src/launch/control.rs"
    );
    assert_eq!(spawn.seen().len(), before, "it is sent");

    spawn.write(&asked("req-2"));
    spawn.fail_next(std::io::ErrorKind::TimedOut, Some(asked("req-3")));
    assert!(control.steer(&reach, no("toolu_1"), &tested).is_err());
    let before = spawn.seen().len();
    control.steer(&reach, no("toolu_1"), &tested).unwrap();
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-3"
    );
}

/// A call that the session asks for again while the answer to its first request is on its way waits
/// under the new request, which that answer does not close.
#[test]
fn an_answer_closes_no_request_that_the_session_made_meanwhile() {
    let scratch = Scratch::new("control-answer-meanwhile");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "ls" });
    let asked = |request: &str| can_use(request, "Bash", "toolu_1", &command);
    spawn.write(&asked("req-1"));
    spawn.write_during_next(asked("req-2"));
    control.steer(&reach, no("toolu_1"), &tested).unwrap();
    let before = spawn.seen().len();
    control.steer(&reach, no("toolu_1"), &tested).expect(
        "the new request waits: look at settle in crates/hive-claude/src/launch/control.rs",
    );
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-2"
    );
}

/// A second answer to a request while the first is on its way sends nothing and is `Gone`.
#[test]
fn a_second_answer_while_the_first_is_on_its_way_sends_nothing() {
    let scratch = Scratch::new("control-answer-twice");
    let (control, spawn, tested, reach) = answering(&scratch);
    spawn.write(&can_use(
        "req-1",
        "Bash",
        "toolu_1",
        &json!({ "command": "ls" }),
    ));
    let before = spawn.seen().len();
    let control = Arc::new(control);
    let (tells, told) = mpsc::channel();
    let second = (Arc::clone(&control), reach.clone(), tested.clone());
    *spawn.meanwhile.lock().unwrap() = Some(Box::new(move || {
        let (control, reach, tested) = second;
        let answered = control.steer(&reach, no("toolu_1"), &tested);
        let _ = tells.send(matches!(answered, Err(ControlError::Gone)));
    }));
    control.steer(&reach, yes("toolu_1"), &tested).unwrap();
    assert_eq!(
        (told.try_recv(), spawn.seen().len() - before),
        (Ok(true), 1),
        "look at take in crates/hive-claude/src/launch/control.rs"
    );
}

/// The end of the main thread's turn closes what that thread asked. What a worker asked, which the
/// request names, waits on and takes its answer.
#[test]
fn a_result_closes_what_the_main_thread_asked_and_not_what_a_worker_asked() {
    let scratch = Scratch::new("control-worker");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "ls" });
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &command));
    let mut worker = can_use("req-2", "Bash", "toolu_2", &command);
    worker["request"]["agent_id"] = json!("a1b2c3d4");
    spawn.write(&worker);
    spawn.write(&result());
    assert!(matches!(
        control.steer(&reach, yes("toolu_1"), &tested),
        Err(ControlError::Gone)
    ));
    let before = spawn.seen().len();
    control.steer(&reach, yes("toolu_2"), &tested).expect(
        "the request of a worker waits on: look at Waits::Ended in crates/hive-claude/src/launch/control.rs",
    );
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-2"
    );
}

/// How the control learns that a worker asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NamedBy {
    /// The request itself, as the types of the harness say.
    Request,
    /// The line of the call, before the request or after it.
    Call,
    CallAfter,
    /// The hook of the call, before the request or after it.
    Hook,
    HookAfter,
}

const NAMED: [NamedBy; 5] = [
    NamedBy::Request,
    NamedBy::Call,
    NamedBy::CallAfter,
    NamedBy::Hook,
    NamedBy::HookAfter,
];

/// The id of the worker of [`WorkerAsked`] and of the call that started it.
const WORKER: &str = "a1b2c3d4";
const STARTED: &str = "toolu_start";

/// Hive holds the call `toolu_1` of the session `NEW` once the hook of it came, as the call of the worker
/// [`WORKER`], or as one of the main thread.
#[derive(Default)]
struct WorkerAsked {
    came: AtomicBool,
    of_the_main: bool,
}

impl Known for WorkerAsked {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        HookAsked.session(harness_id)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        true
    }

    fn standing(&self, session: SessionId) -> hive_adapter::Standing {
        let tree = HookAsked::tree();
        if session != tree.session || !self.came.load(Ordering::SeqCst) {
            return hive_adapter::Standing::default();
        }
        let agent = if self.of_the_main {
            tree.agent
        } else {
            AgentId::worker(session, &id(WORKER))
        };
        let call = OpenCall::new(Some(id("toolu_1")), id("Bash"), agent, last());
        hive_adapter::Standing::new(vec![call], vec![])
    }
}

impl Observing for WorkerAsked {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).unwrap();
        observe(&Cx::new(
            NodeId::new(at, [7; RANDOM_BYTES]),
            &SimulatedClock::new(at),
            &SeededEntropy::new(7),
            self,
        ));
    }

    fn unheard(&self) -> bool {
        true
    }
}

/// The message of the worker `worker`, which the call `started` started, that makes the call `call`.
fn calls(worker: Option<&str>, started: Option<&str>, call: &str) -> Value {
    json!({
        "type": "assistant",
        "session_id": NEW,
        "agent_id": worker,
        "parent_tool_use_id": started,
        "message": { "role": "assistant", "content": [
            { "type": "tool_use", "id": call, "name": "Bash", "input": { "command": "ls" } },
        ] },
    })
}

/// The `can_use_tool` of the call `call`, under the request `request`, which names the worker `worker`.
fn worker_asks(request: &str, call: &str, worker: &str) -> Value {
    let mut asks = can_use(request, "Bash", call, &json!({ "command": "ls" }));
    asks["request"]["agent_id"] = json!(worker);
    asks
}

/// The session `NEW` in which the worker [`WORKER`] asks for the call `toolu_1` under the request `req-1`, and
/// the control learns that it is a worker's as `named` says.
fn asked_by_a_worker(
    scratch: &Scratch,
    named: NamedBy,
) -> (ClaudeControl, Arc<Recorder>, Arc<AnswersAtOnce>) {
    let daemon = Arc::new(WorkerAsked::default());
    let (control, spawn, sink) = read_in(scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let mut asks = worker_asks("req-1", "toolu_1", WORKER);
    if named != NamedBy::Request {
        asks["request"].as_object_mut().unwrap().remove("agent_id");
    }
    let call = calls(Some(WORKER), Some(STARTED), "toolu_1");
    daemon.came.store(named == NamedBy::Hook, Ordering::SeqCst);
    if named == NamedBy::Call {
        spawn.write(&call);
    }
    spawn.write(&asks);
    if named == NamedBy::CallAfter {
        spawn.write(&call);
    }
    if named == NamedBy::HookAfter {
        daemon.came.store(true, Ordering::SeqCst);
        assert_eq!(control.look_again(&|_| true), []);
    }
    // The call stands no longer once its turn ended.
    daemon.came.store(false, Ordering::SeqCst);
    (control, spawn, sink)
}

/// Whether the yes to the call `call` goes to the session `NEW` now, under the request `request` and with
/// no other line. Where it does not, it is `Gone` and nothing is sent.
fn reaches(control: &ClaudeControl, spawn: &Recorder, call: &str, request: &str) -> bool {
    let before = spawn.seen().len();
    let answered = control.steer(&reach_of_the_session(), yes(call), &token(VERSION));
    let seen = spawn.seen();
    match answered {
        Ok(_) => {
            let [line] = &seen[before..] else {
                panic!("one line is sent: {seen:?}");
            };
            assert_eq!(sent(line)["response"]["request_id"], request);
            true
        }
        Err(ControlError::Gone) => {
            assert_eq!(seen.len(), before, "nothing is sent");
            false
        }
        Err(error) => panic!("{error:?}"),
    }
}

/// The two lines in which a session says that the task `task` ended, each on its own.
fn ends(task: &str, started: &str, run: &str) -> [Value; 2] {
    let of = |subtype: &str, more: (&str, Value)| {
        json!({
            "type": "system", "subtype": subtype, "session_id": NEW,
            "task_id": task, "run_id": run, more.0: more.1,
        })
    };
    let mut told = of("task_notification", ("status", json!("completed")));
    told["tool_use_id"] = json!(started);
    let patch = json!({ "status": "completed" });
    [of("task_updated", ("patch", patch)), told]
}

/// The answer to the request `request`, as the session writes it: to an interrupt, or to a request of its own as it
/// comes back.
fn answered(request: &str, subtype: &str) -> Value {
    json!({
        "type": "control_response",
        "response": { "subtype": subtype, "request_id": request, "response": {} },
    })
}

/// Interrupts the session `NEW` through the control, and gives its answer, which it has not written yet.
fn interrupted(control: &ClaudeControl, spawn: &Recorder, subtype: &str) -> Value {
    let reach = reach_of_the_session();
    control
        .steer(&reach, Steer::Interrupt, &token(VERSION))
        .unwrap();
    let asked = sent(&spawn.seen().pop().unwrap());
    assert_eq!(asked["request"]["subtype"], "interrupt", "{asked}");
    answered(asked["request_id"].as_str().unwrap(), subtype)
}

/// What a worker in the background asked waits over the end of every turn of the main thread, whichever way the
/// control learns that it is a worker's, and the yes goes to that request once.
#[test]
fn what_a_worker_asked_outlives_every_turn_of_the_main_thread() {
    for named in NAMED {
        for turns in [0, 1, 2, 40] {
            let scratch = Scratch::new("control-worker-turns");
            let (control, spawn, _sink) = asked_by_a_worker(&scratch, named);
            for _ in 0..turns {
                spawn.write(&result());
            }
            assert!(
                reaches(&control, &spawn, "toolu_1", "req-1"),
                "{named:?}, {turns} turns: look at Waits::Ended in crates/hive-claude/src/launch/control.rs"
            );
            assert!(!reaches(&control, &spawn, "toolu_1", "req-1"), "{named:?}");
        }
    }
}

/// The call that Hive holds as one of the main thread, or of which nobody says whose it is, closes with the turn.
#[test]
fn what_the_main_thread_asked_ends_with_its_turn_though_hive_holds_its_call() {
    for came in [true, false] {
        let scratch = Scratch::new("control-main-held");
        let daemon = Arc::new(WorkerAsked {
            came: AtomicBool::new(came),
            of_the_main: true,
        });
        let (control, spawn, _sink) = read_in(&scratch, daemon);
        spawn.write(&calls(None, None, "toolu_1"));
        spawn.write(&can_use("req-1", "Bash", "toolu_1", &json!({})));
        spawn.write(&result());
        assert!(!reaches(&control, &spawn, "toolu_1", "req-1"), "{came}");
    }
}

/// What ends the request of a worker: its call ran or was refused, the harness took the request back, the
/// worker ended without an answer, the session was interrupted, or it was stopped. No yes goes out after any of
/// them, also not where the turn of the main thread ended before.
#[test]
fn what_a_worker_asked_ends_with_its_call_its_worker_and_its_session() {
    enum Ends {
        By(Value),
        Interrupt,
        Stop,
    }
    let mut lines = vec![
        json!({ "type": "user", "agent_id": WORKER, "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "toolu_1", "content": "" }
        ] } }),
        json!({ "type": "system", "subtype": "permission_denied", "tool_use_id": "toolu_1" }),
        json!({ "type": "control_cancel_request", "request_id": "req-1" }),
    ];
    lines.extend(ends(WORKER, STARTED, "run-1"));
    let mut all: Vec<Ends> = lines.into_iter().map(Ends::By).collect();
    all.extend([Ends::Interrupt, Ends::Stop]);
    for named in NAMED {
        for (n, ends) in all.iter().enumerate() {
            for turns in [0, 1] {
                let scratch = Scratch::new("control-worker-ends");
                let (control, spawn, _sink) = asked_by_a_worker(&scratch, named);
                for _ in 0..turns {
                    spawn.write(&result());
                }
                match ends {
                    Ends::By(line) => spawn.write(line),
                    Ends::Interrupt => spawn.write(&interrupted(&control, &spawn, "success")),
                    Ends::Stop => control
                        .stop(&reach_of_the_session(), &token(VERSION))
                        .unwrap(),
                }
                assert!(
                    !reaches(&control, &spawn, "toolu_1", "req-1"),
                    "{named:?}, {turns} turns, the end {n}: look at wait in crates/hive-claude/src/launch/control.rs"
                );
            }
        }
    }
}

/// Of two workers and the main thread that ask at once, the end of the turn closes what the main thread asked, and
/// the end of a worker what that worker asked, whether the line names it by its id or by the call that
/// started it, and whatever the line of the call says of the worker beside the request.
#[test]
fn each_of_two_workers_and_the_main_thread_ends_what_it_asked_itself() {
    /// What the line of a call says of the worker that makes it, beside the call that started it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Says {
        Worker,
        Nothing,
        NoLine,
    }
    let [updated, notified] = ends(WORKER, STARTED, "run-1");
    let mut only_its_call = notified.clone();
    only_its_call["task_id"] = json!(null);
    for (says, end) in [
        (Says::Worker, &updated),
        (Says::Worker, &notified),
        (Says::Worker, &only_its_call),
        (Says::Nothing, &updated),
        (Says::Nothing, &only_its_call),
        (Says::NoLine, &updated),
        (Says::NoLine, &notified),
    ] {
        let scratch = Scratch::new("control-two-workers");
        let (control, spawn, _sink) = read_in(&scratch, Arc::new(Standing));
        for (n, worker, started) in [(1, WORKER, STARTED), (2, "e5f6a7b8", "toolu_other")] {
            let call = format!("toolu_{n}");
            let named = (says == Says::Worker).then_some(worker);
            if says != Says::NoLine {
                spawn.write(&calls(named, Some(started), &call));
            }
            spawn.write(&worker_asks(&format!("req-{n}"), &call, worker));
        }
        spawn.write(&calls(None, None, "toolu_3"));
        spawn.write(&can_use("req-3", "Bash", "toolu_3", &json!({})));
        spawn.write(end);
        let reaches = |n: u8| {
            let (call, request) = (format!("toolu_{n}"), format!("req-{n}"));
            reaches(&control, &spawn, &call, &request)
        };
        assert!(!reaches(1), "{says:?}: {end}");
        assert!(reaches(3), "{says:?}: {end}");
        spawn.write(&can_use("req-4", "Bash", "toolu_4", &json!({})));
        spawn.write(&result());
        assert!(!reaches(4), "{says:?}: {end}");
        assert!(reaches(2), "{says:?}: {end}");
    }
}

/// Two workers that one call started end each on its own, whichever way the control knows the one that asks.
#[test]
fn two_workers_of_one_start_end_each_on_its_own() {
    const OTHER_WORKER: &str = "e5f6a7b8";
    for named in NAMED {
        for (ended, waits) in [(OTHER_WORKER, true), (WORKER, false)] {
            for line in ends(ended, STARTED, "run-1") {
                let scratch = Scratch::new("control-one-start");
                let (control, spawn, _sink) = asked_by_a_worker(&scratch, named);
                // The line of the call may come at any time, and names no worker here where the hook did.
                if matches!(named, NamedBy::Hook | NamedBy::HookAfter) {
                    spawn.write(&calls(None, Some(STARTED), "toolu_1"));
                }
                spawn.write(&line);
                assert_eq!(
                    reaches(&control, &spawn, "toolu_1", "req-1"),
                    waits,
                    "{named:?}: {line}: look at is_of in crates/hive-claude/src/launch/control.rs"
                );
            }
        }
    }
}

/// A line that says the end of an earlier run of a worker closes nothing that the run after it asked, whatever their
/// ids are, and the end of that run closes it. The end of a run is said twice, and a run is forgotten by it.
#[test]
fn the_end_of_an_earlier_run_closes_nothing_of_the_run_after_it() {
    let starts = |run: &str| {
        json!({
            "type": "system", "subtype": "task_started", "task_type": "local_agent",
            "task_id": WORKER, "run_id": run,
        })
    };
    // The id of a run holds the time by the clock of the harness, which can be set back.
    for [first, second, third] in [["run-1", "run-2", "run-3"], ["run-3", "run-2", "run-1"]] {
        let scratch = Scratch::new("control-worker-runs");
        let (control, spawn, _sink) = read_in(&scratch, Arc::new(Standing));
        spawn.write(&starts(first));
        spawn.write(&starts(second));
        spawn.write(&worker_asks("req-1", "toolu_1", WORKER));
        for late in ends(WORKER, STARTED, first) {
            spawn.write(&late);
        }
        assert!(
            reaches(&control, &spawn, "toolu_1", "req-1"),
            "{first}: look at ends in crates/hive-claude/src/launch/control.rs"
        );
        for (n, end) in ends(WORKER, STARTED, second).iter().enumerate() {
            let (request, call) = (format!("req-a{n}"), format!("toolu_a{n}"));
            spawn.write(&worker_asks(&request, &call, WORKER));
            spawn.write(end);
            assert!(!reaches(&control, &spawn, &call, &request), "{end}");
        }
        // The start of the third run is not told, as where its line did not read.
        spawn.write(&worker_asks("req-2", "toolu_2", WORKER));
        spawn.write(&ends(WORKER, STARTED, third)[0]);
        assert!(!reaches(&control, &spawn, "toolu_2", "req-2"), "{third}");
    }
}

/// The session writes back each answer that it is given. That closes no other request, also none that asked for the
/// same call since, and an answer under an id that nobody here gave closes nothing.
#[test]
fn an_answer_that_comes_back_closes_no_other_request() {
    for says in [yes as fn(&str) -> Steer, no] {
        let scratch = Scratch::new("control-comes-back");
        let (control, spawn, _sink) = read_in(&scratch, Arc::new(Standing));
        let reach = reach_of_the_session();
        spawn.write(&can_use("req-1", "Bash", "toolu_1", &json!({})));
        spawn.write(&can_use("req-2", "Bash", "toolu_2", &json!({})));
        spawn.write(&worker_asks("req-3", "toolu_3", WORKER));
        control
            .steer(&reach, says("toolu_1"), &token(VERSION))
            .unwrap();
        let back = sent(&spawn.seen().pop().unwrap());
        assert_eq!(back["type"], "control_response", "{back}");
        // The same call asks again before the answer comes back.
        spawn.write(&can_use("req-4", "Bash", "toolu_1", &json!({})));
        spawn.write(&back);
        for unknown in ["hive-1", "hive-0123456789abcdef-1", "req-9", ""] {
            spawn.write(&answered(unknown, "success"));
        }
        for (request, call) in [
            ("req-4", "toolu_1"),
            ("req-2", "toolu_2"),
            ("req-3", "toolu_3"),
        ] {
            assert!(
                reaches(&control, &spawn, call, request),
                "{call} waits no longer: look at Waits::Answered in crates/hive-claude/src/launch/control.rs"
            );
        }
    }
}

/// A daemon that starts again finds in the stream which requests were answered: it tells none of those, and says so
/// to its context once. What waits beside them waits on, over an interrupt that an earlier control asked for as
/// well. An answer that is given again goes to whoever keeps the session, who knows which one it was given.
#[test]
fn a_daemon_that_starts_again_tells_no_request_that_was_answered() {
    let scratch = Scratch::new("control-answered-before");
    let daemon = Arc::new(HeldLater::default());
    let (control, spawn, _) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
    let past = [
        worker_asks("req-1", "toolu_1", WORKER),
        worker_asks("req-2", "toolu_2", WORKER),
        answered("hive-0123456789abcdef-1", "success"),
        answered("req-1", "success"),
        result(),
    ]
    .map(|line| serde_json::to_vec(&line).unwrap());
    let end: usize = past.iter().map(|line| line.len() + 1).sum();
    spawn.written.store(end as u64, Ordering::SeqCst);
    control
        .reattach(&reach_of_the_session(), Arc::new(Nowhere))
        .unwrap();
    let (lines, mut at) = (spawn.latest(), 0);
    for line in &past {
        lines.line(at, line);
        at += line.len() as u64 + 1;
    }
    let waits: Vec<String> = (control.look_again(&|_| true).into_iter())
        .map(|unheard| unheard.call)
        .collect();
    assert_eq!(waits, ["toolu_2"]);
    let answered = Unheard {
        session: id(NEW),
        call: "toolu_1".into(),
    };
    assert_eq!(*daemon.unasked.lock().unwrap(), [(answered, true)]);
    for n in [1, 2] {
        let (call, request) = (format!("toolu_{n}"), format!("req-{n}"));
        assert!(reaches(&control, &spawn, &call, &request), "{call}");
    }
}

/// Who made a call is held no longer than the call can ask: until it ran, its worker ended, or the session was
/// interrupted.
#[test]
fn who_made_a_call_is_forgotten_with_the_call() {
    let ran = json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "toolu_1", "content": "" }
    ] } });
    let [ended, _] = ends(WORKER, STARTED, "run-1");
    for line in [Some(ran), Some(ended), None] {
        let scratch = Scratch::new("control-worker-forgotten");
        let (control, spawn, _sink) = read_in(&scratch, Arc::new(Standing));
        spawn.write(&calls(Some(WORKER), Some(STARTED), "toolu_1"));
        let line = line.unwrap_or_else(|| interrupted(&control, &spawn, "success"));
        spawn.write(&line);
        spawn.write(&can_use("req-1", "Bash", "toolu_1", &json!({})));
        spawn.write(&result());
        assert!(!reaches(&control, &spawn, "toolu_1", "req-1"), "{line}");
    }
}

/// An interrupt that the session refused closes nothing, and one that it did closes nothing that is asked after it.
#[test]
fn an_interrupt_closes_what_was_asked_before_it_and_only_where_it_was_done() {
    let scratch = Scratch::new("control-worker-interrupt");
    let (control, spawn, _sink) = read_in(&scratch, Arc::new(Standing));
    spawn.write(&worker_asks("req-1", "toolu_1", WORKER));
    spawn.write(&interrupted(&control, &spawn, "error"));
    assert!(reaches(&control, &spawn, "toolu_1", "req-1"), "refused");

    spawn.write(&worker_asks("req-2", "toolu_2", WORKER));
    spawn.write(&can_use("req-3", "Bash", "toolu_3", &json!({})));
    spawn.write(&interrupted(&control, &spawn, "success"));
    assert!(!reaches(&control, &spawn, "toolu_2", "req-2"), "the worker");
    assert!(!reaches(&control, &spawn, "toolu_3", "req-3"), "the main");
    spawn.write(&worker_asks("req-4", "toolu_4", WORKER));
    spawn.write(&result());
    assert!(reaches(&control, &spawn, "toolu_4", "req-4"), "asked after");
}

/// A daemon that starts again reads the stream from its start. What a worker asked before turns that ended is
/// told once more at the end of that stream and takes the yes, also where only the line of its call names the
/// worker, and what the worker did not wait for any more is told to nobody.
#[test]
fn a_daemon_that_starts_again_finds_what_a_worker_asked_before_the_turn_ended() {
    for (named, ended) in [
        (NamedBy::Request, false),
        (NamedBy::Call, false),
        (NamedBy::CallAfter, false),
        (NamedBy::Call, true),
    ] {
        let scratch = Scratch::new("control-worker-again");
        let daemon = Arc::new(HeldLater::default());
        let (control, spawn, _) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        let mut asks = worker_asks("req-1", "toolu_1", WORKER);
        let call = calls(Some(WORKER), Some(STARTED), "toolu_1");
        let mut past = match named {
            NamedBy::Request => vec![asks],
            by => {
                asks["request"].as_object_mut().unwrap().remove("agent_id");
                let mut lines = vec![call, asks];
                if by == NamedBy::CallAfter {
                    lines.reverse();
                }
                lines
            }
        };
        past.extend([result(), result()]);
        if ended {
            past.push(ends(WORKER, STARTED, "run-1")[0].clone());
        }
        let past: Vec<Vec<u8>> = (past.iter())
            .map(|line| serde_json::to_vec(line).unwrap())
            .collect();
        let end: usize = past.iter().map(|line| line.len() + 1).sum();
        spawn.written.store(end as u64, Ordering::SeqCst);
        let sink = Arc::new(AnswersAtOnce::default());
        control
            .reattach(&reach_of_the_session(), Arc::clone(&sink) as Arc<dyn Sink>)
            .unwrap();
        let (lines, mut at) = (spawn.latest(), 0);
        for line in &past {
            lines.line(at, line);
            at += line.len() as u64 + 1;
        }
        let unheard = control.look_again(&|_| true);
        assert_eq!(unheard.len(), usize::from(!ended), "{named:?}");
        for unheard in &unheard {
            assert_eq!(control.raise(unheard, last()), Some(Raised::Named));
        }
        assert_eq!(told_of(&sink).0, usize::from(!ended), "{named:?}");
        spawn.write(&result());
        assert_eq!(
            reaches(&control, &spawn, "toolu_1", "req-1"),
            !ended,
            "{named:?}"
        );
    }
}

/// The request of the past whose call Hive holds as that of a worker is one of that worker, also where the hook of
/// the call comes between the line of the request and the end of that past.
#[test]
fn a_request_of_the_past_is_the_worker_s_whose_call_hive_holds() {
    let asks = can_use("req-1", "Bash", "toolu_1", &json!({ "command": "ls" }));
    let past = [asks, answered("req-9", "success")].map(|line| serde_json::to_vec(&line).unwrap());
    let end: usize = past.iter().map(|line| line.len() + 1).sum();
    for held_first in [true, false] {
        let scratch = Scratch::new("control-worker-past");
        let daemon = Arc::new(WorkerAsked::default());
        let (control, spawn, _) = read_in(&scratch, Arc::clone(&daemon) as Arc<dyn Observing>);
        spawn.written.store(end as u64, Ordering::SeqCst);
        daemon.came.store(held_first, Ordering::SeqCst);
        let sink = Arc::new(AnswersAtOnce::default());
        let given = Arc::clone(&sink) as Arc<dyn Sink>;
        control.reattach(&reach_of_the_session(), given).unwrap();
        let (lines, mut at) = (spawn.latest(), 0);
        for line in &past {
            assert_eq!(told_of(&sink).0, 0, "{held_first}: the past goes on");
            lines.line(at, line);
            at += line.len() as u64 + 1;
            daemon.came.store(true, Ordering::SeqCst);
        }
        assert_eq!(told_of(&sink).0, 1, "{held_first}");
        spawn.write(&result());
        assert!(
            reaches(&control, &spawn, "toolu_1", "req-1"),
            "{held_first}: look at caught_up in crates/hive-claude/src/launch/control.rs"
        );
    }
}

/// A call whose input holds half of a character waits as any other, and a yes lets it run with the
/// input that the session wrote, the half in it.
#[test]
fn a_yes_to_a_call_with_half_a_character_sends_its_input_as_it_came() {
    let scratch = Scratch::new("control-half");
    let (control, spawn, tested, reach) = answering(&scratch);
    let asked = can_use(
        "req-1",
        "Bash",
        "toolu_1",
        &json!({ "command": "ls # HALF" }),
    );
    let asked = asked.to_string().replace("HALF", "\\ud83d");
    spawn.latest().line(0, asked.as_bytes());
    let before = spawn.seen().len();
    control.steer(&reach, yes("toolu_1"), &tested).unwrap();
    let seen = spawn.seen();
    assert_eq!(seen.len(), before + 1, "the yes is sent");
    let input = r#""updatedInput":{"command":"ls # \ud83d"}"#;
    assert!(seen[before].contains(input), "{}", seen[before]);
}

/// A stop drops what waits in the session, the harness's cancel takes back the request under its
/// `request_id`, and a request without its input waits for no answer: an answer to any of them
/// sends nothing and is `Gone`, while what still waits is answered.
#[test]
fn a_stop_a_cancel_and_a_request_without_its_input_leave_nothing_to_answer() {
    let scratch = Scratch::new("control-dropped");
    let (control, spawn, tested, reach) = answering(&scratch);
    let command = json!({ "command": "ls" });
    spawn.write(&can_use("req-1", "Bash", "toolu_1", &command));
    spawn.write(&can_use("req-2", "Bash", "toolu_2", &command));
    let mut bare = can_use("req-3", "Bash", "toolu_3", &command);
    bare["request"].as_object_mut().unwrap().remove("input");
    spawn.write(&bare);
    spawn.write(&json!({ "type": "control_cancel_request", "request_id": "req-1" }));
    let before = spawn.seen().len();
    for call in ["toolu_1", "toolu_3"] {
        assert!(
            matches!(
                control.steer(&reach, yes(call), &tested),
                Err(ControlError::Gone)
            ),
            "{call} waits for no answer"
        );
    }
    assert_eq!(spawn.seen().len(), before, "nothing is sent");
    control.steer(&reach, yes("toolu_2"), &tested).unwrap();
    assert_eq!(
        sent(&spawn.seen()[before])["response"]["request_id"],
        "req-2"
    );

    spawn.write(&can_use("req-4", "Bash", "toolu_4", &command));
    control.stop(&reach, &tested).unwrap();
    let stopped = spawn.seen().len();
    assert!(
        matches!(
            control.steer(&reach, yes("toolu_4"), &tested),
            Err(ControlError::Gone)
        ),
        "a stop drops what waits: look at stop in crates/hive-claude/src/launch/control.rs"
    );
    assert_eq!(
        spawn.seen().len(),
        stopped,
        "nothing is sent after the stop"
    );
}

// The carry-over and the rendering of a launch.

/// The MCP configuration of connectors that names one server.
const CONNECTORS: &str = r#"{"mcpServers":{"tickets":{"command":"tickets-server"}}}"#;

/// The connectors of the person's definitions reach a launch as `--mcp-config`, naming the file
/// of the session's own folder, and only where the definition gives them, which is what asks for
/// the widening; connectors that are no MCP configuration refuse the launch.
#[test]
fn connectors_are_named_by_a_file_of_the_session_s_own_folder() {
    let start = Start::New(id(NEW));
    let connected = Definition {
        connectors: Some(CONNECTORS.to_owned()),
        ..Definition::default()
    };
    assert!(Asked::by(&connected).asks(Widening::McpConfig));
    assert!(!Asked::by(&Definition::default()).asks(Widening::McpConfig));
    let words = planned(&launch(None), &start, &connected).unwrap();
    let file = connectors_file(&folder(&sessions(), &id(NEW)));
    assert_eq!(
        values(&words, "--mcp-config"),
        [file.to_str().unwrap()],
        "look at plan in crates/hive-claude/src/launch/mod.rs"
    );
    let words = planned(&launch(None), &start, &Definition::default()).unwrap();
    assert!(
        !words.iter().any(|word| word == "--mcp-config"),
        "{words:?}"
    );
    for not in ["", "{}", r#"{"mcpServers":[]}"#] {
        let wrong = Definition {
            connectors: Some(not.to_owned()),
            ..Definition::default()
        };
        assert_eq!(
            planned(&launch(None), &start, &wrong),
            Err(Refused::Connectors),
            "{not:?}"
        );
    }
}

/// The person's definitions give connectors, from a configuration that the test changes.
struct Connected(Mutex<String>);

impl Definitions for Connected {
    fn definition(&self, _launch: &Launch) -> std::io::Result<Definition> {
        Ok(Definition {
            connectors: Some(self.0.lock().unwrap().clone()),
            ..Definition::default()
        })
    }
}

/// A launch writes the connectors of its definition into the file that its flag names, in a folder
/// for its user alone, before it asks the program anything; a resume of the session writes the
/// configuration that its definitions give then.
#[test]
fn a_launch_writes_its_connectors_for_its_user_alone_before_it_starts() {
    let scratch = Scratch::new("control-connectors");
    let spawn = Recorder::reporting(Some(VERSION));
    // The folders and the profile of the scratch, as every control of these tests has them.
    let _ = control(&scratch, Arc::clone(&spawn));
    let mut declared = declaration();
    declared
        .capabilities
        .insert(Capability::Resume, BTreeSet::from([AdapterLevel::Exec]));
    let definitions = Arc::new(Connected(Mutex::new(CONNECTORS.to_owned())));
    let control = ClaudeControl::new(
        declared,
        Seams {
            spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
            logins: Arc::new(OwnLogin),
            definitions: Arc::clone(&definitions) as Arc<dyn Definitions>,
            program: program(),
            sessions: scratch.0.join("sessions"),
            hook: hook(&scratch),
            managed: Vec::new(),
            observing: Arc::new(Standing),
        },
    );
    let tested = token(VERSION);
    control
        .launch(launch_in(&scratch), &tested, Arc::new(Nowhere))
        .unwrap();
    let own = folder(&scratch.0.join("sessions"), &id(NEW));
    let file = connectors_file(&own);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        CONNECTORS,
        "the connectors were not written where --mcp-config names them: look at start in crates/hive-claude/src/launch/control.rs"
    );
    assert!(
        only_its_user(&connectors_folder(&own)).unwrap(),
        "the folder of the connectors is not for its user alone: look at write_connectors in crates/hive-claude/src/render/mod.rs"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0);
    }
    let seen = spawn.seen();
    assert!(
        seen[0].starts_with("version")
            && seen[1].contains(&format!("--mcp-config {}", file.display())),
        "{seen:#?}"
    );
    let other = r#"{"mcpServers":{}}"#;
    *definitions.0.lock().unwrap() = other.to_owned();
    let mut resumed = launch_in(&scratch);
    resumed.harness_id = Some(id(NEW));
    control
        .carry(
            CarryOver::Resume {
                launch: resumed,
                from: id(NEW),
                fork: false,
            },
            &tested,
            Arc::new(Nowhere),
        )
        .unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), other);
}

/// A fresh session whose brief is empty carries nothing over, a fork that gives the new session the id of
/// the one it forks would go on as that one, and a session with a cap of nothing could do nothing: each is
/// refused before the program is asked anything or a folder is made.
#[test]
fn a_carry_over_that_carries_nothing_or_forks_itself_starts_nothing() {
    let scratch = Scratch::new("control-carry-refused");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_with(&scratch, Arc::clone(&spawn), &[Capability::Fork]);
    let tested = token(VERSION);
    let mut empty = launch_in(&scratch);
    empty.brief = String::new();
    let mut itself = launch_in(&scratch);
    itself.harness_id = Some(id(OLD));
    let mut spent = launch_in(&scratch);
    spent.cap = Some(Money::ZERO);
    for (carry, refused) in [
        (
            CarryOver::Fresh {
                launch: empty,
                how: CarryHow::Pack,
            },
            Refused::NoBrief,
        ),
        (
            CarryOver::Resume {
                launch: itself,
                from: id(OLD),
                fork: true,
            },
            Refused::ForkOfItself,
        ),
        (
            CarryOver::Resume {
                launch: spent,
                from: id(OLD),
                fork: false,
            },
            Refused::NothingLeft,
        ),
    ] {
        let error = control
            .carry(carry, &tested, Arc::new(Nowhere))
            .unwrap_err();
        assert!(
            matches!(&error, ControlError::Harness(_))
                && error.to_string().contains(&refused.to_string()),
            "{error}: look at crates/hive-claude/src/carry/mod.rs"
        );
    }
    assert_eq!(spawn.seen(), Vec::<String>::new());
    assert!(!scratch.0.join("sessions").exists());
}

/// A resume and a fork over the fake harness of the test kit: the resumed process plays the
/// session under the id that it resumes and takes the brief as a prompt that goes on from it, and
/// the fork plays the new session under the id that Hive gave it.
#[test]
fn a_resume_and_a_fork_over_the_fake_harness_run_the_sessions_their_ids_name() {
    let scratch = Scratch::new("control-kit-carry");
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = Folder::with_dialect(scratch.0.join("kit"), kit.clone(), HARNESS)
        .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
    let installed = folder.installed();
    installed.install(Some(VERSION)).unwrap();
    for session in [OLD, NEW] {
        let steps = [
            Step::Start {
                resumed_from: Some(OLD.into()),
            },
            Step::Await(Awaited::FollowUp),
            Step::End { exit: 0 },
        ];
        installed
            .put(&Script {
                script: SCRIPT,
                harness: HARNESS.into(),
                version: Some(VERSION.into()),
                session: session.into(),
                parent: None,
                model: "claude-orchard-1".into(),
                workspace: "orchard".into(),
                start_ms: 1_790_000_000_000,
                steps: steps
                    .into_iter()
                    .zip(0..)
                    .map(|(step, turn_of)| Timed {
                        at_ms: turn_of * 1000,
                        turn_of,
                        step,
                    })
                    .collect(),
            })
            .unwrap();
    }
    let (spawn, heard) = KitSpawn::new(installed.folder().to_path_buf());
    let control = control_over(
        &scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        kit,
        &[Capability::Resume, Capability::Fork],
    );
    let tested = token(VERSION);
    let next = |what: &str| {
        let mut lines = std::iter::repeat_with(|| {
            heard.recv_timeout(KIT_WAIT).unwrap_or_else(|why| {
                panic!("the session wrote no {what} within {KIT_WAIT:?} ({why}): look at the fake harness of the test kit and at crates/hive-claude/src/carry/mod.rs")
            })
        });
        (lines.find(|line| !says_what_goes_on(line))).expect("a line")
    };
    for (fork, runs) in [(false, OLD), (true, NEW)] {
        let mut launch = launch_in(&scratch);
        launch.brief = "Go on with the review.".into();
        let reach = control
            .carry(
                CarryOver::Resume {
                    launch,
                    from: id(OLD),
                    fork,
                },
                &tested,
                Arc::new(Nowhere),
            )
            .unwrap_or_else(|error| panic!("the carry-over over the fake harness: {error}"))
            .reach;
        let init = next("`init` line");
        assert_eq!(
            (init["subtype"].as_str(), init["session_id"].as_str()),
            (Some("init"), Some(runs)),
            "a {} runs another session than its id names",
            if fork { "fork" } else { "resume" }
        );
        let prompt = next("replay of the brief");
        assert_eq!(
            prompt["message"]["content"].as_str(),
            Some("Go on with the review.")
        );
        control.stop(&reach, &tested).unwrap();
    }
    assert_eq!(*spawn.ended.lock().unwrap(), [Some(0), Some(0)]);
}

/// The variable that makes a test that starts itself again the daemon.
const DAEMON: &str = "HIVE_TEST_DAEMON";

/// Whether this process is the daemon of the test `name`. Where it is not, the test starts itself again as the
/// daemon, whose environment is `vars` beside what a program needs to run, and that one has to pass.
fn is_the_daemon(name: &str, vars: &[(&str, &std::ffi::OsStr)]) -> bool {
    if std::env::var_os(DAEMON).is_some() {
        return true;
    }
    let daemon = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env_clear()
        .envs(
            ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR"]
                .iter()
                .filter_map(|name| std::env::var_os(name).map(|value| (*name, value))),
        )
        .env(DAEMON, "1")
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    assert!(daemon.status.success(), "{daemon:?}");
    let said = String::from_utf8_lossy(&daemon.stdout);
    assert!(said.contains("1 passed"), "{said}");
    false
}

/// A launch on the default profile of the user names it by no variable, and one on any other names its folder:
/// the harness looks for the login of the default profile elsewhere as soon as the variable is there. The
/// program that is asked for its version is started in the same way. The test starts itself again with a
/// home folder of its own.
#[test]
fn a_launch_names_the_default_profile_by_no_variable_and_another_by_its_folder() {
    let own = Scratch::new("control-default-user");
    if !is_the_daemon(
        "a_launch_names_the_default_profile_by_no_variable_and_another_by_its_folder",
        &[
            ("HOME", own.0.as_os_str()),
            ("USERPROFILE", own.0.as_os_str()),
            (CONFIG_DIR, "a-profile-of-the-daemon".as_ref()),
        ],
    ) {
        return;
    }
    let user = std::env::home_dir().unwrap();
    let default = user.join(".claude");
    fs::create_dir_all(&default).unwrap();
    fs::write(default.join("settings.json"), set_up(&json!({}))).unwrap();
    for (what, profile, removes, sets) in [
        ("control-default", Some(default), true, false),
        ("control-other", None, false, true),
    ] {
        let scratch = Scratch::new(what);
        let spawn = Recorder::reporting(Some(VERSION));
        let control = control(&scratch, Arc::clone(&spawn));
        let mut launch = launch_in(&scratch);
        launch.profile = profile.unwrap_or(launch.profile);
        let sink = Arc::new(AnswersAtOnce::default());
        control.launch(launch, &token(VERSION), sink).unwrap();
        assert_eq!(
            *spawn.profile.lock().unwrap(),
            [(removes, sets); 2],
            "{what}"
        );
    }
    fs::remove_dir_all(&user).unwrap();
}

/// A daemon that was started in a shell with secrets of the person hands none of them to a session, whether
/// the name of the variable says so or the daemon knows the value. The program that is asked for its version
/// gets none either. The test starts itself again with such an environment.
#[test]
fn a_secret_of_the_daemons_environment_reaches_no_session() {
    let vars = [
        ("ORCHARD_TOKEN", "apple"),
        ("ORCHARD_NOTE", "it is planted here"),
        ("ORCHARD_COLOUR", "red"),
    ]
    .map(|(name, value)| (name, std::ffi::OsStr::new(value)));
    if !is_the_daemon(
        "a_secret_of_the_daemons_environment_reaches_no_session",
        &vars,
    ) {
        return;
    }
    let scratch = Scratch::new("control-secrets");
    let spawn = Recorder::reporting(Some(VERSION));
    let control = control_seeing(
        &scratch,
        Arc::clone(&spawn) as Arc<dyn Spawn>,
        program(),
        &[],
        Arc::new(Masks::default()),
    );
    let sink = Arc::new(AnswersAtOnce::default());
    control
        .launch(launch_in(&scratch), &token(VERSION), sink)
        .unwrap();
    let left_out = [DAEMON, "ORCHARD_NOTE", "ORCHARD_TOKEN"]
        .map(str::to_owned)
        .to_vec();
    assert_eq!(
        *spawn.left_out.lock().unwrap(),
        [left_out.clone(), left_out]
    );
}

/// The variable that names the folder of the recordings of the stream, one folder for each.
const RECORDED_STREAMS: &str = "HIVE_RECORDED_STREAMS";

/// Where the fixtures of the recorded streams stand, in the folder of this crate.
const STREAMS: &str = "fixtures/stream/release-2.1.354";

/// The two live sittings in which a turn is interrupted while a worker runs: the turn waits for the worker in the first,
/// and it runs in the background in the second. Their settings had a hook at `SubagentStop` and one at `Stop`, and both ran
/// in the same sitting without the interrupt.
const INTERRUPTED: [&str; 2] = [
    "interrupt-before-a-worker-ended",
    "interrupt-before-a-worker-behind-ended",
];

/// The rules by which a recording of the stream is scrubbed: what Hive reads of a line, what it is about and when it came.
/// Every other key becomes an invented word and its value is replaced. So the line of `init`, which has the folders, the
/// tools and the plugins of the person, leaves nothing but its type.
fn rules_of_the_stream() -> Rules {
    let ids = [
        "uuid",
        "session_id",
        "command_uuid",
        "task_id",
        "parent_task_id",
        "tool_use_id",
        "parent_tool_use_id",
        "tasks[].task_id",
        "tasks[].parent_task_id",
        "message.content[].id",
        "message.content[].tool_use_id",
        "response.request_id",
    ];
    let words = [
        "type",
        "subtype",
        "state",
        "task_type",
        "status",
        "is_backgrounded",
        "owned_by_subagent",
        "spawn_depth",
        "patch.status",
        "tasks[].task_type",
        "message.role",
        "message.content[].type",
        "message.content[].is_error",
        "response.subtype",
        "is_error",
        "num_turns",
        "terminal_reason",
    ];
    let times = ["written_at", "timestamp", "patch.end_time"];
    let of = |class: Class| move |path: &str| (path.to_owned(), class);
    let mut rules: Vec<(String, Class)> = ids.map(of(Class::Id)).into();
    rules.extend(words.map(of(Class::Keep)));
    rules.extend(times.map(of(Class::Time)));
    rules.push(of(Class::Tool)("message.content[].name"));
    Rules(rules)
}

/// Scrubs the recordings of [`INTERRUPTED`] into their fixtures, once: only where [`RECORDED_STREAMS`] names them, and it
/// passes at once where it names nothing.
#[test]
fn recorded_streams_become_their_fixtures() {
    let Some(recorded) = std::env::var_os(RECORDED_STREAMS).filter(|named| !named.is_empty())
    else {
        return;
    };
    let mut scrubber = Scrubber::new(rules_of_the_stream(), Vec::new());
    for name in INTERRUPTED {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(STREAMS)
            .join(name);
        scrubber
            .folder(&Path::new(&recorded).join(name), &fixture)
            .unwrap_or_else(|why| panic!("{name} does not scrub: {why}"));
    }
}

/// The lines of the recorded stream `name`.
fn lines_of(name: &str) -> Vec<Value> {
    let stream = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(STREAMS)
        .join(name)
        .join("stream.jsonl");
    let stream = fs::read_to_string(&stream).unwrap_or_else(|why| panic!("{name}: {why}"));
    stream
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line is JSON"))
        .collect()
}

/// By those lines each worker that began ends once, and no command ends as one.
#[test]
fn each_worker_of_a_recorded_interrupt_ends_once_by_the_stream() {
    for name in INTERRUPTED {
        let scratch = Scratch::new("control-recorded");
        let spawn = Recorder::reporting(Some(SAYS[0]));
        let control = control(&scratch, Arc::clone(&spawn));
        let kept = Arc::new(Kept::default());
        let sink = Arc::clone(&kept) as Arc<dyn Sink>;
        control
            .launch(launch_in(&scratch), &token(SAYS[0]), sink)
            .expect("it is launched");
        let mut began = Vec::new();
        for mut line in lines_of(name) {
            if line["task_type"] == "local_agent" && line["subtype"] == "task_started" {
                began.push(line["task_id"].as_str().expect("its id").to_owned());
            }
            if line["session_id"].is_string() {
                line["session_id"] = json!(NEW);
            }
            spawn.write(&line);
        }
        let kept = kept.0.lock().unwrap();
        let events = kept.iter().flat_map(|observed| &observed.events);
        let ended: Vec<String> = events
            .filter_map(|event| match &event.data {
                Data::AgentFinished(end) => end.worker.as_ref(),
                _ => None,
            })
            .map(|worker| worker.harness_id.as_str().to_owned())
            .collect();
        assert!(!began.is_empty(), "{name}: no worker ran");
        assert_eq!(ended, began, "{name}");
    }
}

/// What Claude Code said on its stream as a turn was interrupted while a worker ran: it ends the worker and says so, and
/// then that the session rests. No hook tells of it, so the run tree holds that worker as one that goes on.
#[test]
fn an_interrupt_ends_a_worker_and_the_stream_alone_says_so() {
    for (name, in_the_background) in INTERRUPTED.into_iter().zip([false, true]) {
        let lines = lines_of(name);
        let tasks = |subtype: &str| -> BTreeSet<&str> {
            let of_it = lines.iter().filter(|line| line["subtype"] == subtype);
            of_it.filter_map(|line| line["task_id"].as_str()).collect()
        };
        let is_of_a_hook = |line: &Value| {
            let subtype = line["subtype"].as_str();
            subtype.is_some_and(|subtype| subtype.starts_with("hook_"))
        };
        assert!(!lines.iter().any(is_of_a_hook), "{name}: a hook ran");
        assert!(!tasks("task_started").is_empty(), "{name}: no worker ran");
        assert_eq!(tasks("task_started"), tasks("task_notification"), "{name}");

        let (version, mut rest) = (HarnessVersion::from_reported(SAYS[0]), Rest::default());
        let version = version.expect("a version");
        let at = |second: i64| Timestamp::from_unix_millis(1_894_003_200_000 + second * 1_000);
        let (now, long_ago) = (at(0).expect("a time"), at(-60).expect("a time"));
        // The stream says that a hook runs once one ran, as Hive's own before a call.
        for subtype in ["hook_started", "hook_response"] {
            let line = json!({
                "type": "system", "subtype": subtype, "hook_id": "h", "hook_event": "PreToolUse",
                "outcome": "success", "exit_code": 0,
            });
            rest.take(line.to_string().as_bytes(), || Some(now));
        }
        let (last, before) = lines.split_last().expect("a line");
        for line in before {
            rest.take(line.to_string().as_bytes(), || Some(long_ago));
            assert_eq!(
                rest.busy(Some(&version), Some(now)),
                Some(Busy::Works),
                "{name}: {line}"
            );
        }
        assert_eq!(last["state"], "idle", "{name}");
        rest.take(last.to_string().as_bytes(), || Some(now));
        assert_eq!(rest.busy(Some(&version), Some(now)), None, "{name}");
        let of_the_set = |line: &&Value| line["subtype"] == "background_tasks_changed";
        let set = lines.iter().rfind(of_the_set).map(|line| &line["tasks"]);
        assert_eq!(set, in_the_background.then_some(&json!([])), "{name}");
    }
}
