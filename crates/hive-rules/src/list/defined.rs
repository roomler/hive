//! A rule defined in the installation's file of rules: a point, a condition, an action and what
//! it does when it cannot be asked, and no code of its own.
//!
//! The registry reads the file (its kind `rules`, `crates/hive-registry/src/kinds/rules/`), and
//! the daemon makes a [`Defined`] of each `[[rule]]` in it, in the order of the file
//! (`crates/hive/src/rules/making.rs`). A defined rule is code: it matches in time linear in the
//! size of what it reads, with no pattern that can backtrack, so that it stands on any point.
//!
//! # The condition
//!
//! Every part that the definition gives must hold, and a part that it leaves out holds always.
//!
//! - `harness`: the harness that asks is this one.
//! - `typed`: the prompt was typed by the person, or by nobody. Only a prompt has a typist, so a
//!   condition with `typed` holds at no other subject.
//! - `tool`: the harness's name of the tool fits one of these patterns, in which `*` stands for
//!   any characters, none among them. Names are compared as they are written.
//! - `class`: the class of the tool is one of these.
//! - `input`: one of these texts stands in what the subject carries: the prompt's text, the input
//!   of a call or of a spawn, the output of a result. A text is looked for in the JSON of the
//!   input as the harness wrote it, with the escapes of a JSON string, so that a text with a quote
//!   in it is found where the harness wrote one.
//!
//! **The model of a worker.** A call that spawns a worker need not name the model that the worker
//! starts on, since the definition of its type or the agent that spawns it may give one. Where the
//! ask says it ([`Ask::starts_on`]), a text of `input` is looked for in the name of that model too.
//! So a rule that refuses a model refuses the worker whose definition names it, and it reads what a
//! rule before it left. A rule that allows is the one that does not match by it: this can refuse and
//! hold more than the call alone, and it never allows more. Where nobody knows the model no text is
//! found in it.
//!
//! # The action
//!
//! `allow`, `deny` with a reason, `hold` with a reason, `add_context` with a text, or a template
//! with what it runs and its limit, which block B46 runs. A rewrite and a needs-you item are left
//! to rules in code: a file names no value to rewrite to and no item.

use hive_core::event::tool::ToolClass;
use hive_core::name::{HarnessName, RuleName, TemplateName};
use hive_core::time::Duration;

use crate::contract::{
    Action, Answered, Ask, Point, Rule, Runner, StartsOn, Subject, Typed, Unreachable, Verdict,
};

/// What a definition says of its rule, as the daemon reads it from the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Definition {
    /// The rule's name, unique in the list.
    pub name: RuleName,
    /// The points it stands on.
    pub at: Vec<Point>,
    /// Its condition.
    pub when: When,
    /// Its action.
    pub act: Act,
    /// What it does when it cannot be asked. Open where the file says nothing.
    pub unreachable: Unreachable,
    /// Whether it only reports.
    pub reports: bool,
}

/// The condition of a defined rule (the module doc).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct When {
    /// The harness that asks.
    pub harness: Option<HarnessName>,
    /// Who typed the prompt.
    pub typed: Option<Typed>,
    /// Patterns of the harness's name of the tool, any of which fits.
    pub tool: Vec<String>,
    /// Classes of the tool, any of which holds.
    pub class: Vec<ToolClass>,
    /// Texts, any of which stands in what the subject carries.
    pub input: Vec<String>,
}

/// The action of a defined rule.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Act {
    /// Let it pass, and say so in the record.
    Allow,
    /// Refuse it with a reason that the agent reads.
    Deny {
        /// The reason.
        reason: String,
    },
    /// Hold it with a reason.
    Hold {
        /// The reason.
        reason: String,
    },
    /// Add a text to the context.
    AddContext {
        /// The text.
        text: String,
    },
    /// Run a template, which block B46 runs.
    Template {
        /// The template.
        template: TemplateName,
        /// What it runs, which the template must agree with once B46 reads it.
        runs: Runner,
        /// The most that it may take.
        limit: Duration,
    },
}

/// Why a definition makes no rule.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DefinedError {
    /// A pattern of a tool is empty.
    EmptyPattern(RuleName),
    /// A text of the input is empty.
    EmptyText(RuleName),
    /// A template is said to run as code: a template runs a script or an agent.
    TemplateAsCode(RuleName),
}

