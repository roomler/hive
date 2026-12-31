//! What each rule says to an ask of a session that Hive launched, and that it says nothing to one of a
//! session that the person started. The values are invented.

use hive_core::event::tool::ToolClass;
use hive_core::handle::{Handle, SecretRef};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use proptest::prelude::*;
use serde_json::json;
use serde_json::value::{RawValue, to_raw_value};

use super::*;
use crate::contract::{Can, Go, RuleList, SanitizerRules, Through, Typed};
use crate::list::asker::{ASK_MOST, Asked, Asker};
use crate::list::{Ordered, Unreachables};
use crate::sanitizer::denied::Lifted;
use crate::sanitizer::images::data_in;
use crate::sanitizer::patterns::Added;
use crate::sanitizer::strings::by_strings;
use crate::sanitizer::tests::Planted;
use crate::sanitizer::{Denied, Finder, Hit, Masked, Patterns, Together, mask};

const VALUE: &str = "planted-0f3b7c61d2";
const OTHER: &str = "planted-91e4aa5077";

/// The values with a handle.
struct Values;

fn handle(name: &str) -> SecretRef {
    SecretRef::Handle {
        handle: Handle::try_from(format!("vault:{name}")).expect("a handle"),
    }
}

impl Finder for Values {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        let of = |value: &'static str, name: &'static str| {
            let windows = text.windows(value.len()).enumerate();
            windows
                .filter(|(_, window)| *window == value.as_bytes())
                .map(move |(start, _)| Hit {
                    start,
                    end: start + value.len(),
                    secret: handle(name),
                })
        };
        of(VALUE, "shop/db").chain(of(OTHER, "shop/api")).collect()
    }

    fn longest(&self) -> usize {
        VALUE.len()
    }
}

/// The values and the patterns, as the daemon joins them.
struct Both(Patterns);

impl Finder for Both {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        Together {
            known: &Values,
            patterns: &self.0,
        }
        .find(text)
    }

    fn longest(&self) -> usize {
        Together {
            known: &Values,
            patterns: &self.0,
        }
        .longest()
    }

    fn known(&self) -> Option<&dyn Finder> {
        Some(&Values)
    }
}

/// Who knows of each ask what was seen in it, as a daemon does that searched it before.
struct Daemon {
    seen: fn(&Ask) -> Seen,
    open: bool,
}

impl Guards for Daemon {
    fn look(&self, ask: &Ask) -> Look {
        Look {
            seen: Arc::new((self.seen)(ask)),
            open: self.open,
            shows: Denied::new([], []).judges(&ask.subject),
        }
    }
}

/// What the values and the patterns find in the text of `ask`.
fn searched(ask: &Ask) -> Seen {
    seen(&ask.subject, &Both(Patterns::new([])))
}

/// What the first of the rules that matches asks for, where `seen` says what stands in the ask.
fn answer_by(ask: &Ask, seen: fn(&Ask) -> Seen, open: bool) -> Option<(String, Action)> {
    let guards: Arc<dyn Guards> = Arc::new(Daemon { seen, open });
    let mut asked = rules(&guards);
    asked.push(last(&guards));
    let mut asked = asked
        .iter()
        .filter(|rule| rule.points().contains(&ask.point));
    asked.find_map(|rule| match rule.evaluate(ask)? {
        Verdict::Act(action) => Some((rule.name().as_str().to_owned(), action)),
        Verdict::Run { .. } => panic!("no rule of the sanitizer runs a template"),
    })
}

/// The same where the text was searched before.
fn answer(ask: &Ask, open: bool) -> Option<(String, Action)> {
    answer_by(ask, searched, open)
}

/// The reason for which an ask is stopped by `by`.
fn stopped(ask: &Ask, by: &str) -> String {
    match answer(ask, true) {
        Some((rule, Action::Hold { reason } | Action::Deny { reason })) if rule == by => reason,
        other => panic!("{other:?}"),
    }
}

/// An ask of a session that Hive launched.
fn ask(point: Point, subject: Subject) -> Ask {
    let at = Timestamp::from_unix_millis(1_700_000_000_000).expect("a time");
    let mut ask = Ask::new(
        point,
        Through::Hook,
        at,
        NodeId::new(at, [3; RANDOM_BYTES]),
        subject,
    );
    ask.can = Can::new(true, true, true, true);
    ask
}

fn typed(text: &str) -> Ask {
    let subject = Subject::Prompt {
        text: text.to_owned(),
        typed: Typed::Person,
    };
    ask(Point::PromptSubmitted, subject)
}

fn tool(name: &str) -> ExternalId {
    ExternalId::from_reported(name).expect("a tool")
}

fn runs(input: &serde_json::Value) -> Ask {
    calls("Bash", ToolClass::Execute, input)
}

/// A call of the tool `name`, about to run.
fn calls(name: &str, class: ToolClass, input: &serde_json::Value) -> Ask {
    let subject = Subject::ToolCall {
        tool: tool(name),
        class: Some(class),
        input: to_raw_value(input).expect("JSON"),
    };
    ask(Point::ToolAboutToRun, subject)
}

fn gave(output: &serde_json::Value) -> Ask {
    let subject = Subject::ToolResult {
        tool: tool("Bash"),
        class: Some(ToolClass::Execute),
        output: to_raw_value(output).expect("JSON"),
    };
    ask(Point::ToolResultBack, subject)
}

fn token() -> String {
    format!("ghp_{}", "aB3dE6".repeat(6))
}

fn held(reason: &str) -> Option<(String, Action)> {
    Some((
        PROMPT.to_owned(),
        Action::Hold {
            reason: reason.to_owned(),
        },
    ))
}

fn refused(by: &str, reason: &str) -> Option<(String, Action)> {
    Some((
        by.to_owned(),
        Action::Deny {
            reason: reason.to_owned(),
        },
    ))
}

#[test]
fn a_prompt_with_a_value_is_held_and_told_where_it_stands() {
    assert_eq!(answer(&typed("say hello to vault:shop/db"), true), None);
    assert_eq!(
        answer(&typed(&format!("one\nthe kéy {VALUE}, please")), true),
        held(
            "Hive holds this prompt and sent nothing of it: in it stands the value of `vault:shop/db` in line 2 from character 9 on. Write the handle in the place of the value and send it again"
        )
    );
    let many = format!("{VALUE} {} {OTHER} {VALUE} {VALUE}", token());
    assert_eq!(
        answer(&typed(&many), true),
        held(
            "Hive holds this prompt and sent nothing of it: in it stands the value of `vault:shop/db` in line 1 from character 1 on, what looks like `github-token` further on in line 1, the value of `vault:shop/api` further on in line 1, more in 2 other places. Write the handle in the place of the value and send it again"
        )
    );
}

/// Two places in one line would say how long the first value is, and so would the next line that names none.
#[test]
fn no_place_says_how_long_a_value_is() {
    let of = |first: &str| stopped(&typed(&format!("a {first} b {OTHER}\n{VALUE}")), PROMPT);
    let longer = token();
    assert_ne!(longer.len(), VALUE.len());
    assert_eq!(
        of(&longer).replace(
            "what looks like `github-token`",
            "the value of `vault:shop/db`"
        ),
        of(VALUE)
    );
    assert!(of(VALUE).contains("in line 1 from character 3 on"));
    assert!(of(VALUE).contains("in line 2 from character 1 on"));
}

/// A value of several lines says neither how many they are nor how long the last one is.
#[test]
fn no_place_says_how_long_a_value_of_several_lines_is() {
    /// Finds what stands between two signs, and the values.
    struct Between;

    impl Finder for Between {
        fn find(&self, text: &[u8]) -> Vec<Hit> {
            let at = |sign| text.iter().position(|is| *is == sign);
            let between = at(b'<').zip(at(b'>')).map(|(start, end)| Hit {
                start,
                end: end + 1,
                secret: handle("shop/key"),
            });
            between.into_iter().chain(Values.find(text)).collect()
        }

        fn longest(&self) -> usize {
            1024
        }
    }

    let stands = |key: &str, between: &str| {
        let prompt = typed(&format!("a <{key}>{between}{VALUE} b {OTHER}"));
        let seen = seen(&prompt.subject, &Between);
        seen.stands().expect("three values").to_owned()
    };
    for key in ["first\nlast", "first\nand\nthe last"] {
        assert_eq!(
            stands(key, " "),
            "the value of `vault:shop/key` in line 1 from character 3 on, the value of `vault:shop/db` \
             further on, the value of `vault:shop/api` further on in line "
                .to_owned()
                + &(key.matches('\n').count() + 1).to_string()
        );
    }
    let next = stands("first\nlast", "\n");
    assert!(
        next.contains("`vault:shop/db` in line 3 from character 1 on"),
        "{next}"
    );
}

