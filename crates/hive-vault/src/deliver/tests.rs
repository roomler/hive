//! The tests of the parts of a delivery. The values are the invented values of the kit's canary.

use std::ffi::OsStr;
use std::process::Command;

use hive_core::handle::Handle;
use hive_core::id::{NodeId, ProjectId, RunId};
use hive_core::time::Timestamp;
use hive_registry::kinds::project::HandlePattern;
use hive_testkit::canary::Canary;

use super::{Environment, Grant, GrantId, GrantToken, NotAVariable, VariableName, same_tag};
use crate::backends::Secret;
use crate::folder::SeededKeys;
use crate::scope::{Line, Step, Tree, UseOf};

/// The name `text`, or why not.
fn name(text: &str) -> Result<VariableName, NotAVariable> {
    VariableName::try_from(text.to_owned())
}

#[test]
fn a_variable_outside_its_form_or_of_hive_is_refused() {
    for good in ["API_KEY", "_A1", "A", "ANTHROPIC_API_KEY", &"B".repeat(128)] {
        assert!(name(good).is_ok(), "{good} is a variable");
    }
    let long = "B".repeat(129);
    for bad in [
        "",
        "api_key",
        "Api_Key",
        "1KEY",
        "KEY-1",
        "KEY 1",
        "KEY=1",
        "KÉY",
        &long,
        "HIVE_VAULT_GRANT",
        "HIVE_ANYTHING",
        "PATH",
        "PATHEXT",
        "COMSPEC",
        "SHELL",
        "BASH_ENV",
        "BASH_FUNC_X",
        "ENV",
        "IFS",
        "ZDOTDIR",
        "PROMPT_COMMAND",
        "SHELLOPTS",
        "BASHOPTS",
        "PS4",
        "DOTNET_STARTUP_HOOKS",
        "PSMODULEPATH",
        "GCONV_PATH",
        "GIT_SSH_COMMAND",
        "NODE_AUTH_TOKEN",
        "NODE_OPTIONS",
        "NODE_PATH",
        "PYTHONSTARTUP",
        "PYTHONPATH",
        "PERL5OPT",
        "PERL5LIB",
        "RUBYOPT",
        "RUBYLIB",
        "JAVA_TOOL_OPTIONS",
        "JDK_JAVA_OPTIONS",
        "_JAVA_OPTIONS",
        "HOME",
        "USERPROFILE",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LD_PRELOAD",
        "DYLD_INSERT_LIBRARIES",
    ] {
        assert_eq!(name(bad), Err(NotAVariable), "{bad} is refused");
    }
    let read: Result<VariableName, _> = serde_json::from_str(r#""HIVE_X""#);
    assert!(read.is_err(), "a name of Hive does not read either");
    assert!(!NotAVariable.to_string().contains("HIVE_X"));
}

#[test]
fn the_values_go_into_the_environment_of_the_command_and_into_no_argument() {
    let canary = Canary::new(41, 2);
    let values = canary.values();
    let environment = Environment::new(
        vec![
            (name("FIRST_KEY").unwrap(), Secret::new(values[0].clone())),
            (name("SECOND_KEY").unwrap(), Secret::new(values[1].clone())),
        ],
        Vec::new(),
    );
    let shown = format!("{environment:?}");
    assert!(
        canary
            .search("the Debug of an environment", shown.as_bytes())
            .is_empty()
    );
    assert!(shown.contains("FIRST_KEY"));

    let mut command = Command::new("a-program-of-the-test");
    command.arg("--an-argument");
    environment.apply(&mut command);
    let args: Vec<&OsStr> = command.get_args().collect();
    assert_eq!(args, [OsStr::new("--an-argument")]);
    let envs: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();
    assert_eq!(envs.len(), 2);
    for (variable, value) in [("FIRST_KEY", &values[0]), ("SECOND_KEY", &values[1])] {
        let given = envs.iter().find(|(name, _)| *name == OsStr::new(variable));
        let given = given.and_then(|(_, value)| value.and_then(OsStr::to_str));
        assert_eq!(given.map(str::as_bytes), Some(value.as_slice()));
    }
    let program = format!("{:?}", command.get_program());
    assert!(canary.search("the program", program.as_bytes()).is_empty());
}

#[test]
fn a_launcher_is_handed_each_value_in_the_memory_that_held_it() {
    let canary = Canary::new(43, 2);
    let values = canary.values();
    let held: Vec<Secret> = values.iter().cloned().map(Secret::new).collect();
    let places: Vec<usize> = (held.iter())
        .map(|one| one.expose(|bytes| bytes.as_ptr().addr()))
        .collect();
    let named = ["FIRST_KEY", "SECOND_KEY"].map(|one| name(one).unwrap());
    let environment = Environment::new(named.iter().cloned().zip(held).collect(), Vec::new());
    let handed = environment.hand(|variable, text| (variable, text.as_ptr().addr(), text));
    assert_eq!(handed.len(), 2);
    for (n, (variable, place, text)) in handed.into_iter().enumerate() {
        assert_eq!(variable, named[n]);
        assert!(text.as_bytes() == values[n], "value {n} is the one stored");
        assert_eq!(place, places[n], "value {n} was copied");
    }
}

/// The vault takes no such value for the environment. Were one in it, it would be left out, and never changed.
#[test]
fn a_value_that_is_no_text_is_handed_to_nobody() {
    let values = vec![
        (name("FIRST_KEY").unwrap(), Secret::new(vec![0xff; 20])),
        (name("SECOND_KEY").unwrap(), Secret::new(b"pears".to_vec())),
    ];
    let handed = Environment::new(values, Vec::new()).hand(|variable, text| (variable, text));
    assert_eq!(handed, [(name("SECOND_KEY").unwrap(), "pears".to_owned())]);
}

#[test]
fn a_token_shows_nothing_of_itself_and_its_tag_finds_it_alone() {
    let keys = SeededKeys::new(7);
    let token = GrantToken::made(&keys).unwrap();
    let other = GrantToken::made(&keys).unwrap();
    let text = token.expose(str::to_owned);
    assert_eq!(text.len(), 64);
    assert!(
        text.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_eq!(format!("{token:?}"), "GrantToken(..)");
    let again = GrantToken::from_text(text.clone());
    assert!(same_tag(&token.tag(), &again.tag()));
    assert!(!same_tag(&token.tag(), &other.tag()));
    assert_ne!(token.expose(str::to_owned), other.expose(str::to_owned));
}

#[test]
fn a_grant_reads_what_it_wrote_and_its_text_holds_no_token() {
    let at = Timestamp::from_unix_millis(1).unwrap();
    let keys = SeededKeys::new(9);
    let token = GrantToken::made(&keys).unwrap();
    let grant = Grant {
        id: GrantId::of(&token),
        token_tag: token.tag(),
        of: UseOf {
            node: NodeId::new(at, [1; 10]),
            tree: Tree {
                run: Some(RunId::new(at, [2; 10])),
                agent: None,
                session: None,
            },
            line: Line(vec![Step {
                project: ProjectId::new(at, [3; 10]),
                sealed: true,
                limit: Some(vec![HandlePattern::new("vault:acme/*").unwrap()]),
            }]),
            role: Some("coder".parse().unwrap()),
            actor: None,
        },
        handles: vec![Handle::try_from("vault:acme/tracker-api".to_owned()).unwrap()],
        revoked: false,
    };
    let text = grant.to_text();
    assert_eq!(Grant::from_text(&text), Some(grant.clone()));
    let shown = String::from_utf8(text).unwrap();
    token.expose(|token| assert!(!shown.contains(token)));
    assert!(Grant::from_text(b"{}").is_none());
    assert!(GrantId::try_from("../a".to_owned()).is_err());
}