/// A rule defined in the file.
#[derive(Clone, Debug)]
pub struct Defined {
    definition: Definition,
    /// The texts of `input` as they stand inside a JSON string, made once.
    escaped: Vec<String>,
}

impl Defined {
    /// The rule of a definition. What may stand on its points is checked with the list
    /// ([`crate::points::stands`]), so that a refusal names the rule in one way everywhere.
    pub fn new(definition: Definition) -> Result<Self, DefinedError> {
        if definition.when.tool.iter().any(String::is_empty) {
            return Err(DefinedError::EmptyPattern(definition.name));
        }
        if definition.when.input.iter().any(String::is_empty) {
            return Err(DefinedError::EmptyText(definition.name));
        }
        if matches!(
            definition.act,
            Act::Template {
                runs: Runner::Code,
                ..
            }
        ) {
            return Err(DefinedError::TemplateAsCode(definition.name));
        }
        let escaped = definition
            .when
            .input
            .iter()
            .map(String::as_str)
            .map(escape)
            .collect();
        Ok(Self {
            definition,
            escaped,
        })
    }

    /// What the file said of the rule.
    pub fn definition(&self) -> &Definition {
        &self.definition
    }

    /// Whether the condition holds for the ask.
    pub fn holds(&self, ask: &Ask) -> bool {
        let when = &self.definition.when;
        if !self.holds_but_for_the_input(ask) {
            return false;
        }
        if when.input.is_empty() {
            return true;
        }
        match &ask.subject {
            Subject::Prompt { text, .. } => when.input.iter().any(|needle| text.contains(needle)),
            Subject::ToolCall { input: raw, .. }
            | Subject::ToolResult { output: raw, .. }
            | Subject::Spawn { input: raw, .. } => {
                let raw = raw.get();
                self.escaped.iter().any(|needle| raw.contains(needle)) || self.names_the_model(ask)
            }
            Subject::Lifecycle => false,
        }
    }

    /// Whether every part of the condition but `input` holds for the ask. A rewrite changes the input of a
    /// call alone, so what this says of a call holds for it as each rule of the list reads it.
    pub fn holds_but_for_the_input(&self, ask: &Ask) -> bool {
        let when = &self.definition.when;
        if when
            .harness
            .as_ref()
            .is_some_and(|harness| ask.harness.as_ref() != Some(harness))
        {
            return false;
        }
        if let Some(typed) = when.typed
            && !matches!(&ask.subject, Subject::Prompt { typed: by, .. } if *by == typed)
        {
            return false;
        }
        let (tool, class) = match &ask.subject {
            Subject::ToolCall { tool, class, .. } | Subject::ToolResult { tool, class, .. } => {
                (Some(tool), class.as_ref())
            }
            Subject::Prompt { .. } | Subject::Spawn { .. } | Subject::Lifecycle => (None, None),
        };
        if !tool.map_or(when.tool.is_empty(), |tool| {
            self.names_the_tool(&tool.reported())
        }) {
            return false;
        }
        when.class.is_empty() || class.is_some_and(|class| when.class.contains(class))
    }

    /// Whether the condition can hold for a call of `tool` in `harness`, whatever its class and its input
    /// are: for whoever knows no more of a call yet.
    pub fn may_hold_for_a_call(&self, harness: &str, tool: &str) -> bool {
        let when = &self.definition.when;
        let of = when.harness.as_ref();
        of.is_none_or(|of| of.as_str() == harness)
            && when.typed.is_none()
            && self.names_the_tool(tool)
    }

    /// Whether the name of a tool fits a pattern of the condition, or it has none.
    fn names_the_tool(&self, name: &str) -> bool {
        let patterns = &self.definition.when.tool;
        patterns.is_empty() || patterns.iter().any(|pattern| fits(pattern, name))
    }

    /// Whether a text of the input stands in the name of the model that a worker starts on (the
    /// module doc). A rule that allows never matches by that.
    fn names_the_model(&self, ask: &Ask) -> bool {
        let model = ask.starts_on.as_ref().and_then(StartsOn::model);
        let texts = &self.definition.when.input;
        self.reads_starts_on()
            && model.is_some_and(|model| texts.iter().any(|text| model.as_str().contains(text)))
    }