#[test]
fn a_call_with_a_value_is_refused_and_told_in_which_member() {
    assert_eq!(
        answer(&runs(&json!({"command": "ls", "description": "x"})), true),
        None
    );
    let by = |input| answer(&runs(&input), true);
    assert_eq!(
        by(json!({"command": format!("psql -W {VALUE}"), "description": "x"})),
        refused(
            CALL,
            "Hive refuses this call: in its input stands the value of `vault:shop/db`, in `command`. Leave the value out, and name the handle where the person has to know which one is meant"
        )
    );
    // A member whose name is the value is not named, and neither is the value.
    let reason = match by(json!({VALUE: "x", "env": {"A": OTHER}})) {
        Some((_, Action::Deny { reason })) => reason,
        other => panic!("{other:?}"),
    };
    assert!(
        reason.contains("`vault:shop/api` and the value of `vault:shop/db`, in `env`."),
        "{reason}"
    );
    let spawn = Subject::Spawn {
        role: None,
        model: None,
        input: to_raw_value(&json!({"prompt": VALUE})).expect("JSON"),
    };
    let spawn = answer(&ask(Point::WorkerAboutToStart, spawn), true);
    assert!(matches!(spawn, Some((by, Action::Deny { .. })) if by == CALL));
}

#[test]
fn a_call_that_shows_secrets_is_refused_by_the_name_of_its_rule() {
    let by = |command: &str| answer(&runs(&json!({"command": command})), true);
    assert_eq!(
        by("cat app/.env"),
        refused(
            FILES,
            "Hive refuses this call: it reads a file that holds secrets, by the rule `**/.env` of the sanitizer. Work with the file without showing it, as `source` and `--env-file` do, and in PowerShell `Get-Content` in a pipe to `ForEach-Object` with `SetEnvironmentVariable`, or ask the person"
        )
    );
    assert_eq!(
        by("printenv | sort"),
        refused(
            FILES,
            "Hive refuses this call: it runs `printenv`, which shows secrets. One variable whose name does not read as that of a secret is shown by `printenv NAME`, and in PowerShell by `$env:NAME`. Whether any other is set is said by `echo ${NAME:+set}`, and in PowerShell by `Test-Path env:NAME`. For anything else ask the person"
        )
    );
    // For a file of Hive's own nobody is told how to use it unseen.
    assert_eq!(
        by("cat ~/.hive/api.json"),
        refused(
            FILES,
            "Hive refuses this call: it reads a file in the home of Hive that holds a key or a token, by the rule `**/.hive/api.json` of the sanitizer. The commands of Hive read it themselves, so run the one that you need, or ask the person"
        )
    );
    assert_eq!(by("source .env && make"), None);
    // What it says of the call holds no value, also where the path would.
    let reason = format!("{:?}", by(&format!("cat {}/.env", token())));
    assert!(!reason.contains(&token()), "{reason}");
}

/// The words of a refusal name ways that work: each of them passes, and the refused call itself does not.
#[test]
fn a_look_into_the_environment_is_refused_with_ways_that_pass() {
    let run = |tool: &str, text: &str| {
        let input = to_raw_value(&json!({ "command": text })).expect("JSON");
        Denied::new([], []).call(tool, &ToolClass::Execute, &input)
    };
    for (tool, text) in [
        ("Bash", "env | grep NODE_ENV"),
        ("Bash", "printenv | grep NODE_ENV"),
        ("Bash", "export -p | grep NODE_ENV"),
        ("Bash", "echo $GITHUB_TOKEN"),
        ("PowerShell", "Get-ChildItem Env:"),
        ("PowerShell", "$env:GITHUB_TOKEN"),
    ] {
        assert!(matches!(run(tool, text), Judged::Refused(_)), "{text}");
    }
    let Some((_, Action::Deny { reason })) = answer(&runs(&json!({"command": "env"})), true) else {
        panic!("a refusal");
    };
    let ways: Vec<&str> = reason.split('`').skip(3).step_by(2).collect();
    for (way, tool, name) in [
        ("printenv NAME", "Bash", "NODE_ENV"),
        ("$env:NAME", "PowerShell", "NODE_ENV"),
        ("echo ${NAME:+set}", "Bash", "GITHUB_TOKEN"),
        ("Test-Path env:NAME", "PowerShell", "GITHUB_TOKEN"),
    ] {
        assert!(ways.contains(&way), "{reason}");
        let text = way.replace("NAME", name);
        assert_eq!(run(tool, &text), Judged::Passes, "{text}");
    }
    assert_eq!(ways.len(), 4, "{reason}");
}

/// A command that the person denied themselves is refused in words of its own: the ways into the environment could be
/// what they denied.
#[test]
fn a_command_that_the_person_denied_is_refused_without_another_way() {
    struct Of(Denied);
    impl Guards for Of {
        fn look(&self, ask: &Ask) -> Look {
            Look {
                seen: Arc::new(searched(ask)),
                open: true,
                shows: self.0.judges(&ask.subject),
            }
        }
    }
    let commands = ["printenv", "kubectl get secret"].map(|text| text.parse().expect("a command"));
    let guards: Arc<dyn Guards> = Arc::new(Of(Denied::new([], commands)));
    let asked = rules(&guards);
    let files = asked.iter().find(|rule| rule.name().as_str() == FILES);
    let files = files.expect("the rule");
    for (text, denied) in [
        ("printenv NODE_ENV", "printenv"),
        ("printenv", "printenv"),
        ("printenv GITHUB_TOKEN", "printenv"),
        ("kubectl get secret db", "kubectl get secret"),
    ] {
        let ask = runs(&json!({ "command": text }));
        let Some(Verdict::Act(Action::Deny { reason })) = files.evaluate(&ask) else {
            panic!("a refusal");
        };
        assert_eq!(
            reason,
            format!(
                "Hive refuses this call: it runs `{denied}`, which the person denied in `sanitizer.toml`. Go on without it, or ask the person"
            )
        );
    }
}

/// Where the person allowed a file that the rule names, the refusal says how that one passes, and no path.
#[test]
fn a_refusal_beside_an_allowed_file_says_how_that_one_passes() {
    struct Beside;
    impl Guards for Beside {
        fn look(&self, ask: &Ask) -> Look {
            let files = ["/srv/shop/.env.test".parse().expect("a path")];
            let lifted = Lifted {
                files: &files,
                stands: &|_| true,
            };
            Look {
                seen: Arc::new(searched(ask)),
                open: true,
                shows: Denied::new([], []).judges_beside(&ask.subject, lifted),
            }
        }
    }
    let guards: Arc<dyn Guards> = Arc::new(Beside);
    let asked = rules(&guards);
    let files = asked.iter().find(|rule| rule.name().as_str() == FILES);
    let ask = runs(&json!({"command": "cat .env.test"}));
    let Some(Verdict::Act(Action::Deny { reason })) = files.expect("the rule").evaluate(&ask)
    else {
        panic!("a refusal");
    };
    assert_eq!(
        reason,
        "Hive refuses this call: it reads a file that holds secrets, by the rule `**/.env.*` of the sanitizer. The person allowed one file that this rule names in the checkout in which this session runs, and that one is read with `Read` or `Grep` of the harness, by its whole path, letter for letter as the system spells it. A command, a sign for several files and a tool of a connector are refused with it too. Work with any other file that the rule names without showing it, as `source` and `--env-file` do, and in PowerShell `Get-Content` in a pipe to `ForEach-Object` with `SetEnvironmentVariable`, or ask the person"
    );
}

