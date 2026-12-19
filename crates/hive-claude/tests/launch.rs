//! The plan of a launch of Claude Code against what it may and may not give: the closed list of
//! flags and the widening rule, the session's ids, the profile it runs on, and the one place of
//! the model and the effort.
//!
//! The process that runs the plan, over the test kit's fake harness, joins this file once the fake
//! speaks the stream of Claude Code (a change of the contract in B06's name).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use hive_adapter::Launch;
use hive_claude::adapter::harness;
use hive_claude::launch::args::{Arg, Asked, Definition, Effect, Mode, Widening, render};
use hive_claude::launch::env::{
    ANTHROPIC_CONFIG, CONFIG_DIR, EnvValue, LOGINS, Login, OVERRIDES, anthropic_folder,
    make_anthropic_folder, only_its_user,
};
use hive_claude::launch::profile::{HELPER, LOCAL, PROJECT, Settings, Where};
use hive_claude::launch::{COMMAND_LINE_MOST, Refused, Start, command_line_length, is_uuid, plan};
use hive_claude::render::{RoleDefinition, agents};
use hive_claude::setup::{Entries, Form, STATUS_WORDS};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId, WorkspaceId};
use hive_core::name::RoleName;
use hive_core::placement::{DialSetting, Placement, PlacementFields};
use hive_core::strategy::config;
use hive_core::time::Timestamp;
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
        | Arg::SessionId(_)
        | Arg::Resume(_)
        | Arg::ForkSession
        | Arg::Model(_)
        | Arg::Effort(_)
        | Arg::PermissionMode(_)
        | Arg::PermissionPromptStdio
        | Arg::Agents(_)
        | Arg::Agent(_)
        | Arg::AddDir(_)
        | Arg::McpConfig(_)
        | Arg::StrictMcpConfig => (),
    };
    let mut args = vec![
        Arg::Print,
        Arg::InputStreamJson,
        Arg::OutputStreamJson,
        Arg::Verbose,
        Arg::ReplayUserMessages,
        Arg::SessionId(id(NEW)),
        Arg::Resume(id(OLD)),
        Arg::ForkSession,
        Arg::Model(dial("claude-opus-4-5")),
        Arg::Effort(dial("high")),
        Arg::PermissionPromptStdio,
        Arg::Agents(r#"{"reviewer":{"description":"Reviews"}}"#.into()),
        Arg::Agent(role("reviewer")),
        Arg::AddDir("elsewhere".into()),
        Arg::McpConfig("mcp.json".into()),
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
        &Login::Profile,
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
        &Login::Profile,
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
        [CONFIG_DIR, ANTHROPIC_CONFIG],
        "no variable is set but the profile and the folder of Anthropic profiles"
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
                &Login::Profile,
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
            &Login::Profile,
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
            &Login::Profile,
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
            &Login::Profile,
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
        model: None,
        effort: None,
        tools: None,
    };
    let definition = Definition {
        role: Some(reviewer),
        widens: Vec::new(),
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
    let plan = plan(
        &launch(Some("high")),
        &Start::New(id(NEW)),
        &Definition::default(),
        &Login::Key(hive_claude::launch::env::KeyValue::new(secret.into())),
        &profile(set_up(&json!({}))),
        &program(),
        &sessions(),
    )
    .unwrap();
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
        };
        let asked: Vec<Widening> = definition.widens.clone();
        let unasked = args
            .iter()
            .filter_map(widening_of_arg)
            .find(|widening| !asked.contains(widening));
        match (render(&args, &Asked::by(&definition)), unasked) {
            (Ok(words), None) => {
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
            Err(refused) => prop_assert!(widens, "{refused}"),
        }
    }

    /// A value that begins with `-`, or a path that is empty, is refused naming its flag, so that no
    /// value is read as a flag of its own.
    #[test]
    fn a_value_that_reads_as_a_flag_is_refused(tail in "[a-z-]{0,20}") {
        let flagged = format!("-{tail}");
        let everything = Asked::by(&Definition { role: None, widens: widenings() });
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
            &Login::Profile,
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
    let refused = |settings: &Settings, login: &Login| {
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
    let key = Login::Key(hive_claude::launch::env::KeyValue::new(
        "sk-planted-41c2".into(),
    ));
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
            for login in [&Login::Profile, &key] {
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
        refused(&settings, &Login::Profile),
        None,
        "the profile's own helper and another key of the workspace are no refusal"
    );
}

/// Every variable that the vendor's reference of the variables of Claude Code, its page of
/// authentication and the reference of the federation of the identity of a workload name as moving
/// the model, the effort, the reasoning or the account of a session is one that a launch removes
/// and refuses, so that a name taken out of the lists fails here.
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
        &Login::Profile,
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
                model: None,
                effort: None,
                tools: None,
            }),
            widens: Vec::new(),
        };
        plan(
            &with_role,
            &Start::New(id(case.id)),
            &definition,
            &Login::Profile,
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
        program: PathBuf::from("claude.cmd"),
        settings: Settings {
            profile: None,
            project: Some(b"{,}".to_vec()),
            local: None,
            root_local: None,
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
    mend(&mut case, &|case: &mut Case| case.role_defined = true);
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
            Some(Refused::Role),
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
                model: None,
                effort: None,
                tools: None,
            }),
            widens: Vec::new(),
        };
        plan(
            &with_role,
            &Start::New(id(NEW)),
            &definition,
            &Login::Profile,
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
        model: Some(dial("claude-opus-4-5")),
        effort: Some(dial("high")),
        tools: Some(vec!["Read".into(), "Grep".into()]),
    };
    let definition = Definition {
        role: Some(reviewer.clone()),
        widens: Vec::new(),
    };
    let json = agents(&reviewer);
    let words = render(&[Arg::Agents(json.clone())], &Asked::by(&definition)).unwrap();
    assert_eq!(words, ["--agents", json.as_str()]);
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
