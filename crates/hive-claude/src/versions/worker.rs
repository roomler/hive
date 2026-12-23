//! What the call that starts a worker means to Claude Code in each tested version: which model a short
//! name gives ([`given`]), which names of a type are one ([`is_same`], [`is_fork`]), and what the result
//! of the call says of the worker ([`ran`]).
//!
//! # The model
//!
//! A call of the tool `Agent` names the model of its worker by a short name and by no other, so which
//! model runs is a fact of the harness and of its version. [`GIVEN`] says it for each tested version.
//! Its rows are read from the changelog of Claude Code
//! (<https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md>) and from the table "Version
//! history" of its documentation (<https://code.claude.com/docs/en/model-config>), both read on
//! 2026-12-23. They say since which release a name gives which model:
//!
//! | Short name | Model | Since |
//! |---|---|---|
//! | `opus` | `claude-opus-5-5` | 2.1.280 |
//! | `opus` | `claude-opus-5-6` | 2.1.354 |
//! | `sonnet` | `claude-sonnet-5-5` | 2.1.284 |
//! | `sonnet` | `claude-sonnet-5-6` | 2.1.354 |
//! | `haiku` | `claude-haiku-5-5` | 2.1.293 |
//! | `fable` | `claude-fable-5-2` | 2.1.321 |
//!
//! Where the agent that starts the worker runs on a model of the same family, the worker runs on that
//! model, also where it is an older one, as the page "Create custom subagents" of the documentation
//! says (<https://code.claude.com/docs/en/sub-agents>, Which version a model alias selects). So the
//! model of that agent has to be known by an id that says its version. An agent that is known by the
//! short name alone, as one that was started on it, may run on an older model of the family: the one of
//! the agent that started it, or the one that the fast mode of the harness takes. No name of its family
//! gives a model that anyone can say then, and a name of another family gives the one of the row. A
//! caller that knows the agent by a short name asks with the model that its requests name, or with the
//! one that the result of its own call said ([`ran`]). Where the family of its model is not known, no
//! name gives a model that anyone can say.
//!
//! The rows are those of the API of Anthropic, and other providers have others. A launch takes every
//! variable away that chooses another provider, or that gives a short name another model
//! ([`crate::launch::env`]). An agent whose model has the id of another provider runs there all the
//! same, so only a name of its own family is answered for it.
//!
//! **What this leaves out.** Some things still move a name, and nothing says them before the call: an
//! organisation that does not allow the newest model, a list of allowed models in the person's own
//! settings (`availableModels`), the harness's own step to another model where one cannot answer, and an
//! extension that chooses the model of each worker. With the fast mode on, a session of 2.1.354 that was
//! saved on `opus` can start on an older Opus than the row says. The harness says in the result of the
//! call which model the worker started on, so a caller that has to know it reads that ([`ran`]).
//!
//! # The type
//!
//! Claude Code compares the name of a type without its case and its separators since release 2.1.140,
//! by the same changelog: `Code Reviewer` starts the worker `code-reviewer`, and `Fork` is a fork. The
//! changelog does not say what a separator is: blanks, dashes and underscores are, as far as is known of
//! release 2.1.332. It says nothing of a letter outside ASCII either. So [`is_same`] compares two names
//! in ASCII so and takes any other as it stands, and [`is_fork`] is on the safe side: a name that is not
//! ASCII is a fork where its other characters could make it one.
//!
//! # The result
//!
//! The hook `PostToolUse` of the call holds the worker by the id that its own hooks name it by, and the
//! model that it started on (<https://code.claude.com/docs/en/hooks>, the input of `PostToolUse` for
//! `Agent`). Where the harness changed the model during the run, it holds each model in order. For a
//! worker that runs in the background the result comes when it was launched, so it says nothing of the
//! models after that, and for one that its caller waits for at its end. The start of a worker names no
//! call, so nothing before the result says which worker a call started.

use hive_adapter::Tested;
use hive_core::id::ExternalId;
use hive_core::placement::DialSetting;
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