/// Nobody knows what a call shows that was not read, so the person decides, and it is refused where nobody
/// can be asked.
#[test]
fn a_call_that_is_too_long_to_be_read_waits_for_the_person() {
    let long = "a ".repeat(8 * 1024);
    let connector = ToolClass::Connector("files".parse().expect("a name"));
    let of_a_command = "Hive did not read this command, since its input is longer than 16 KiB or nested too deep, so it may show a file that holds secrets, or the environment. Write a long text or script into a file with the tool of the harness that writes files, which is not held for its length, and then run a shorter command that uses that file";
    let of_a_read = "Hive did not read what this call asks for, since its input is longer than 16 KiB or nested too deep, so it may name a file that holds secrets. Make the call with a shorter input, for fewer files at once";
    let deep = (0..200).fold(json!("ls"), |within, _| json!([within]));
    for (tool, class, input, says) in [
        (
            "Bash",
            ToolClass::Execute,
            json!({ "command": deep }),
            of_a_command,
        ),
        ("Read", ToolClass::Read, json!({ "paths": deep }), of_a_read),
        (
            "Bash",
            ToolClass::Execute,
            json!({"command": format!("ls # {long}")}),
            of_a_command,
        ),
        (
            "PowerShell",
            ToolClass::Execute,
            json!({"command": format!("ls # {long}")}),
            of_a_command,
        ),
        (
            "Read",
            ToolClass::Read,
            json!({"file_path": long}),
            of_a_read,
        ),
        (
            "mcp__files__read_files",
            connector,
            json!({"paths": [long]}),
            of_a_read,
        ),
    ] {
        let mut ask = calls(tool, class, &input);
        let held = Action::Hold {
            reason: says.to_owned(),
        };
        assert_eq!(
            answer(&ask, true),
            Some((UNREAD.to_owned(), held)),
            "{tool}"
        );
        ask.can.hold = false;
        assert_eq!(answer(&ask, true), refused(UNREAD, says), "{tool}");
    }
    // The way that the reason names is open: a file is written whatever its length, by the harness's own tool.
    let written = json!({"file_path": "a.py", "content": long.repeat(4)});
    assert_eq!(
        answer(&calls("Write", ToolClass::Write, &written), true),
        None
    );
}

/// The body of a here-document that no shell reads is no reason to hold a call, and a value in it is found all the
/// same: the search looks at the whole text.
#[test]
fn a_long_file_in_a_command_is_searched_and_not_held() {
    let lines = "let value = one.two(\"three\");\n".repeat(1_000);
    let writes = |value: &str| {
        let text = format!("cat > a.rs <<'EOF'\n{lines}{value}\n{lines}EOF\nwc -l a.rs");
        answer(&runs(&json!({ "command": text })), true)
    };
    assert_eq!(writes("one"), None);
    for value in [VALUE, &token()] {
        let said = writes(value);
        assert!(
            matches!(&said, Some((by, Action::Deny { .. })) if by == CALL),
            "{said:?}"
        );
        let said = format!("{said:?}");
        assert!(!said.contains(value), "it says the value");
    }
    // What stands beside it is judged as in a short call.
    let shows = format!("cat > a.rs <<'EOF'\n{lines}EOF\ncat .env");
    assert!(stopped(&runs(&json!({ "command": shows })), FILES).contains("`**/.env`"));
    let to_a_shell = format!("sh <<'EOF'\n{lines}EOF\n");
    assert!(stopped(&runs(&json!({ "command": to_a_shell })), UNREAD).contains("16 KiB"));
}

/// A call of which nobody judged what it shows is refused, also where nothing was found in it.
#[test]
fn a_call_that_nobody_judged_is_refused() {
    struct Late;

    impl Guards for Late {
        fn look(&self, _: &Ask) -> Look {
            Look {
                seen: Arc::new(Seen::clean()),
                open: true,
                shows: Judged::Nobody,
            }
        }
    }

    let late: Arc<dyn Guards> = Arc::new(Late);
    let ask = runs(&json!({"command": "ls"}));
    let Go::Refused { by, reason } = list(&late).answer(&ask).go else {
        panic!("a refusal")
    };
    assert_eq!(by.as_str(), FILES);
    assert!(reason.contains("nobody looked in time"), "{reason}");
}

/// A rule of the person that forbids a push with force.
struct NoForce(RuleName);

impl Rule for NoForce {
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

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::ToolCall { input, .. } = &ask.subject else {
            return None;
        };
        input.get().contains("push --force").then(|| {
            Verdict::Act(Action::Deny {
                reason: "no push with force".to_owned(),
            })
        })
    }
}

/// A list as the interceptor orders it: the rules at the head, one of the person, and the last one.
fn list(guards: &Arc<dyn Guards>) -> Ordered {
    let sanitizer = SanitizerRules::new(rules(guards)).expect("each is answered on the node");
    let mine: Arc<dyn Rule> = Arc::new(NoForce("no-force".parse().expect("a name")));
    <Ordered as RuleList>::new(sanitizer, vec![mine, last(guards)]).expect("a list")
}

/// One yes of the person would run what a rule of theirs forbids, if the question came first.
#[test]
fn a_long_call_that_the_person_forbids_is_refused_and_not_asked_about() {
    let guards: Arc<dyn Guards> = Arc::new(Daemon {
        seen: searched,
        open: true,
    });
    let list = list(&guards);
    let long = "a ".repeat(8 * 1024);
    for (command, refused) in [
        ("git push --force".to_owned(), true),
        (format!("git push --force # {long}"), true),
        (format!("git push # {long}"), false),
    ] {
        let go = list.answer(&runs(&json!({"command": command}))).go;
        match go {
            Go::Refused { by, .. } => assert!(refused && by.as_str() == "no-force"),
            Go::Held { by, .. } => assert!(!refused && by.as_str() == UNREAD),
            other => panic!("{other:?}"),
        }
    }
}

/// A handle can be named by the person as they like, also with a value in it.
#[test]
fn a_name_that_holds_a_value_is_not_said() {
    /// Finds a value whose handle holds another one.
    struct Named;

    impl Finder for Named {
        fn find(&self, text: &[u8]) -> Vec<Hit> {
            let mut hits = Values.find(text);
            for hit in &mut hits {
                if hit.secret == handle("shop/api") {
                    hit.secret = handle(&format!("shop/{VALUE}"));
                }
            }
            hits
        }

        fn longest(&self) -> usize {
            Values.longest()
        }
    }

    let prompt = typed(&format!("{OTHER}\n{VALUE}"));
    let seen = seen(&prompt.subject, &Named);
    assert_eq!(
        seen.stands(),
        Some(
            "a secret in line 1 from character 1 on, the value of `vault:shop/db` in line 2 from character 1 on"
        )
    );
    // Of the members of an input only one is said whose name is no value itself and nothing that a terminal
    // acts on, and that is short enough to be a name.
    let mut input = json!({VALUE: VALUE, "\u{1b}[2J": VALUE, "a\rb": VALUE, "a`b": VALUE});
    input["n".repeat(65)] = VALUE.into();
    let all = stopped(&runs(&input), CALL);
    assert!(
        all.contains("stands the value of `vault:shop/db`. Leave"),
        "{all}"
    );
    for name in [
        "command".to_owned(),
        "n".repeat(64),
        "clé de l'app".to_owned(),
    ] {
        input[&name] = format!("a {VALUE}").into();
        input["plain"] = "nothing".into();
        let reason = stopped(&runs(&input), CALL);
        assert!(
            reason.contains(&format!(", in `{name}`. Leave")),
            "{reason}"
        );
        assert!(!reason.contains(VALUE), "{reason}");
        input[&name] = "".into();
    }
    // Three are said at the most.
    let four = json!({"a": VALUE, "b": VALUE, "c": {"x": [VALUE]}, "d": VALUE});
    let reason = stopped(&runs(&four), CALL);
    assert!(reason.contains(", in `a`, `b`, `c`. Leave"), "{reason}");
}

#[test]
fn a_result_goes_on_with_the_words_in_the_place_of_the_values() {
    assert_eq!(
        answer(&gave(&json!({"stdout": "plain", "code": 1.50})), true),
        None
    );
    let given = json!({"stdout": format!("a={VALUE}\nb={}", token()), "code": 7});
    let Some((by, Action::Rewrite { with })) = answer(&gave(&given), true) else {
        panic!("a rewrite")
    };
    let is: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
    assert_eq!(by, RESULT);
    assert_eq!(
        is,
        json!({"stdout": "a=vault:shop/db\nb=[masked: looks like github-token]", "code": 7})
    );
    let alone = answer(&gave(&json!(VALUE)), true);
    assert!(
        matches!(alone, Some((_, Action::Rewrite { with })) if with.get() == "\"vault:shop/db\"")
    );
}

#[test]
fn while_the_vault_cannot_be_read_nothing_unchecked_is_sent() {
    assert!(matches!(
        answer(&typed("hello"), false),
        Some((_, Action::Hold { reason })) if reason.contains("cannot be read now")
    ));
    assert!(matches!(
        answer(&runs(&json!({"command": "ls"})), false),
        Some((_, Action::Deny { reason })) if reason.contains("cannot be read now")
    ));
    // What is found is told as ever, and a result that has come goes on, masked by what is known.
    assert!(matches!(
        answer(&typed(VALUE), false),
        Some((_, Action::Hold { reason })) if reason.contains("vault:shop/db")
    ));
    assert_eq!(answer(&gave(&json!("plain")), false), None);
    let known = answer(&gave(&json!(token())), false);
    assert!(matches!(known, Some((_, Action::Rewrite { .. }))));
}