    /// Whether the rule looks for a text in the model that a worker starts on: one with texts of the
    /// input that does not allow (the module doc).
    pub fn reads_starts_on(&self) -> bool {
        self.definition.act != Act::Allow && !self.definition.when.input.is_empty()
    }
}

impl Rule for Defined {
    fn name(&self) -> &RuleName {
        &self.definition.name
    }

    fn points(&self) -> &[Point] {
        &self.definition.at
    }

    fn runs(&self) -> Runner {
        match &self.definition.act {
            Act::Template { runs, .. } => *runs,
            _ => Runner::Code,
        }
    }

    fn reports_only(&self) -> bool {
        self.definition.reports
    }

    fn unreachable(&self) -> Unreachable {
        self.definition.unreachable
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        if !self.holds(ask) {
            return None;
        }
        Some(match &self.definition.act {
            Act::Allow => Verdict::Act(Action::Allow),
            Act::Deny { reason } => Verdict::Act(Action::Deny {
                reason: reason.clone(),
            }),
            Act::Hold { reason } => Verdict::Act(Action::Hold {
                reason: reason.clone(),
            }),
            Act::AddContext { text } => Verdict::Act(Action::AddContext { text: text.clone() }),
            Act::Template {
                template, limit, ..
            } => Verdict::Run {
                template: template.clone(),
                limit: *limit,
            },
        })
    }
}

/// A text as it stands inside a JSON string, without the quotes, as `serde_json` and the
/// `JSON.stringify` of Claude Code escape it: a character beyond ASCII stays itself. A harness
/// that writes such a character as `\uXXXX` would hide it from a text of a rule, which the adapter
/// of a second harness holds before it lands.
pub fn escape(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap_or_default();
    quoted
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or_default()
        .to_owned()
}