use super::reported;

/// The short names by which a call names the model of a worker, in the order of the rows of [`GIVEN`].
pub const NAMES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// The model that each of [`NAMES`] gives, for each tested version (the module doc says from where). A
/// row is of one release and never of a range, since a release may change what a name gives: a release
/// without a row has none that anyone can say, also inside a range of [`super::TESTED`].
pub const GIVEN: &[(&str, [&str; NAMES.len()])] = &[
    ("2.1.332", OF_5_5),
    ("2.1.346", OF_5_5),
    ("2.1.347", OF_5_5),
    ("2.1.354", OF_5_6),
];

/// From release 2.1.321 on, whose Fable was the last of the four to come.
const OF_5_5: [&str; NAMES.len()] = [
    "claude-opus-5-5",
    "claude-sonnet-5-5",
    "claude-haiku-5-5",
    "claude-fable-5-2",
];

/// From release 2.1.354 on.
const OF_5_6: [&str; NAMES.len()] = [
    "claude-opus-5-6",
    "claude-sonnet-5-6",
    "claude-haiku-5-5",
    "claude-fable-5-2",
];

/// The type of a worker that goes on with the conversation of the agent that starts it. It runs on the
/// model of that agent, whatever its call names.
pub const FORK: &str = "fork";

/// The model that the short name `name` gives in a call of an agent that runs on `parent`, in a session
/// of the version `tested`. `None` where nobody can say it: for a text that is no short name, for an
/// agent on a model of no known family, for one on a model of the family of `name` whose id does not
/// say its version, for one on a model of another family with the id of another provider, and for a
/// version that [`GIVEN`] has no row of.
pub fn given(name: &str, parent: &DialSetting, tested: &Tested) -> Option<DialSetting> {
    let at = NAMES.iter().position(|one| *one == name)?;
    let (_, models) = GIVEN
        .iter()
        .find(|(release, _)| reported(Some(release)).as_ref() == Some(tested.version()))?;
    if family(parent)? == name {
        return says_version(parent).then(|| parent.clone());
    }
    if !is_of_the_api(parent) {
        return None;
    }
    DialSetting::from_reported(models.get(at)?).ok()
}

/// The family of a model, by the short name that is a part of its own: `opus` for `claude-opus-5-6`.
pub fn family(model: &DialSetting) -> Option<&'static str> {
    let mut parts = model.as_str().split('-');
    parts.find_map(|part| NAMES.into_iter().find(|name| *name == part))
}

/// Whether the id of a model says its version: `claude-opus-5-6` and `claude-sonnet-5[1m]` do, and
/// `opus`, `claude-opus-latest` and `claude-opus-1m`, which says a window alone, do not.
fn says_version(model: &DialSetting) -> bool {
    let mut parts = model.as_str().split('-');
    parts.any(|part| {
        let rest = part.trim_start_matches(|letter: char| letter.is_ascii_digit());
        rest.len() < part.len() && !rest.starts_with(char::is_alphabetic)
    })
}

/// Whether a model is named as the API of Anthropic names it: by a short name, or by an id such as
/// `claude-opus-5-6`. Other providers put something before it (`us.anthropic.claude-opus-4-7-v1:0`) or
/// a date behind an `@`.
fn is_of_the_api(model: &DialSetting) -> bool {
    let id = model.as_str();
    NAMES.contains(&id) || (id.starts_with("claude-") && !id.contains('@'))
}

/// Whether two names are of one type of worker. A name that is not ASCII is of the type that has it as
/// it stands, and may be of another that this does not say.
pub fn is_same(one: &str, other: &str) -> bool {
    one == other || (one.is_ascii() && other.is_ascii() && plain(one) == plain(other))
}

/// The characters of ASCII of a name that count, each capital made small.
fn plain(kind: &str) -> String {
    let counts = |letter: &char| {
        letter.is_ascii() && !letter.is_whitespace() && !matches!(letter, '-' | '_')
    };
    let letters = kind.chars().filter(counts);
    letters.map(|letter| letter.to_ascii_lowercase()).collect()
}