/// What was searched as a part of what brought the ask is clean whatever its length, and a vault that closed
/// meanwhile lets nothing by. The files are asked for all the same.
#[test]
fn what_was_found_clean_before_goes_on() {
    let clean = |ask: &Ask, open| {
        let answer = answer_by(ask, |_| Seen::clean(), open);
        answer.map(|(by, _)| by).unwrap_or_default()
    };
    let long = "a ".repeat(SEARCHED_MOST);
    for ask in [
        typed(&long),
        runs(&json!({"command": "ls"})),
        gave(&json!(long)),
    ] {
        assert_eq!(clean(&ask, true), "", "{:?}", ask.point);
    }
    assert_eq!(clean(&runs(&json!({"command": "cat .env"})), true), FILES);
    assert_eq!(clean(&typed("a"), false), PROMPT);
    assert_eq!(clean(&runs(&json!({"command": "ls"})), false), CALL);
}

/// A text in which nothing was found is stopped as well where somebody could not look for all there is, and each
/// reason for that has words of its own.
#[test]
fn a_text_that_is_unchecked_says_why() {
    struct Because(Unchecked);
    impl Guards for Because {
        fn look(&self, _: &Ask) -> Look {
            Look {
                seen: Arc::new(Seen::clean()),
                open: false,
                shows: Judged::Passes,
            }
        }

        fn unchecked(&self) -> Unchecked {
            self.0
        }
    }
    let file = "the file `sanitizer.toml` in the home of Hive does not read, at line 7";
    for (why, words, prompt) in [
        (
            Unchecked::Vault,
            "the vault cannot be read now",
            "when the vault is open",
        ),
        (
            Unchecked::File(7),
            file,
            "Mend that line, of which `hive check` says what is wrong",
        ),
        (
            Unchecked::Changed,
            "what the sanitizer looks for changed",
            "Send it again",
        ),
    ] {
        let guards: Arc<dyn Guards> = Arc::new(Because(why));
        let list = list(&guards);
        let Go::Held { reason, .. } = list.answer(&typed("a")).go else {
            panic!("{why:?}: the prompt is held")
        };
        assert!(
            reason.contains(words) && reason.contains(prompt),
            "{reason}"
        );
        let Go::Refused { reason, .. } = list.answer(&runs(&json!({"command": "ls"}))).go else {
            panic!("{why:?}: the call is refused")
        };
        assert!(
            reason.contains(words) && reason.contains("Make the call again"),
            "{reason}"
        );
        assert_eq!(list.answer(&gave(&json!("a"))), Answer::go_on(), "{why:?}");
    }
}

/// What was seen in one text is said of no other: not of one as long that differs in the middle, of a longer one with
/// the same ends, or of the same signs at another point.
#[test]
fn what_was_seen_is_said_of_its_own_text_alone() {
    let with =
        |middle: &str| typed(&["a".repeat(9000).as_str(), middle, &"b".repeat(9000)].concat());
    let (text, differs, longer) = (with("one"), with("two"), with("seven"));
    let ends_otherwise = typed(&["a".repeat(9003).as_str(), &"c".repeat(9000)].concat());
    let of = OfText::of(&text.subject);
    for seen in [searched(&text), Seen::nobody(&text.subject)] {
        assert!(seen.is_of(&of));
        assert!(!seen.is_of(&OfText::of(&differs.subject)));
        // What was searched as a part of a whole says nothing of which part it is.
        assert!(Seen::clean().is_of(&of));
    }
    // Within the ask only the ends are looked at, so that a long text takes no longer.
    assert!(of.can_be(&text.subject) && of.can_be(&differs.subject));
    assert!(!of.can_be(&longer.subject));
    assert!(!of.can_be(&ends_otherwise.subject));
    let (call, result) = (runs(&json!("one")), gave(&json!("one")));
    assert!(!OfText::of(&call.subject).can_be(&result.subject));
}

/// The answers to a prompt, a call and a result that hold `text`: each is stopped, and the result goes on
/// without it. None of the reasons holds the value.
fn is_stopped_as_unsearched(text: &str, seen: fn(&Ask) -> Seen, why: &str) {
    let prompt = answer_by(&typed(text), seen, true);
    let Some((_, Action::Hold { reason: held })) = prompt else {
        panic!("{prompt:?}")
    };
    let call = answer_by(&runs(&json!({"content": text})), seen, true);
    let Some((by, Action::Deny { reason: refused })) = call else {
        panic!("{call:?}")
    };
    assert_eq!(by, CALL);
    for reason in [held, refused] {
        assert!(reason.contains(why), "{reason}");
        assert!(!reason.contains(VALUE), "{reason}");
    }
    let output =
        json!({"type": "text", "stdout": text, "stderr": "", "interrupted": false, "lines": 7});
    let result = answer_by(&gave(&output), seen, true);
    let Some((_, Action::Rewrite { with })) = result else {
        panic!("{result:?}")
    };
    // The harness takes a result alone that has the shape of the one that came.
    let mut is: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
    let words = is["stdout"].take();
    assert!(
        words
            .as_str()
            .is_some_and(|words| words.starts_with("[withheld: ")),
        "{words}"
    );
    let rest =
        json!({"type": "text", "stdout": null, "stderr": "", "interrupted": false, "lines": 7});
    assert_eq!(is, rest);
}

/// A chain of escapes takes more layers than are read, also where no value was found until then.
#[test]
fn a_text_that_cannot_be_searched_to_its_end_is_not_sent() {
    let chain = format!("{}u0041", "\\".repeat(1 << 18));
    for text in [chain.clone(), format!("{chain}{VALUE}")] {
        assert!(
            matches!(mask(text.as_bytes(), &Values), Masked::Held(_)),
            "the case is none"
        );
        is_stopped_as_unsearched(&text, searched, "has too many layers of escapes");
    }
    // What was found until then is said.
    let reason = stopped(&typed(&format!("{VALUE} {chain}")), PROMPT);
    assert!(
        reason.contains("In it stands the value of `vault:shop/db`."),
        "{reason}"
    );
}

/// A text that is made to take long: rows of the beginning of a token between chains of escapes of two kinds. A
/// few KB of it take longer than an ask has.
fn made_to_take_long(size: usize) -> String {
    let unit = format!("ghs_ghs_ghs_ghs_{}%25252525", "\\".repeat(16));
    format!("{VALUE}\n{}", unit.repeat(size / unit.len()))
}

#[test]
fn a_text_that_is_longer_or_takes_longer_than_a_search_may_is_not_sent() {
    let long = format!("{VALUE} {}", "a ".repeat(SEARCHED_MOST / 2));
    is_stopped_as_unsearched(&long, searched, "is too long to be searched");
    is_stopped_as_unsearched(
        &made_to_take_long(512 * 1024),
        searched,
        "layers of escapes",
    );
    // A long result keeps what could be read of it, and is not said to be searched.
    let output = json!({"stdout": long, "stderr": format!("a {VALUE}"), "file": "a.rs"});
    let one = json!({"stdout": long, "file": "a.rs"});
    for output in [&output, &one] {
        let seen = searched(&gave(output));
        assert_eq!(seen.unsearched(), Some(Unsearched::Long));
        assert!(!seen.is_clean());
    }
    let short = searched(&gave(&json!({"stdout": VALUE})));
    assert_eq!((short.unsearched(), short.is_clean()), (None, false));
    let Some((_, Action::Rewrite { with })) = answer(&gave(&output), true) else {
        panic!("a rewrite")
    };
    let is: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
    assert_eq!(is["stderr"], "a vault:shop/db");
    assert_eq!(is["file"], "a.rs");
    // One of many short strings does not grow with the words for each.
    let many: Vec<String> = (0..SEARCHED_MOST / 2).map(|n| format!("{n:07}")).collect();
    let Some((_, Action::Rewrite { with })) = answer(&gave(&json!(many)), true) else {
        panic!("a rewrite")
    };
    assert!(
        with.get().len() <= SEARCHED_MOST + 100,
        "{}",
        with.get().len()
    );
}

