//! The rules of a home whose daemon is stopped: the hook of a launched session, through the program
//! itself, answers at every point as the rule on it declared.
//!
//! The test writes the table of the rules as a daemon does (`rules/table.rs`), with one rule at one
//! point, and starts no daemon. It then runs the hook of the launch as Claude Code runs it, a process
//! of its own that reads the input and writes the answer, and gives the answer to the dialect of
//! Claude Code of the test kit to read. A rule that fails closed refuses with its name in the reason
//! where Claude Code takes a refusal. A rule that fails open, a rule that only reports, and any rule
//! at a point where Claude Code takes no refusal let what passes go on.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use hive::daemon::home::HOME_VAR;
use hive::rules::daemon::Rules;
use hive::rules::making::{Definitions, NoProfiles};
use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::{LAUNCHED_VERSION, LAUNCHED_WORD};
use hive_claude::versions::TESTED;
use hive_rules::contract::{Point, Unreachable};
use hive_rules::list::defined::{Act, Definition, When};
use hive_testkit::fake::claude::Claude;
use hive_testkit::fake::dialect::{Dialect as _, Verdict};
use hive_testkit::fake::engine::Surface;
use hive_testkit::runner::home::Home;

/// The name of the rule of the test.
const RULE: &str = "not-while-stopped";

/// The variables that name the folder of the user, of which each system reads one. The test names
/// its own home in both, so that no hook reaches the home of who runs it.
const USER: [&str; 2] = ["HOME", "USERPROFILE"];

/// Each hook of Claude Code at which a rule may stand, the keys of its input beside those of every
/// hook, and whether Claude Code takes a refusal there.
const HOOKS: [(HookPoint, &str, bool); 8] = [
    (
        HookPoint::UserPromptSubmit,
        r#","prompt":"Count the pears.""#,
        true,
    ),
    (
        HookPoint::PreToolUse,
        r#","tool_name":"Bash","tool_input":{"command":"just test"},"tool_use_id":"toolu_1""#,
        true,
    ),
    (
        HookPoint::PostToolUse,
        r#","tool_name":"Bash","tool_input":{"command":"just test"},"tool_response":{"stdout":"done"},"tool_use_id":"toolu_1""#,
        false,
    ),
    (
        HookPoint::PermissionRequest,
        r#","tool_name":"Bash","tool_input":{"command":"just test"}"#,
        true,
    ),
    (
        HookPoint::SubagentStart,
        r#","agent_id":"a1","agent_type":"Explore""#,
        false,
    ),
    (
        HookPoint::SubagentStop,
        r#","agent_id":"a1","agent_type":"Explore","stop_hook_active":false"#,
        true,
    ),
    (HookPoint::Stop, r#","stop_hook_active":false"#, true),
    (HookPoint::SessionEnd, r#","reason":"other""#, false),
];

/// Writes the table of a list with one rule at `at`, which denies whatever passes.
fn publish(home: &Path, at: Point, unreachable: Unreachable, reports: bool) {
    let rule = Definition {
        name: RULE.parse().expect("a name of a rule"),
        at: vec![at],
        when: When::default(),
        act: Act::Deny {
            reason: "nothing passes in the test".to_owned(),
        },
        unreachable,
        reports,
    };
    let definitions = Definitions {
        rules: vec![rule],
        ..Definitions::default()
    };
    let (_rules, said) = Rules::start(home, Ok(definitions), Arc::new(NoProfiles), false)
        .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
    assert_eq!(said, Vec::<String>::new(), "the table is written");
}

/// What Claude Code reads of the answer of the hook of the launch to `input`, in `home`.
fn read_of(home: &Path, input: &str) -> Verdict {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    command
        .args(["hook", "claude-code", LAUNCHED_WORD])
        .env(HOME_VAR, home)
        .env(LAUNCHED_VERSION, TESTED[0].0)
        .env_remove("CLAUDE_PID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for user in USER {
        command.env(user, home);
    }
    let mut child = command
        .spawn()
        .unwrap_or_else(|why| panic!("the hook does not start: {why}"));
    child
        .stdin
        .take()
        .expect("an input")
        .write_all(input.as_bytes())
        .expect("the hook takes its input");
    let ran = child.wait_with_output().expect("the hook ends");
    assert!(ran.status.success(), "{ran:?}");
    Claude.reads(Surface::HookCommand, &ran.stdout)
}

#[test]
fn with_the_daemon_stopped_every_rule_behaves_at_every_point_as_it_declared() {
    let ruled: Vec<_> = (HookPoint::READ.iter())
        .filter(|hook| hook.rule_point().is_some())
        .collect();
    assert_eq!(ruled.len(), HOOKS.len(), "each of {ruled:?} is in the test");
    for (hook, more, refuses) in HOOKS {
        let at = hook.rule_point().expect("a point of a rule");
        for (what, unreachable, reports) in [
            ("closed", Unreachable::Closed, false),
            ("open", Unreachable::Open, false),
            ("reports", Unreachable::Open, true),
        ] {
            let home = Home::new("rules-stopped").expect("a home of the test");
            publish(home.folder(), at, unreachable, reports);
            let input = format!(
                r#"{{"session_id":"one","cwd":"/work/shop","hook_event_name":"{}"{more}}}"#,
                hook.name()
            );
            let case = format!("a rule that is {what} at {}", hook.name());
            match read_of(home.folder(), &input) {
                Verdict::Refused(why) => {
                    assert!(what == "closed" && refuses, "{case} refuses: {why}");
                    assert!(why.contains(RULE), "{case} is not named: {why}");
                }
                Verdict::GoOn => assert!(what != "closed" || !refuses, "{case} lets it go on"),
                read => panic!("{case}: Claude Code reads {read:?}"),
            }
        }
    }
}