/// Whether a name fits a pattern in which `*` stands for any characters, none among them, in
/// time linear in the two.
pub fn fits(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return rest.is_empty();
    };
    for part in parts {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{SaidBy, Through};
    use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
    use hive_core::placement::DialSetting;
    use hive_core::time::Timestamp;
    use proptest::prelude::*;
    use serde_json::value::{RawValue, to_raw_value};

    fn named<T: std::str::FromStr<Err: std::fmt::Debug>>(text: &str) -> T {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
    }

    fn raw(value: &serde_json::Value) -> Box<RawValue> {
        to_raw_value(value).unwrap_or_else(|error| panic!("a value is JSON: {error}"))
    }

    fn call(tool: &str, class: Option<ToolClass>, input: &serde_json::Value) -> Subject {
        Subject::ToolCall {
            tool: ExternalId::from_reported(tool).unwrap_or_else(|error| panic!("{error:?}")),
            class,
            input: raw(input),
        }
    }

    fn ask(point: Point, harness: Option<&str>, subject: Subject) -> Ask {
        let at = Timestamp::from_unix_millis(1_700_000_000_000)
            .unwrap_or_else(|error| panic!("{error:?}"));
        let mut ask = Ask::new(
            point,
            Through::Hook,
            at,
            NodeId::new(at, [7; RANDOM_BYTES]),
            subject,
        );
        ask.harness = harness.map(named);
        ask
    }

    fn rule(when: When, act: Act) -> Defined {
        Defined::new(Definition {
            name: named("a-rule"),
            at: vec![Point::ToolAboutToRun],
            when,
            act,
            unreachable: Unreachable::Closed,
            reports: false,
        })
        .unwrap_or_else(|error| panic!("the definition makes a rule: {error:?}"))
    }

    fn deny() -> Act {
        Act::Deny {
            reason: "not here".to_owned(),
        }
    }

    /// Every part given, and an ask that each part holds for.
    fn every_part() -> When {
        When {
            harness: Some(named("claude")),
            typed: None,
            tool: vec!["Bas*".to_owned()],
            class: vec![ToolClass::Execute],
            input: vec!["rm -rf".to_owned()],
        }
    }

    fn the_call() -> Subject {
        call(
            "Bash",
            Some(ToolClass::Execute),
            &serde_json::json!({ "command": "rm -rf ./build" }),
        )
    }

    #[test]
    fn each_part_of_a_condition_must_hold() {
        let all = rule(every_part(), deny());
        assert!(all.holds(&ask(Point::ToolAboutToRun, Some("claude"), the_call())));

        let other = [
            (
                "another harness",
                ask(Point::ToolAboutToRun, Some("codex"), the_call()),
            ),
            ("no harness", ask(Point::ToolAboutToRun, None, the_call())),
            (
                "another tool",
                ask(
                    Point::ToolAboutToRun,
                    Some("claude"),
                    call(
                        "Read",
                        Some(ToolClass::Execute),
                        &serde_json::json!({ "command": "rm -rf ./build" }),
                    ),
                ),
            ),
            (
                "another class",
                ask(
                    Point::ToolAboutToRun,
                    Some("claude"),
                    call(
                        "Bash",
                        Some(ToolClass::Read),
                        &serde_json::json!({ "command": "rm -rf ./build" }),
                    ),
                ),
            ),
            (
                "no class",
                ask(
                    Point::ToolAboutToRun,
                    Some("claude"),
                    call(
                        "Bash",
                        None,
                        &serde_json::json!({ "command": "rm -rf ./build" }),
                    ),
                ),
            ),
            (
                "another input",
                ask(
                    Point::ToolAboutToRun,
                    Some("claude"),
                    call(
                        "Bash",
                        Some(ToolClass::Execute),
                        &serde_json::json!({ "command": "ls ./build" }),
                    ),
                ),
            ),
            (
                "a prompt",
                ask(
                    Point::ToolAboutToRun,
                    Some("claude"),
                    Subject::Prompt {
                        text: "rm -rf ./build".to_owned(),
                        typed: Typed::Person,
                    },
                ),
            ),
            (
                "a point of the lifecycle",
                ask(Point::ToolAboutToRun, Some("claude"), Subject::Lifecycle),
            ),
        ];
        for (what, other) in &other {
            assert!(
                !all.holds(other),
                "{what}: one part fails, so the condition does"
            );
        }

        // A part left out holds always, on every subject.
        let none = rule(When::default(), deny());
        for (what, other) in &other {
            assert!(none.holds(other), "{what}: an empty condition holds");
        }

        // Each part alone holds where it holds, and fails where it fails.
        let alone = |when: When| rule(when, deny());
        let harness = alone(When {
            harness: Some(named("claude")),
            ..When::default()
        });
        assert!(harness.holds(&ask(Point::ToolAboutToRun, Some("claude"), the_call())));
        assert!(!harness.holds(&ask(Point::ToolAboutToRun, None, the_call())));
        let tool = alone(When {
            tool: vec!["Read".to_owned(), "*sh".to_owned()],
            ..When::default()
        });
        assert!(tool.holds(&ask(Point::ToolAboutToRun, None, the_call())));
        assert!(!tool.holds(&ask(Point::ToolAboutToRun, None, Subject::Lifecycle)));
        let tool_result = Subject::ToolResult {
            tool: ExternalId::from_reported("Bash").unwrap_or_else(|error| panic!("{error:?}")),
            class: Some(ToolClass::Execute),
            output: raw(&serde_json::json!({ "stdout": "rm -rf done" })),
        };
        assert!(tool.holds(&ask(Point::ToolResultBack, None, tool_result.clone())));
        let class = alone(When {
            class: vec![ToolClass::Write, ToolClass::Execute],
            ..When::default()
        });
        assert!(class.holds(&ask(Point::ToolAboutToRun, None, the_call())));
        assert!(class.holds(&ask(Point::ToolResultBack, None, tool_result.clone())));
        let input = alone(When {
            input: vec!["nothing like it".to_owned(), "rm -rf".to_owned()],
            ..When::default()
        });
        assert!(input.holds(&ask(Point::ToolAboutToRun, None, the_call())));
        assert!(input.holds(&ask(Point::ToolResultBack, None, tool_result)));
        let spawn = Subject::Spawn {
            role: None,
            model: None,
            input: raw(&serde_json::json!({ "prompt": "then rm -rf it" })),
        };
        assert!(input.holds(&ask(Point::WorkerAboutToStart, None, spawn)));
        assert!(!input.holds(&ask(Point::Idle, None, Subject::Lifecycle)));

        // Who typed holds only on a prompt.
        let typed = alone(When {
            typed: Some(Typed::Nobody),
            ..When::default()
        });
        let prompt = |typed| Subject::Prompt {
            text: "go on".to_owned(),
            typed,
        };
        assert!(typed.holds(&ask(Point::PromptSubmitted, None, prompt(Typed::Nobody))));
        assert!(!typed.holds(&ask(Point::PromptSubmitted, None, prompt(Typed::Person))));
        assert!(!typed.holds(&ask(Point::ToolAboutToRun, None, the_call())));
    }

    #[test]
    fn a_text_with_a_quote_is_found_where_the_harness_escaped_it() {
        let needle = r#"say "yes" \ then go"#;
        assert_eq!(escape(needle), r#"say \"yes\" \\ then go"#);
        let found = rule(
            When {
                input: vec![needle.to_owned()],
                ..When::default()
            },
            deny(),
        );
        let input = serde_json::json!({ "command": format!("echo {needle} | sh") });
        let subject = call("Bash", None, &input);
        let Subject::ToolCall { input: written, .. } = &subject else {
            unreachable!("a call was made");
        };
        assert!(
            !written.get().contains(needle),
            "the harness wrote the text escaped, so the text as it stands is not in the input"
        );
        assert!(found.holds(&ask(Point::ToolAboutToRun, None, subject)));

        // A prompt is its text, not JSON, and is searched for the text as it stands.
        let prompt = Subject::Prompt {
            text: format!("please {needle}"),
            typed: Typed::Person,
        };
        assert!(found.holds(&ask(Point::PromptSubmitted, None, prompt)));
    }

    /// The ask of a call that spawns a worker and names no model, where the worker starts on `on`.
    fn spawns(on: Option<StartsOn>) -> Ask {
        let input = serde_json::json!({ "prompt": "x", "subagent_type": "reviewer" });
        let mut ask = ask(Point::ToolAboutToRun, None, call("Agent", None, &input));
        ask.starts_on = on;
        ask
    }

    fn defined_on(model: &str) -> StartsOn {
        StartsOn::Model {
            model: DialSetting::from_reported(model).unwrap_or_else(|error| panic!("{error:?}")),
            by: SaidBy::Definition,
        }
    }

    #[test]
    fn a_text_is_looked_for_in_the_model_that_a_worker_starts_on_and_never_to_allow_it() {
        let when = |tool: &str| When {
            tool: vec![tool.to_owned()],
            input: vec!["model-b".to_owned(), "model-c-2".to_owned()],
            ..When::default()
        };
        let reason = || "not here".to_owned();
        let acts = [
            deny(),
            Act::Hold { reason: reason() },
            Act::AddContext { text: reason() },
        ];
        for act in acts {
            let refuses = rule(when("Agent"), act.clone());
            for (on, holds) in [
                (Some(defined_on("a-model-b-7")), true),
                (Some(defined_on("model-c-2")), true),
                (Some(defined_on("model-c")), false),
                (Some(StartsOn::NotKnown), false),
                (None, false),
            ] {
                assert_eq!(refuses.holds(&spawns(on.clone())), holds, "{act:?}: {on:?}");
            }
            // Every other part of the condition holds as before.
            let other = rule(when("Bash"), act.clone());
            assert!(
                !other.holds(&spawns(Some(defined_on("model-b")))),
                "{act:?}"
            );
        }
        // The call that names the model is allowed as before, and the definition alone allows nothing.
        let allows = rule(when("Agent"), Act::Allow);
        assert!(!allows.holds(&spawns(Some(defined_on("model-b")))));
        let input = serde_json::json!({ "model": "model-b" });
        let mut named = ask(Point::ToolAboutToRun, None, call("Agent", None, &input));
        assert!(allows.holds(&named));
        named.starts_on = Some(StartsOn::NotKnown);
        assert!(allows.holds(&named));
        // A rule with no text says nothing of a model, so it reads none, as one that allows.
        let any = rule(When::default(), deny());
        assert!(any.holds(&spawns(None)));
        assert!(rule(when("Agent"), deny()).reads_starts_on());
        assert!(!any.reads_starts_on() && !allows.reads_starts_on());
    }

    #[test]
    fn each_action_gives_its_verdict() {
        let template: TemplateName = named("a-template");
        let limit = Duration::from_millis(1_500).unwrap_or_else(|error| panic!("{error:?}"));
        let cases = [
            (Act::Allow, Verdict::Act(Action::Allow), Runner::Code),
            (
                deny(),
                Verdict::Act(Action::Deny {
                    reason: "not here".to_owned(),
                }),
                Runner::Code,
            ),
            (
                Act::Hold {
                    reason: "wait".to_owned(),
                },
                Verdict::Act(Action::Hold {
                    reason: "wait".to_owned(),
                }),
                Runner::Code,
            ),
            (
                Act::AddContext {
                    text: "mind the tests".to_owned(),
                },
                Verdict::Act(Action::AddContext {
                    text: "mind the tests".to_owned(),
                }),
                Runner::Code,
            ),
            (
                Act::Template {
                    template: template.clone(),
                    runs: Runner::Script,
                    limit,
                },
                Verdict::Run { template, limit },
                Runner::Script,
            ),
        ];
        let holds = ask(Point::ToolAboutToRun, Some("claude"), the_call());
        let fails = ask(Point::ToolAboutToRun, Some("codex"), the_call());
        for (act, verdict, runs) in cases {
            let rule = rule(every_part(), act.clone());
            assert_eq!(rule.evaluate(&holds), Some(verdict), "{act:?}");
            assert_eq!(
                rule.evaluate(&fails),
                None,
                "{act:?} where it does not hold"
            );
            assert_eq!(rule.runs(), runs, "{act:?}");
            assert_eq!(rule.answered(), Answered::Home);
        }
    }

    #[test]
    fn a_definition_with_an_empty_pattern_or_text_makes_no_rule() {
        let definition = |when| Definition {
            name: named("empty"),
            at: vec![Point::ToolAboutToRun],
            when,
            act: deny(),
            unreachable: Unreachable::Open,
            reports: false,
        };
        let empty_pattern = When {
            tool: vec!["Bash".to_owned(), String::new()],
            ..When::default()
        };
        let empty_text = When {
            input: vec![String::new()],
            ..When::default()
        };
        assert_eq!(
            Defined::new(definition(empty_pattern)).err(),
            Some(DefinedError::EmptyPattern(named("empty")))
        );
        assert_eq!(
            Defined::new(definition(empty_text)).err(),
            Some(DefinedError::EmptyText(named("empty")))
        );
    }

    /// Whether a name fits a pattern, by trying every place of every star: slow and plainly right.
    fn fits_slowly(pattern: &[u8], name: &[u8]) -> bool {
        match pattern.split_first() {
            None => name.is_empty(),
            Some((b'*', rest)) => (0..=name.len()).any(|at| fits_slowly(rest, &name[at..])),
            Some((first, rest)) => name
                .split_first()
                .is_some_and(|(head, tail)| head == first && fits_slowly(rest, tail)),
        }
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_pattern_fits_as_a_slow_matcher_says(pattern in "[ab*]{0,8}", name in "[ab]{0,12}") {
            prop_assert_eq!(fits(&pattern, &name), fits_slowly(pattern.as_bytes(), name.as_bytes()));
        }
    }

    /// A matcher that tries every place of every star takes time of the length of the name to the
    /// power of the stars here, which no test would wait for. The test catches such a matcher, and
    /// not one that takes the product of the lengths of the pattern and the name.
    #[test]
    fn a_pattern_fits_without_trying_every_place_of_every_star() {
        let pattern = format!("{}b", "*a".repeat(400));
        let name = "a".repeat(100_000);
        assert!(!fits(&pattern, &name));
        assert!(fits(&pattern, &format!("{name}b")));
        assert!(fits("*", ""));
        assert!(fits("Bash", "Bash"));
        assert!(!fits("Bash", "Bash2"));
        assert!(!fits("a*a", "a"));
        assert!(fits("mcp__*__*", "mcp__docs__read"));
    }

    fn defined(name: &str, act: Act, unreachable: Unreachable, reports: bool) -> Defined {
        Defined::new(Definition {
            name: named(name),
            at: vec![Point::ToolAboutToRun, Point::PromptSubmitted],
            when: When::default(),
            act,
            unreachable,
            reports,
        })
        .unwrap_or_else(|error| panic!("the definition makes a rule: {error:?}"))
    }

    fn list(rule: Defined) -> Result<crate::list::Ordered, crate::contract::ListError> {
        crate::list::Ordered::of(
            crate::contract::SanitizerRules::of_this_build(),
            vec![],
            vec![std::sync::Arc::new(rule)],
        )
    }

    /// A rule of the file stands in the list as its definition says: its name, its points, what
    /// it does when it cannot be asked and whether it only reports. A closed rule closes its
    /// points in the table, and a verdict that it cannot apply is refused in its name, where its
    /// open twin goes on. One that only reports may not fail closed, and an agent may not run at
    /// a point of milliseconds.
    #[test]
    fn a_defined_rule_stands_in_the_list_as_its_definition_says() {
        use crate::contract::{Can, Go, ListError, RuleList};
        for unreachable in [Unreachable::Open, Unreachable::Closed] {
            for reports in [false, true] {
                let rule = defined("a-rule", Act::Allow, unreachable, reports);
                assert_eq!(rule.name(), &named::<RuleName>("a-rule"));
                assert_eq!(
                    rule.points(),
                    &[Point::ToolAboutToRun, Point::PromptSubmitted]
                );
                assert_eq!(rule.unreachable(), unreachable);
                assert_eq!(rule.reports_only(), reports);
            }
        }
        let hold = || Act::Hold {
            reason: "wait".to_owned(),
        };
        let closed = list(defined("closed", hold(), Unreachable::Closed, false))
            .unwrap_or_else(|error| panic!("{error:?}"));
        let open = list(defined("open", hold(), Unreachable::Open, false))
            .unwrap_or_else(|error| panic!("{error:?}"));
        for point in [Point::ToolAboutToRun, Point::PromptSubmitted] {
            assert_eq!(
                closed.unreachable(point, Answered::Home),
                Unreachable::Closed
            );
            assert_eq!(
                closed.unreachables().closed_by(point, Answered::Home),
                Some(&named::<RuleName>("closed"))
            );
            assert_eq!(open.unreachable(point, Answered::Home), Unreachable::Open);
            assert_eq!(open.unreachables().closed_by(point, Answered::Home), None);
        }
        let mut cannot_hold = ask(Point::ToolAboutToRun, None, the_call());
        cannot_hold.can = Can::new(true, false, true, true);
        assert_eq!(closed.answer(&cannot_hold).go, Go::closed(named("closed")));
        assert_eq!(open.answer(&cannot_hold).go, Go::On);
        let reports = defined(
            "reports",
            Act::AddContext {
                text: "a note".to_owned(),
            },
            Unreachable::Closed,
            true,
        );
        assert_eq!(
            list(reports).err(),
            Some(ListError::ReportsClosed(named("reports")))
        );
        let agent = defined(
            "agent",
            Act::Template {
                template: named("a-template"),
                runs: Runner::Agent,
                limit: Duration::from_millis(1_500).unwrap_or_else(|error| panic!("{error:?}")),
            },
            Unreachable::Open,
            false,
        );
        assert_eq!(
            list(agent).err(),
            Some(ListError::MayNotRun {
                rule: named("agent"),
                point: Point::ToolAboutToRun,
                runs: Runner::Agent,
            })
        );
    }

    /// A template runs a script or an agent, so a definition that says that it runs as code makes
    /// no rule.
    #[test]
    fn a_template_that_runs_as_code_makes_no_rule() {
        let definition = Definition {
            name: named("code"),
            at: vec![Point::ToolAboutToRun],
            when: When::default(),
            act: Act::Template {
                template: named("a-template"),
                runs: Runner::Code,
                limit: Duration::from_millis(1_500).unwrap_or_else(|error| panic!("{error:?}")),
            },
            unreachable: Unreachable::Open,
            reports: false,
        };
        assert_eq!(
            Defined::new(definition).err(),
            Some(DefinedError::TemplateAsCode(named("code")))
        );
    }
}