/// What goes on in the place of a long result is written before the ask, and is no longer than what is searched:
/// it is copied within the ask. It stays the JSON that its tool gives, with shorter lists.
#[test]
fn a_long_result_that_was_not_searched_goes_on_as_a_short_one_of_its_shape() {
    let long = 8 * SEARCHED_MOST;
    let numbers =
        json!({"rows": vec![7; long / 2], "said": VALUE, "of": {"count": 3, "more": [[1], [2]]}});
    let words = json!(vec![json!({"id": "a", "said": "b c"}); long / 23]);
    let text = json!({"stdout": format!("{VALUE} ").repeat(long / 20), "stderr": "", "code": 0});
    for (output, keeps) in [(&numbers, true), (&words, true), (&text, false)] {
        let ask = gave(output);
        for seen in [Seen::nobody(&ask.subject), searched(&ask)] {
            let with = seen.masked().expect("another goes on").get();
            assert!(!with.contains(VALUE));
            assert!(with.len() < SEARCHED_MOST + 1024, "{}", with.len());
            assert_eq!(with.len() > SEARCHED_MOST / 2, keeps);
            let is: serde_json::Value = serde_json::from_str(with).expect("JSON");
            if let Some(members) = output.as_object() {
                let names: Vec<_> = is.as_object().expect("an object").keys().collect();
                assert_eq!(names, members.keys().collect::<Vec<_>>());
                assert_eq!(is["of"]["count"], output["of"]["count"]);
                assert_eq!(is["code"], output["code"]);
            } else {
                assert_eq!(is[0]["id"], output[0]["id"]);
            }
        }
    }
}

/// An image whose data holds a value, is too long to be searched or was searched by nobody is still an image as it goes
/// on, and one in which nothing was found goes on as it came.
#[test]
fn an_image_in_a_result_stays_an_image() {
    let image = |data: &str| json!({"type": "image", "file": {"base64": data, "type": "image/png", "originalSize": 7}});
    let shown = |result: &serde_json::Value| {
        let is = &result["file"]["base64"];
        is.as_str().expect("its data").to_owned()
    };
    let clean = "iVBORw0KGgo".repeat(9);
    let point = {
        let ask = gave(&image(&clean));
        assert_eq!(answer(&ask, true), None);
        let seen = Seen::nobody(&ask.subject);
        let with = seen.masked().expect("another goes on").get();
        shown(&serde_json::from_str(with).expect("JSON"))
    };
    let long = format!("{}{VALUE}", clean.repeat(SEARCHED_MOST / 90));
    for data in [format!("{clean}{VALUE}{clean}"), long] {
        let ask = gave(&image(&data));
        let Some((_, Action::Rewrite { with })) = answer(&ask, true) else {
            panic!("a rewrite")
        };
        let is: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
        assert_eq!(is, image(&shown(&is)));
        let begins = shown(&is).starts_with("iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB");
        assert!(begins && shown(&is).len() < 200, "{is}");
        assert_eq!(shown(&is), point);
    }
    // The forms of a tool that reads, of a provider and of a connector, of which nobody searched one.
    let forms: [fn(&str) -> serde_json::Value; 3] = [
        |data| json!({"type": "image", "file": {"base64": data, "type": "image/png"}}),
        |data| json!([{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}}]),
        |data| json!({"content": [{"type": "image", "data": data, "mimeType": "image/png"}]}),
    ];
    for form in forms {
        let ask = gave(&form(&clean));
        for seen in [Seen::nobody(&ask.subject), Seen::nothing(&ask.subject)] {
            let with = seen.masked().expect("another goes on").get();
            let is: serde_json::Value = serde_json::from_str(with).expect("JSON");
            assert_eq!(is, form(&point));
            assert!(seen.is_without_an_image());
        }
    }
}

/// What a pattern finds by chance within the data of an image or a document is no secret, so the result goes on as it
/// came: also beside a secret, and where the result is searched string by string. A value of the vault is found there all
/// the same, and so is what a pattern finds in a text that only says that it is an image.
#[test]
fn an_image_that_holds_a_key_by_chance_goes_on_as_it_came() {
    // Neither letters nor digits stand beside them, as beside one of 32 places in a row.
    let key = format!("AKIA{}", "A2B3C4D5".repeat(2));
    let of_a_person = "itkA2b3C4d5E6";
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6";
    let pdf = "JVBERi0xLjcKJeLjz9MKMSAwIG9iago8PC9U";
    let chance = |begins: &str| format!("{begins}/{key}+{of_a_person}/AAAA");
    let forms: [fn(&str) -> serde_json::Value; 4] = [
        |data| json!({"type": "image", "file": {"base64": data, "type": "image/png"}}),
        |data| json!([{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}}]),
        |data| json!({"content": [{"type": "image", "data": data, "mimeType": "image/png"}]}),
        |data| json!({"stdout": format!("data:image/png;base64,{data}"), "isImage": true}),
    ];
    let document = |data: &str| {
        let source = json!({"type": "base64", "media_type": "application/pdf", "data": data});
        json!([{"type": "document", "source": source}])
    };
    let finder = || {
        let added = Added {
            name: "of-a-person".parse().expect("a name"),
            project: None,
            form: "itk[A-Za-z0-9]{10}".parse().expect("a form"),
        };
        Both(Patterns::new([added]))
    };
    let seen_in = |result: &serde_json::Value| seen(&gave(result).subject, &finder());
    let goes_on = |result: &serde_json::Value| -> Option<serde_json::Value> {
        let seen = seen_in(result);
        let with = seen.masked()?;
        Some(serde_json::from_str(with.get()).expect("JSON"))
    };
    let words = |text: &str| json!({"type": "text", "text": text});
    let token = token();
    let is_masked = words("a [masked: looks like github-token] b");
    // Longer than a search reads, so that each string is searched by itself.
    let long = "a pear, ".repeat(SEARCHED_MOST / 8 + 1);
    let mut results: Vec<_> = forms.iter().map(|form| form(&chance(png))).collect();
    results.push(document(&chance(pdf)));
    for result in results {
        assert!(seen_in(&result).is_clean(), "{result}");
        // Beside a secret, and beside a text that is not searched.
        for (beside, now) in [
            (format!("a {token} b"), Some(&is_masked)),
            (long.clone(), None),
        ] {
            let both = json!([words(&beside), result]);
            let goes_on = goes_on(&both).expect("another goes on");
            assert_eq!(goes_on[1], result);
            assert!(now.is_none_or(|now| goes_on[0] == *now), "{result}");
        }
        // Beside strings whose escapes stand in too many orders together, so that each is searched by itself alone.
        let (one, other) = (
            format!("\\{}", "x5c".repeat(12)),
            format!("%{}", "25".repeat(12)),
        );
        let layers = json!([one, other, result]);
        assert_eq!(seen_in(&layers).unsearched(), Some(Unsearched::Layers));
        assert_eq!(goes_on(&layers), Some(layers));
    }
    // What stands in it as a value, or beside a value in the same data, makes the image give way.
    for data in [format!("{png}A{VALUE}"), format!("{}A{VALUE}", chance(png))] {
        for form in forms {
            let result = form(&data);
            let seen = seen_in(&result);
            assert!(seen.is_without_an_image(), "{result}");
            assert!(seen.secrets().contains(&handle("shop/db")), "{result}");
        }
    }
    // What says that it is an image and is none, and the same signs in a text.
    for form in forms {
        for data in [
            chance(""),
            chance("iVBORw0KGgo"),
            chance(pdf),
            format!("{} ", chance(png)),
        ] {
            assert_eq!(seen_in(&form(&data)).secrets().len(), 2, "{data}");
        }
    }
    assert_eq!(seen_in(&words(&chance(png))).secrets().len(), 2);
}

/// A value with a handle whose signs are all of base64 leaves the data that of an image, and is found in it all the same,
/// as it is, in hex and in base64: beside what a pattern finds there by chance, and where each string is searched by itself.
/// That holds for a value of the vault and for a key of Hive itself.
#[test]
fn a_value_of_letters_is_found_in_the_data_of_an_image() {
    let value = "Planted0f3b7c61d2Value";
    let hex: String = value.bytes().map(|byte| format!("{byte:02x}")).collect();
    let writings = [
        value,
        &hex,
        // In base64, with nothing, one byte and two bytes before it.
        "UGxhbnRlZDBmM2I3YzYxZDJWYWx1ZQ",
        "LlBsYW50ZWQwZjNiN2M2MWQyVmFsdWU",
        "Li5QbGFudGVkMGYzYjdjNjFkMlZhbHVl",
    ];
    let key = format!("AKIA{}", "A2B3C4D5".repeat(2));
    let long = "a pear, ".repeat(SEARCHED_MOST / 8 + 1);
    let patterns = Patterns::new([]);
    for name in ["shop/db", "hive/api-token"] {
        let known = Planted::new(&[(value, &format!("vault:{name}"))]);
        let both = Together {
            known: &known,
            patterns: &patterns,
        };
        for (nth, writing) in writings.iter().enumerate() {
            let is_found = |chance: &str, long: &str| {
                let data =
                    format!("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6/{chance}/{writing}/AAAA");
                let image = json!({"type": "image", "data": data, "mimeType": "image/png"});
                let result = json!([image, long]);
                // With the value in it the data is that of an image still.
                assert_eq!(data_in(result.to_string().as_bytes()).len(), 1);
                let seen = seen(&gave(&result).subject, &both);
                // Once the value gave way the data is that of no image, and the chance find can be told beside it.
                assert!(seen.secrets().contains(&handle(name)), "{nth} {name}");
                assert!(seen.is_without_an_image());
                let goes_on = seen.masked().expect("another goes on").get();
                assert!(!goes_on.contains(writing) && !goes_on.contains(&key));
            };
            is_found("", "");
            is_found(&key, "");
            is_found(&key, &long);
        }
    }
}