/// Whether a call that names the type `kind` starts a fork ([`FORK`]). A name that is not ASCII is one
/// where the characters that are could stand in `fork` in their order, since each of the others may be
/// any that is missing.
pub fn is_fork(kind: &str) -> bool {
    let plain = plain(kind);
    if kind.is_ascii() {
        return plain == FORK;
    }
    let mut rest = FORK.chars();
    plain.chars().all(|letter| rest.any(|one| one == letter))
}

/// The worker that a call started, as the result of the call says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    /// The worker, by the harness's own id.
    pub worker: ExternalId,
    /// The models that it ran on until this result, in order: the one that it started on alone, or the
    /// one in use when it moved to the background, and more where the harness changed it during the run.
    /// Empty where the result names none, or names them in a form that does not read.
    pub models: Vec<DialSetting>,
}

/// What `result`, the result of a call that starts a worker, says of the worker (the module doc), or
/// `None` where it names none. Only an object names one: a list is no such result, whatever it holds.
pub fn ran(result: &RawValue) -> Option<Ran> {
    if !result.get().starts_with('{') {
        return None;
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Keys {
        agent_id: String,
        #[serde(default)]
        resolved_model: Value,
        #[serde(default)]
        models_used: Value,
    }
    let keys: Keys = serde_json::from_str(result.get()).ok()?;
    let named = match keys.models_used {
        Value::Null => vec![keys.resolved_model],
        Value::Array(models) => models,
        _ => Vec::new(),
    };
    let read = |model: &Value| DialSetting::from_reported(model.as_str()?).ok();
    let models: Option<Vec<DialSetting>> = named.iter().map(read).collect();
    Some(Ran {
        worker: ExternalId::from_reported(&keys.agent_id).ok()?,
        models: models.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use hive_adapter::VersionRange;

    use super::*;
    use crate::adapter::declaration;
    use crate::versions::TESTED;

    fn setting(text: &str) -> DialSetting {
        DialSetting::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn tested(release: &str) -> Tested {
        let version = reported(Some(release)).unwrap_or_else(|| panic!("{release}"));
        declaration()
            .tested(&version)
            .unwrap_or_else(|untested| panic!("{untested}"))
    }

    /// What a name gives, as a text, to an agent on `parent`.
    fn gives(name: &str, parent: &str, release: &str) -> Option<String> {
        given(name, &setting(parent), &tested(release)).map(String::from)
    }

    /// A version that is tested without a row would leave its short names unsaid, and every worker of
    /// it advised and never set. So the change that widens a range brings the row of its new end.
    #[test]
    fn each_end_of_a_tested_range_has_one_row_and_no_untested_version_has_one() {
        let rows: Vec<&str> = GIVEN.iter().map(|(release, _)| *release).collect();
        let ends: BTreeSet<&str> = TESTED
            .iter()
            .flat_map(|(first, last)| [*first, *last])
            .collect();
        for end in ends {
            let of_it = rows.iter().filter(|row| **row == end).count();
            assert_eq!(of_it, 1, "the rows of {end}");
        }
        for row in rows {
            assert_eq!(tested(row).version().to_string(), row);
        }
    }

    #[test]
    fn each_name_gives_a_model_of_its_own_family() {
        for (release, models) in GIVEN {
            for (name, model) in NAMES.iter().zip(models) {
                assert_eq!(family(&setting(model)), Some(*name), "{release}: {model}");
            }
        }
    }

    #[test]
    fn a_name_gives_the_model_of_its_version() {
        for (release, opus, sonnet) in [
            ("2.1.332", "claude-opus-5-5", "claude-sonnet-5-5"),
            ("2.1.346", "claude-opus-5-5", "claude-sonnet-5-5"),
            ("2.1.347", "claude-opus-5-5", "claude-sonnet-5-5"),
            ("2.1.354", "claude-opus-5-6", "claude-sonnet-5-6"),
        ] {
            for (name, parent, model) in [
                ("opus", "claude-haiku-5-5", opus),
                ("sonnet", "claude-opus-4-7", sonnet),
                ("haiku", "claude-opus-5-6", "claude-haiku-5-5"),
                ("fable", "claude-sonnet-5", "claude-fable-5-2"),
            ] {
                let given = gives(name, parent, release);
                assert_eq!(
                    given.as_deref(),
                    Some(model),
                    "{release}: {name} of {parent}"
                );
            }
        }
    }

    #[test]
    fn a_name_of_the_family_of_the_agent_gives_the_model_of_the_agent() {
        for parent in ["claude-opus-4-7", "claude-opus-5-5", "claude-opus-5-6[1m]"] {
            let given = gives("opus", parent, "2.1.354");
            assert_eq!(given.as_deref(), Some(parent));
            let other = gives("sonnet", parent, "2.1.354");
            assert_eq!(other.as_deref(), Some("claude-sonnet-5-6"), "{parent}");
        }
    }

    /// A worker that was started on `opus` by an agent on Opus 4.7 runs on that one, so its own call
    /// with `opus` gives it as well, and never the model of the row.
    #[test]
    fn an_agent_whose_model_says_no_version_gives_none_of_its_own_family_and_each_other() {
        for (release, models) in GIVEN {
            for of in NAMES {
                for parent in [
                    of.to_owned(),
                    format!("claude-{of}"),
                    format!("claude-{of}-latest"),
                    format!("claude-{of}-1m"),
                ] {
                    for (name, model) in NAMES.iter().zip(models) {
                        let wanted = (*name != of).then_some(*model);
                        let given = gives(name, &parent, release);
                        assert_eq!(given.as_deref(), wanted, "{release}: {name} of {parent}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_name_of_each_family_gives_the_older_model_of_an_agent_of_that_family() {
        for (release, _) in GIVEN {
            for (name, parent) in [
                ("opus", "claude-opus-4-7"),
                ("opus", "claude-3-opus-20240229"),
                ("sonnet", "claude-sonnet-5"),
                // The one number of its version stands beside a window.
                ("sonnet", "claude-sonnet-5[1m]"),
                ("haiku", "claude-haiku-4-5-20251001"),
                ("fable", "claude-fable-5-1"),
            ] {
                let given = gives(name, parent, release);
                assert_eq!(given.as_deref(), Some(parent), "{release}: {name}");
            }
        }
    }

    /// The rows are those of the API of Anthropic, and another provider has other models behind the
    /// names of the other families.
    #[test]
    fn an_agent_on_a_model_of_another_provider_gives_its_own_family_alone() {
        for (of, parent) in [
            ("opus", "us.anthropic.claude-opus-4-7-v1:0"),
            ("sonnet", "claude-sonnet-4-5@20250929"),
            ("haiku", "anthropic/claude-haiku-4-5"),
            ("fable", "my-gateway/claude-fable-5-2"),
        ] {
            for name in NAMES {
                let given = gives(name, parent, "2.1.354");
                let wanted = (name == of).then_some(parent);
                assert_eq!(given.as_deref(), wanted, "{name} of {parent}");
            }
        }
    }

    /// A range of tested versions may be wider than the rows, and then a release in it has none.
    #[test]
    fn a_tested_version_without_a_row_has_no_name_that_anyone_can_say() {
        let version = |text: &str| reported(Some(text)).expect("a version");
        let mut wide = declaration();
        let range = VersionRange::new(version("2.1.332"), version("2.1.400"));
        wide.tested = vec![range.expect("a range")];
        for release in ["2.1.333", "2.1.353", "2.1.355", "2.1.400"] {
            let tested = wide.tested(&version(release)).expect("a tested version");
            for name in NAMES {
                for parent in ["claude-opus-4-7", "claude-haiku-5-5", "sonnet"] {
                    let given = given(name, &setting(parent), &tested);
                    assert_eq!(given, None, "{release}: {name} of {parent}");
                }
            }
        }
    }

    #[test]
    fn nobody_can_say_what_another_text_or_an_agent_of_no_known_family_gives() {
        for name in ["claude-opus-5-6", "Opus", "best", "inherit", ""] {
            assert_eq!(gives(name, "claude-haiku-5-5", "2.1.354"), None, "{name}");
        }
        for parent in [
            "claude-next-1",
            "opusplan",
            // A word that holds the name of a family is none.
            "claude-opusplan-5",
            "arn:aws:bedrock:model/abc",
            // A short name with a window is no short name and no id.
            "opus[1m]",
            "sonnet[1m]",
        ] {
            for name in NAMES {
                assert_eq!(gives(name, parent, "2.1.354"), None, "{parent}: {name}");
            }
        }
    }

    /// The hooks that a sitting recorded of each version that has a recording of its own.
    const RECORDED: [(&str, &str); 3] = [
        (
            "2.1.346",
            include_str!("../../fixtures/hooks/release-2.1.346/i1-sitting/hooks.jsonl"),
        ),
        (
            "2.1.347",
            include_str!("../../fixtures/hooks/release-2.1.347/i1-sitting/hooks.jsonl"),
        ),
        (
            "2.1.354",
            include_str!("../../fixtures/hooks/release-2.1.354/i1-sitting/hooks.jsonl"),
        ),
    ];

    /// Each object of a recording that is the input of the hook `event`, wherever a line holds it.
    fn inputs<'a>(line: &'a Value, event: &str, found: &mut Vec<&'a Value>) {
        if line["hook_event_name"] == event {
            found.push(line);
        }
        let below: Vec<&Value> = match line {
            Value::Array(items) => items.iter().collect(),
            Value::Object(keys) => keys.values().collect(),
            _ => Vec::new(),
        };
        for one in below {
            inputs(one, event, found);
        }
    }

    /// The family of each model that a recorded worker started on is known, and the model is the one of
    /// the row of its version. The worker is one that a hook of its own start names.
    #[test]
    fn a_recorded_result_names_a_worker_that_started_and_the_model_of_its_row() {
        for (release, text) in RECORDED {
            let lines: Vec<Value> = text
                .lines()
                .map(|line| serde_json::from_str(line).unwrap_or_else(|why| panic!("{why}")))
                .collect();
            let (mut starts, mut results) = (Vec::new(), Vec::new());
            for line in &lines {
                inputs(line, "SubagentStart", &mut starts);
                inputs(line, "PostToolUse", &mut results);
            }
            let started: BTreeSet<&str> = starts
                .iter()
                .filter_map(|start| start["agent_id"].as_str())
                .collect();
            results.retain(|result| result["tool_name"] == "Agent");
            assert!(!results.is_empty(), "{release} records a worker");
            for result in results {
                let result = serde_json::value::to_raw_value(&result["tool_response"]);
                let ran = ran(&result.expect("a value is JSON")).expect("a worker");
                assert!(started.contains(ran.worker.as_str()), "{release}: {ran:?}");
                let [model] = &ran.models[..] else {
                    panic!("{release} has a worker on one model: {ran:?}");
                };
                let name = family(model).unwrap_or_else(|| panic!("{model:?}"));
                let parent = if name == "opus" {
                    "claude-haiku-5-5"
                } else {
                    "claude-opus-5-5"
                };
                let row = gives(name, parent, release);
                assert_eq!(row.as_deref(), Some(model.as_str()), "{release}");
            }
        }
    }

    #[test]
    fn a_result_that_names_no_worker_says_nothing() {
        let of = |text: &str| ran(&RawValue::from_string(text.to_owned()).expect("JSON"));
        for text in [
            "null",
            "\"The worker was refused.\"",
            "[]",
            r#"["The worker was refused."]"#,
            r#"["a1","claude-opus-5-6"]"#,
            "{}",
            r#"{"resolvedModel":"claude-opus-5-6"}"#,
            r#"{"agentId":7}"#,
            r#"{"agentId":""}"#,
        ] {
            assert_eq!(of(text), None, "{text}");
        }
    }

    #[test]
    fn a_result_names_each_model_that_the_worker_ran_on_and_none_that_is_not_surely_known() {
        let (first, second) = ("claude-opus-5-6", "claude-opus-5-5");
        let none: &[&str] = &[];
        for (keys, wanted) in [
            ("", none),
            (r#","resolvedModel":null"#, none),
            (r#","resolvedModel":7"#, none),
            (r#","resolvedModel":"claude-opus-5-6""#, &[first]),
            // It is taken as it stands, also a short name.
            (r#","resolvedModel":"opus""#, &["opus"]),
            (
                r#","resolvedModel":"claude-opus-5-6","modelsUsed":null"#,
                &[first],
            ),
            (
                r#","resolvedModel":"claude-opus-5-6","modelsUsed":["claude-opus-5-6","claude-opus-5-5","claude-opus-5-6"]"#,
                &[first, second, first],
            ),
            // The harness says that the model changed, and not to which.
            (
                r#","resolvedModel":"claude-opus-5-6","modelsUsed":["claude-opus-5-6",7]"#,
                none,
            ),
            (
                r#","resolvedModel":"claude-opus-5-6","modelsUsed":"claude-opus-5-5""#,
                none,
            ),
        ] {
            let text = format!(r#"{{"status":"completed","agentId":"a1"{keys}}}"#);
            let result = RawValue::from_string(text).expect("JSON");
            let ran = ran(&result).unwrap_or_else(|| panic!("{keys}"));
            assert_eq!(ran.worker.as_str(), "a1", "{keys}");
            let models: Vec<&str> = ran.models.iter().map(DialSetting::as_str).collect();
            assert_eq!(models, wanted, "{keys}");
        }
    }

    #[test]
    fn a_type_is_the_same_without_its_case_its_blanks_its_dashes_and_its_underscores() {
        for name in [
            "code-reviewer",
            "Code Reviewer",
            "CODE_REVIEWER",
            " code\treviewer\n",
            "codereviewer",
        ] {
            assert!(is_same(name, "code-reviewer"), "{name:?}");
            assert!(is_same("code-reviewer", name), "{name:?}");
        }
        for (one, other) in [
            ("code-reviewer", "code-reviewer-2"),
            ("a.b", "ab"),
            // What is left of them in ASCII is the same.
            ("gr\u{fc}n", "gr\u{f6}n"),
            ("grn", "gr\u{fc}n"),
            ("gr\u{fc}n", "grn"),
        ] {
            assert!(!is_same(one, other), "{one:?} and {other:?}");
        }
        assert!(is_same("gr\u{fc}n", "gr\u{fc}n"));
    }

    #[test]
    fn a_fork_is_one_by_each_of_its_spellings() {
        for name in ["fork", "Fork", "FORK", " f-ork", "f_o_r_k", "fork\u{b}"] {
            assert!(is_fork(name), "{name:?}");
        }
        for name in ["forks", "for", "", "a-fork", "forker", "kfor"] {
            assert!(!is_fork(name), "{name:?}");
        }
    }

    #[test]
    fn a_name_that_is_not_ascii_is_a_fork_where_it_could_be_one() {
        for name in [
            "\u{ff46}\u{ff4f}\u{ff52}\u{ff4b}",
            "for\u{212a}",
            "\u{24d5}ork",
            "f\u{2010}ork",
            "\u{5be9}\u{67fb}",
        ] {
            assert!(is_fork(name), "{name:?}");
        }
        // The last has letters of `fork` alone, and in another order.
        for name in ["gr\u{fc}n", "forks\u{e9}", "\u{fc}kfo"] {
            assert!(!is_fork(name), "{name:?}");
        }
    }
}