/// The data of an image is searched for the values of the vault as it is read by itself, and not only where the line is
/// searched as a whole once more, which a line of too many layers is not.
#[test]
fn a_value_gives_way_in_the_data_of_an_image_that_is_read_by_itself() {
    let known = Planted::new(&[("Planted0f3b/7c61d2Value", "vault:shop/db")]);
    let both = Together {
        known: &known,
        patterns: &Patterns::new([]),
    };
    let key = format!("AKIA{}", "A2B3C4D5".repeat(2));
    // As it is, and with the slash as an escape, as some programs write JSON.
    for writing in ["Planted0f3b/7c61d2Value", "Planted0f3b\\/7c61d2Value"] {
        let image = format!(
            "{{\"type\":\"image\",\"data\":\"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6/{key}/{writing}/AAAA\"}}"
        );
        assert_eq!(data_in(image.as_bytes()).len(), 1, "{image}");
        let found = by_strings(image.as_bytes(), &both, usize::MAX, usize::MAX).expect("JSON");
        let [(token, Masked::Rewritten(now))] = found.as_slice() else {
            panic!("one string gives way, of {image}: {}", found.len());
        };
        assert!(image[token.at.clone()].contains(writing));
        let places: Vec<_> = now.places().iter().flat_map(|one| &one.secrets).collect();
        assert_eq!(places, [&handle("shop/db")], "the key is there by chance");
    }
}

/// A pattern of a person can reach out of the data of an image into what stands behind it, and is found then.
#[test]
fn what_reaches_out_of_the_data_of_an_image_is_found() {
    let data = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6QUJD";
    let result = json!([{"type": "image", "data": data, "name": "a-pear-of-the-shop"}]);
    for (form, is_found) in [
        ("QUJD[\",:a-z]{10}", true),
        ("BCAA[A-Z0-9]{8}", false),
        // To the last sign of the data, and no further.
        ("BCAA[A-Z0-9]{9}", false),
    ] {
        let added = Added {
            name: "of-a-person".parse().expect("a name"),
            project: None,
            form: form.parse().expect("a form"),
        };
        let seen = seen(&gave(&result).subject, &Both(Patterns::new([added])));
        assert_eq!(seen.is_clean(), !is_found, "{form}");
    }
}

/// A link that was signed for an upload holds the id of the key that signed it. The call that uses it runs, and the
/// result that brings it goes on as it came.
#[test]
fn a_signed_link_is_no_secret() {
    let id = format!("ASIA{}", "A2B3C4D5".repeat(2));
    let link = format!(
        "https://pears.s3.example/a.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential={id}%2F20260102%2Feu-west-1%2Fs3%2Faws4_request&X-Amz-Signature=0a1b2c"
    );
    let command = json!({"command": format!("curl -T a.zip '{link}'")});
    assert_eq!(answer(&runs(&command), true), None);
    let result = json!({"stdout": json!({"url": link}).to_string(), "stderr": ""});
    assert_eq!(answer(&gave(&result), true), None);
    assert_eq!(answer(&typed(&format!("Send it to {link}")), true), None);
    // The id by itself is found as before.
    let command = json!({"command": format!("aws configure set aws_access_key_id {id}")});
    let reason = stopped(&runs(&command), CALL);
    assert!(
        reason.contains("what looks like `aws-access-key`"),
        "{reason}"
    );
}

/// The model is told of an image that gave way, since one of a single point says nothing of what it stands for: of one
/// that holds a value, of one in which nothing was found and which is too long, and of one that nobody searched.
#[test]
fn a_result_without_its_image_says_so() {
    let image = |data: &str| json!([{"type": "image", "data": data, "mimeType": "image/png"}]);
    let clean = "iVBORw0KGgo".repeat(9);
    let long = clean.repeat(SEARCHED_MOST / clean.len() + 1);
    let told = |ask: &Ask, seen| {
        let guards = Before::of(ask, seen);
        let answer = list(&guards).answer(ask);
        says_it_is_cut(&guards, ask, answer).context
    };
    let holds = format!("{clean}{VALUE}");
    for (data, is_searched, is_told) in [
        (&holds, true, true),
        (&long, true, true),
        (&clean, false, true),
        (&clean, true, false),
    ] {
        let mut ask = gave(&image(data));
        for can in [true, false] {
            ask.can.add_context = can;
            let seen = if is_searched {
                searched(&ask)
            } else {
                Seen::nobody(&ask.subject)
            };
            let context = told(&ask, seen);
            assert_eq!(context.len(), usize::from(is_told && can), "{}", data.len());
            let is_said = |text: &String| text.contains("withheld an image or a document");
            assert!(context.iter().all(is_said));
        }
    }
    // One that is cut besides says both.
    let both = json!({"rows": vec![7; SEARCHED_MOST], "of": image(&clean)});
    let ask = gave(&both);
    assert_eq!(told(&ask, Seen::nobody(&ask.subject)).len(), 2);
    // Beside a prompt nothing is said.
    let prompt = unsearched(&typed("Say hello.").subject, Unsearched::Nobody);
    assert_eq!(prompt.expect("a hold").1, [""; 0]);
}

/// A long result with a value in its words has an image beside them: whether its data stays or gives way, it is that of
/// an image.
#[test]
fn an_image_beside_a_value_in_a_long_result_stays_an_image() {
    let block = |data: &str| json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}});
    for times in [1, SEARCHED_MOST / 11 + 9, SEARCHED_MOST / 4] {
        let data = "iVBORw0KGgo".repeat(times);
        let words = json!({"type": "text", "text": format!("a {VALUE} b")});
        let Some((_, Action::Rewrite { with })) =
            answer(&gave(&json!([words, block(&data)])), true)
        else {
            panic!("a rewrite")
        };
        assert!(!with.get().contains(VALUE), "{times}");
        let is: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
        let shown = is[1]["source"]["data"].as_str().expect("its data");
        assert_eq!(is[1], block(shown), "{times}");
        let is_an_image = |sign: u8| sign.is_ascii_alphanumeric() || b"+/=".contains(&sign);
        assert!(
            !shown.is_empty() && shown.bytes().all(is_an_image),
            "{times}"
        );
    }
}

/// Each string of it was searched to its end, and the whole was not: a value can still stand across two of them.
#[test]
fn a_result_whose_strings_alone_were_searched_is_not_said_to_be_searched() {
    let one = format!("\\{}", "x5c".repeat(12));
    let other = format!("%{}", "25".repeat(12));
    for said in ["a", VALUE] {
        let seen = searched(&gave(&json!({"a": one, "b": other, "said": said})));
        assert_eq!(seen.unsearched(), Some(Unsearched::Layers), "{said}");
        assert!(!seen.is_clean());
        assert_eq!(seen.secrets().len(), usize::from(said == VALUE));
    }
}

/// The name of a member that is a value does not stay in a long result either.
#[test]
fn a_value_in_the_name_of_a_member_gives_way_in_a_long_result() {
    let finder =
        crate::sanitizer::tests::Planted::new(&[("plantedvalueofletters", "vault:shop/db")]);
    let output = json!({"plantedvalueofletters": 1, "rows": vec!["some words"; SEARCHED_MOST / 8]});
    let seen = seen(&gave(&output).subject, &finder);
    let with = seen.masked().expect("another goes on").get();
    assert!(
        with.starts_with("{\"vault:shop/db\":1,\"rows\":["),
        "{:.80}",
        with
    );
    assert!(with.len() < SEARCHED_MOST + 1024);
    assert_eq!(seen.secrets().len(), 1);
}

/// What nobody searched counts for nothing, however short and harmless it is.
#[test]
fn a_text_that_nobody_searched_is_not_sent() {
    let nobody: fn(&Ask) -> Seen = |ask| Seen::nobody(&ask.subject);
    is_stopped_as_unsearched("Say hello.", nobody, "was not searched for secrets in time");
    let Some((_, Action::Rewrite { with })) =
        answer_by(&gave(&json!({VALUE: VALUE})), nobody, true)
    else {
        panic!("a rewrite")
    };
    assert!(!with.get().contains(VALUE), "{}", with.get());
    // A result in which nothing stands that could be a value goes on as it came.
    let short = gave(&json!({"interrupted": false, "code": 7, "type": "text"}));
    assert_eq!(answer_by(&short, nobody, true), None);
    // An ask that nobody put down is no better.
    let nothing: fn(&Ask) -> Seen = |ask| Seen::nothing(&ask.subject);
    is_stopped_as_unsearched(
        "Say hello.",
        nothing,
        "was not searched for secrets in time",
    );
    assert_eq!(answer_by(&short, nothing, true), None);
    // Of its result the shape stays up to 64 KB, and of a longer one words go on alone.
    let words = "[withheld: it was not searched for secrets in time]";
    let of_length = |length: usize| {
        let empty = json!({"stdout": ""}).to_string().len();
        gave(&json!({"stdout": "a".repeat(length - empty)}))
    };
    for (length, with) in [
        (64 * 1024, json!({"stdout": words})),
        (64 * 1024 + 1, json!(words)),
    ] {
        let Some((_, Action::Rewrite { with: is })) = answer_by(&of_length(length), nothing, true)
        else {
            panic!("a rewrite")
        };
        assert_eq!(is.get(), with.to_string(), "{length}");
    }
}

/// Where a name gave way, the rest of the result is written over and searched once more. Words go on alone where a
/// secret stays in that, and what this search alone found is named as well.
#[test]
fn a_result_in_which_a_secret_stays_gives_way_to_words() {
    let finder = crate::sanitizer::tests::Planted::new(&[])
        .and_pattern("masked: looks", "greedy")
        .and_pattern("[masked]", "greedier")
        .and_pattern("rows", "text")
        .and_pattern("[\"[withheld", "across");
    let output = json!({"anameofmanyletters": 1, "rows": vec!["some words"; SEARCHED_MOST / 8]});
    let seen = seen(&gave(&output).subject, &finder);
    let with = seen.masked().expect("another goes on").get();
    let words = "\"[withheld: it is too long to be searched for secrets]\"";
    assert_eq!(with, words);
    assert_eq!((seen.secrets().len(), seen.is_cut()), (4, false));
    let stands = seen.stands().expect("what was found has names");
    assert!(stands.contains("`across`"), "{stands}");
}

/// The model is told that a result was cut, by the list as where it did not answer, and of no other.
#[test]
fn a_result_that_was_cut_says_so() {
    let numbers = json!({"rows": vec![7; SEARCHED_MOST], "said": VALUE});
    let text = json!({"stdout": format!("{VALUE} ").repeat(SEARCHED_MOST / 20)});
    let told = |ask: &Ask, seen| {
        let guards = Before::of(ask, seen);
        let answer = list(&guards).answer(ask);
        assert!(answer.rewritten.is_some());
        says_it_is_cut(&guards, ask, answer).context
    };
    for (output, is_cut) in [
        (&numbers, true),
        (&text, false),
        (&json!({"said": VALUE}), false),
    ] {
        let mut ask = gave(output);
        for can in [true, false] {
            ask.can.add_context = can;
            for seen in [Seen::nobody(&ask.subject), searched(&ask)] {
                assert_eq!(seen.is_cut(), is_cut);
                let context = told(&ask, seen);
                assert_eq!(context.len(), usize::from(is_cut && can));
                let is_said = |text: &String| text.contains("is not all that the tool gave");
                assert!(context.iter().all(is_said));
            }
        }
    }
    // What stands in the place of each value makes a result longer than what came, and it is cut then too.
    let finder = crate::sanitizer::tests::Planted::new(&[]).and_pattern("plantedtext1", "text");
    let many = gave(&json!(vec!["plantedtext1"; SEARCHED_MOST / 20]));
    let seen = seen(&many.subject, &finder);
    assert_eq!((seen.unsearched(), seen.is_cut()), (None, true));
    assert_eq!(told(&many, seen).len(), 1);
    // Where the harness lets no result be written over, the one that came goes on, and all of it.
    let mut ask = gave(&numbers);
    ask.can.rewrite = false;
    let guards = Before::of(&ask, searched(&ask));
    let answer = list(&guards).answer(&ask);
    assert_eq!(answer.rewritten.as_deref().map(RawValue::get), None);
    assert_eq!(says_it_is_cut(&guards, &ask, answer).context, [""; 0]);
}

/// Knows what was seen in the one ask that is long and what its call shows, and that every other holds a value.
struct Before {
    long: Look,
    other: Look,
}

impl Before {
    /// Whoever makes the ask `long` gives `seen` of it.
    fn of(long: &Ask, seen: Seen) -> Arc<dyn Guards> {
        let look = |ask: &Ask, seen| Look {
            seen: Arc::new(seen),
            open: true,
            shows: Denied::new([], []).judges(&ask.subject),
        };
        let other = typed(VALUE);
        Arc::new(Self {
            long: look(long, seen),
            other: look(&other, searched(&other)),
        })
    }
}

impl Guards for Before {
    fn look(&self, ask: &Ask) -> Look {
        let is_other = matches!(&ask.subject, Subject::Prompt { text, .. } if text == VALUE);
        if is_other { &self.other } else { &self.long }.clone()
    }
}

/// Holds that a list which goes by `guards` stops `ask` in the time that an ask has, and the prompt of another
/// session behind it, in which a value stands. A thread can wake late on a busy machine, so one of several tries
/// has to be in time.
fn is_stopped_in_time(guards: &Arc<dyn Guards>, ask: &Ask, what: &str) {
    let is_stopped = |asked: &Asked| {
        let Asked::Answered(answer) = asked else {
            return false;
        };
        assert!(
            answer.go != Go::On || answer.rewritten.is_some(),
            "{what}: {:?}",
            answer.go
        );
        true
    };
    let in_time = (0..50).any(|_| {
        // One that was late once is busy for as long as it takes, so each try has a thread of its own.
        let asker = Asker::start(list(guards)).expect("a thread");
        is_stopped(&asker.ask(ask.clone(), ASK_MOST))
            && is_stopped(&asker.ask(typed(VALUE), ASK_MOST))
    });
    assert!(in_time, "no answer in time: {what}");
}

/// The rules answer within the time of an ask whatever its length, since none of them searches. A search of
/// each of these texts takes longer than an ask has in each try.
#[test]
fn an_ask_with_a_long_text_is_answered_in_time_and_holds_up_no_other() {
    let value = format!("a {VALUE}\n");
    let megabyte = format!("{value}{}", "let a = 1;\n".repeat(95_000));
    let ten = format!("{value}{}", "let a = 1;\n".repeat(950_000));
    let made = made_to_take_long(8 * 1024);
    for ask in [
        typed(&megabyte),
        runs(&json!({"command": "x", "content": megabyte})),
        gave(&json!({"stdout": megabyte})),
        typed(&made),
        gave(&json!({"stdout": made})),
        gave(&json!({"stdout": ten})),
    ] {
        let guards = Before::of(&ask, searched(&ask));
        is_stopped_in_time(&guards, &ask, &format!("{:?}", ask.point));
    }
}

/// A result of `bytes` bytes that is `unit` over and over in a list, behind a value.
fn listed(unit: &str, bytes: usize) -> Ask {
    let many = vec![unit; bytes / (unit.len() + 1)].join(",");
    let output = RawValue::from_string(format!(r#"["{VALUE}",{many}]"#)).expect("JSON");
    let mut ask = gave(&json!(null));
    ask.subject = ask.subject.rewritten(&output).expect("a result");
    ask
}

/// Where the list gives no answer in time, whoever asked gives on what was known before: no value goes on, however
/// busy the machine is.
#[test]
fn what_was_known_before_holds_where_the_list_does_not_answer() {
    let guards: Arc<dyn Guards> = Arc::new(Daemon {
        seen: |ask| seen(&ask.subject, &Both(Patterns::new([]))),
        open: true,
    });
    let list = list(&guards);
    let after = |ask: &Ask| {
        let can = ask.can.and(ask.point.most()).refuse;
        let all: Vec<Arc<dyn Rule>> = list.rules().map(|(rule, _)| Arc::clone(rule)).collect();
        let lost = Unreachables::of(&all).answer(ask.point, Answered::Node, can);
        unreached(&guards, ask, lost)
    };
    // It is what the list would have said.
    for ask in [
        typed(VALUE),
        typed("a"),
        runs(&json!({"command": format!("echo {VALUE}")})),
        runs(&json!({"command": "cat .env"})),
        gave(&json!({"stdout": VALUE, "code": 1})),
        gave(&json!({"stdout": "a"})),
    ] {
        assert_eq!(after(&ask), list.answer(&ask), "{:?}", ask.subject);
    }
    // A call in which nothing was found stays refused, since another rule may close it.
    let call = runs(&json!({"command": "ls"}));
    assert_eq!(list.answer(&call).go, Go::On);
    assert!(matches!(after(&call).go, Go::Refused { .. }));
    // Where the harness lets nothing be held or written over, nothing is, and a rule says nothing at a point that
    // is not its own.
    let mut one = typed(VALUE);
    one.can = Can::default();
    assert_eq!(after(&one), Answer::go_on());
    let mut asked = runs(&json!({"command": VALUE}));
    asked.point = Point::PermissionRequested;
    assert_eq!(after(&asked), list.answer(&asked));
}

/// A result as long as a hook brings one, and of the shapes that take longest to write over, goes on without the
/// value in the time of an ask: where nobody searched it, or not in time, and where a search found it.
#[test]
fn a_long_result_that_was_written_over_before_goes_on_in_time() {
    const HOOK: usize = 8 * 1024 * 1024;
    let row =
        r#"{"path":"crates/a/src/one.rs","line":7,"ok":true,"none":null,"text":"let a = 1;"}"#;
    for (what, unit) in [("rows", row), ("numbers", "1"), ("empties", r#""""#)] {
        let ask = listed(unit, HOOK);
        let guards = Before::of(&ask, Seen::nobody(&ask.subject));
        is_stopped_in_time(&guards, &ask, &format!("{what}, which nobody searched"));
        // The search itself takes some seconds of a test at that length.
        let ask = listed(unit, HOOK / 16);
        let guards = Before::of(&ask, searched(&ask));
        is_stopped_in_time(&guards, &ask, &format!("{what}, which were searched"));
    }
}

/// A call whose words take longest to be judged is answered in the time of an ask, since that was done before: it
/// passes, or it is too long to be read, and the person is asked.
#[test]
fn a_call_that_takes_long_to_judge_holds_up_no_other() {
    let cat = |word: &str| {
        let words = format!("{word} ").repeat(15 * 1024 / (word.len() + 1));
        runs(&json!({"command": format!("cat {words}")}))
    };
    let of = |name: &str, input: &serde_json::Value| {
        let mut ask = runs(input);
        if let Subject::ToolCall {
            tool: of, class, ..
        } = &mut ask.subject
        {
            *of = tool(name);
            *class = Some(ToolClass::Connector("files".parse().expect("a name")));
        }
        ask
    };
    let braces = format!("{}{}", "{".repeat(206), "{a,b}".repeat(10));
    let paths: Vec<String> = (0..10_000).map(|n| format!("src/{n}/a.rs")).collect();
    let rows = "a row of a sheet, ".repeat(120_000);
    let cases = [
        ("letters", cat("a"), Judged::Passes),
        ("short names", cat("a.rs"), Judged::Passes),
        ("braces", cat(&braces), Judged::Passes),
        (
            "paths",
            of("mcp__files__read_many", &json!({"paths": paths})),
            Judged::Unread,
        ),
        (
            "a sheet",
            of("mcp__files__update_spreadsheet", &json!({"rows": rows})),
            Judged::Passes,
        ),
    ];
    for (what, mut ask, shows) in cases {
        assert_eq!(Denied::new([], []).judges(&ask.subject), shows, "{what}");
        if shows == Judged::Unread {
            let guards = Before::of(&ask, Seen::clean());
            is_stopped_in_time(&guards, &ask, what);
        }
        // One that passes says nothing, so a value stands in it as well.
        let guards = Before::of(&ask, searched(&typed(VALUE)));
        is_stopped_in_time(&guards, &ask, what);
        ask.can.hold = false;
        is_stopped_in_time(&guards, &ask, what);
    }
}

#[test]
fn nothing_is_held_refused_or_rewritten_where_the_harness_lets_no_answer_act() {
    let by_hand = |mut ask: Ask| {
        ask.can = Can::default();
        ask
    };
    for ask in [
        typed(VALUE),
        runs(&json!({"command": format!("cat .env {VALUE}")})),
        gave(&json!(VALUE)),
    ] {
        assert!(answer(&ask, true).is_some());
        for open in [true, false] {
            assert_eq!(answer(&by_hand(ask.clone()), open), None);
        }
    }
}

#[test]
fn a_call_alone_is_refused_where_nobody_can_be_asked() {
    let guards: Arc<dyn Guards> = Arc::new(Daemon {
        seen: searched,
        open: true,
    });
    for rule in rules(&guards).into_iter().chain([last(&guards)]) {
        let calls = rule.points().contains(&Point::ToolAboutToRun);
        assert_eq!(
            rule.unreachable() == Unreachable::Closed,
            calls,
            "{}",
            rule.name()
        );
        assert_eq!(
            (rule.answered(), rule.runs()),
            (Answered::Node, Runner::Code)
        );
        assert!(!rule.reports_only());
    }
}

#[test]
fn what_was_found_is_told_by_its_names_each_once() {
    let text = format!("{VALUE} {OTHER} {VALUE}");
    let both = [handle("shop/db"), handle("shop/api")];
    let long = "a ".repeat(SEARCHED_MOST / 2);
    for ask in [
        typed(&text),
        runs(&json!({"command": text})),
        gave(&json!({"stdout": text})),
        // Also where the result is read string by string.
        gave(&json!({"stdout": text, "stderr": long})),
    ] {
        assert_eq!(searched(&ask).secrets(), both, "{:?}", ask.point);
        assert!(!searched(&ask).is_clean());
    }
    assert!(searched(&typed("plain")).is_clean());
}

proptest! {
    /// Whatever stands around a value: a launched session sends none, no reason holds it, and a result
    /// that goes on holds none.
    #[test]
    fn no_value_goes_in_and_none_stands_in_a_reason(before in ".{0,30}", after in ".{0,30}") {
        let text = format!("{before}{VALUE}{after}");
        for ask in [typed(&text), runs(&json!({"command": text.clone(), "x": [text.clone()]}))] {
            match answer(&ask, true) {
                Some((_, Action::Hold { reason } | Action::Deny { reason })) => {
                    prop_assert!(!reason.contains(VALUE), "{}", reason);
                }
                other => prop_assert!(false, "{:?}", other),
            }
        }
        match answer(&gave(&json!({"stdout": text, "n": [1, null]})), true) {
            Some((_, Action::Rewrite { with })) => prop_assert!(!with.get().contains(VALUE)),
            other => prop_assert!(false, "{:?}", other),
        }
    }
}

/// Whoever answers in the place of a list that was not heard in time says what its rules say of a text that nobody
/// searched, and nothing of what holds no text or is closed by another rule. The list names the rule at each point.
#[test]
fn who_answers_for_the_list_says_what_its_rules_say_of_an_unsearched_text() {
    let nobody: fn(&Ask) -> Seen = |ask| Seen::nobody(&ask.subject);
    let guards: Arc<dyn Guards> = Arc::new(Daemon {
        seen: nobody,
        open: true,
    });
    // The rule at a point that searches what passes there and does not close it.
    let list = list(&guards);
    let searched_at = |point: Point| {
        let mut rules = list.rules().map(|(rule, _)| rule);
        let found = rules
            .find(|rule| rule.unreachable() == Unreachable::Open && rule.points().contains(&point));
        found.map(|rule| rule.name().to_string())
    };
    let result = gave(&json!({"stdout": VALUE, "code": 1}));
    for (ask, rule) in [(typed("Say hello."), PROMPT), (result, RESULT)] {
        let answered = answer_by(&ask, nobody, true);
        let said = unsearched(&ask.subject, Unsearched::Nobody)
            .map(|(action, _)| (rule.to_owned(), action));
        assert!(said.is_some() && said == answered, "{said:?}: {answered:?}");
        assert_eq!(searched_at(ask.point).as_deref(), Some(rule));
    }
    for ask in [runs(&json!({"command": VALUE})), gave(&json!({"code": 1}))] {
        assert_eq!(unsearched(&ask.subject, Unsearched::Nobody), None);
    }
    let stands = |point: Point| list.rules().any(|(rule, _)| rule.points().contains(&point));
    for point in Point::ALL {
        assert_eq!(stand_at(*point), stands(*point), "{point:?}");
    }
    let searches = |point: &Point| searched_at(*point).is_some();
    let named: Vec<Point> = Point::ALL.iter().copied().filter(searches).collect();
    assert_eq!(named, [Point::PromptSubmitted, Point::ToolResultBack]);
}
