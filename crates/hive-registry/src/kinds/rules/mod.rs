//! The installation's file of the rules of the interceptor: `rules.toml` in the home.
//!
//! ```toml
//! # ~/.hive/rules.toml
//! [cache_guard]
//! large = 150000
//!
//! [router]
//! level = "advise"
//!
//! [[rule]]
//! name = "no-force-push"
//! at = ["tool.before_call"]
//! when = { tool = ["Bash"], input = ["push --force"] }
//! do = "deny"
//! reason = "a force push is not made from a session"
//! unreachable = "closed"
//!
//! [[rule]]
//! name = "review-when-done"
//! at = ["agent.says_done"]
//! do = "template"
//! template = "review"
//! runs = "agent"
//! limit = "30m"
//! ```
//!
//! `[cache_guard]` switches the cache guard on, with the tokens of context from which a session is
//! large. `[router]` says what the router does at a placement: `shadow` records it and changes
//! nothing, which is so without the table too, `advise` shows it to the coordinator, and `enforce`
//! applies it (`docs/concepts/router.md`). Each `[[rule]]` is a rule of the list, asked in the
//! order of the file after the rules of the sanitizer and those built into Hive. The daemon and
//! `hive rules` make the list of the definition (`crates/hive/src/rules/`), and the list says a
//! refusal with the name of the rule.
//!
//! # Rules of one file
//!
//! Each is a problem at its line, so that `hive check` says it before the daemon refuses the list.
//!
//! - Every rule has a `name`, unique in its file: `duplicate_name` at the second. Where
//!   `[cache_guard]` stands, the name of the guard, [`GUARD_NAME`], is taken too, and the name of
//!   the rule that keeps the answers to the inbox with the person, [`ANSWERS_NAME`], that of the one
//!   that keeps the yes to what a launch takes up with them, [`LAUNCHES_NAME`], and that of the
//!   rule that holds a call of which a part could not be read, [`UNREAD_NAME`], are taken in every
//!   file, and so are those of the rules of the sanitizer ([`OF_THE_SANITIZER`]), since the daemon
//!   switches those rules on and no line of the file does: `duplicate_name` at the rule that has it.
//!   So are the names of the router's two rules, [`ROUTER_NAME`] and [`NOTE_NAME`], where `[router]`
//!   stands.
//! - `at` names one point at least, and each point is one of [`POINTS`]: `wrong_value` at the
//!   point otherwise, with the points listed.
//! - `do` is `allow`, `deny` with a `reason`, `hold` with a `reason`, `add_context` with a `text`,
//!   or `template` with a `template`, what it `runs`, a script or an agent, and its `limit`, a
//!   whole number above 0 and `s`, `m` or `h`. A key that the action needs is `missing_key` at the
//!   rule, and a key that it does not take is `wrong_value` at the key.
//! - A template stands only where its point may run it: a script on no point of milliseconds, an
//!   agent only on a point of minutes. Another is `wrong_value` at the point, and names the rule.
//! - A pattern of `when.tool` and a text of `when.input` hold one character at least.
//! - A rule that only reports (`reports = true`) fails open where it cannot be asked:
//!   `unreachable = "closed"` beside it is `wrong_value`.
//!
//! The kind keeps its own copy of the names of the points and of how long each waits, and of the
//! names of the rules built into Hive and of the rules of the sanitizer. A test of `hive` holds each
//! copy equal to the rules' (`the_registry_knows_the_points_as_the_rules_do`).
//!
//! # The schema
//!
//! `hive-rules.schema.json` refuses what one key alone says: a key that the file does not know, a
//! value of the wrong type, `at` with no point or with a name that is no point's, an empty
//! pattern or text of `when`, and a `limit` that is not a whole number above 0 and `s`, `m` or
//! `h`. What the reader alone refuses, since it weighs keys against each other or rules against
//! the list, is the rest of the rules above: a key that the action needs or does not take, a
//! template on a point that may not run it, `reports = true` beside `unreachable = "closed"`, a
//! name given twice or that of a rule built into Hive, and a limit too large for a time.

use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

use hive_core::event::placement::Level;
use hive_core::event::template::Point;
use hive_core::event::tool::ToolClass;
use hive_core::name::{HarnessName, RuleName, TemplateName};
use hive_core::time::Duration;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::file::Scope;
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::place::Places;
use crate::problem::{Code, Problem};

/// The kind of the file of rules.
#[derive(Clone, Copy, Debug, Default)]
pub struct RulesKind;

/// The pattern of the file of rules: the installation's alone.
const PATTERNS: &[Pattern] = &[Pattern {
    scope: Scope::Installation,
    glob: "rules.toml",
}];

/// The name of the cache guard among the rules of the list. A copy of the rules'
/// `guard::NAME`.
pub const GUARD_NAME: &str = "cache-guard";

/// The name of the rule built into Hive that keeps the answers to the items of the inbox with the
/// person. A copy of the rules' `guard::answers::NAME`.
pub const ANSWERS_NAME: &str = "answers-are-the-persons";

/// The name of the rule built into Hive that keeps the yes to what a launch takes up with the person. A copy of
/// the rules' `guard::launches::NAME`.
pub const LAUNCHES_NAME: &str = "launches-are-the-persons";

/// The name of the router's rule among the rules of the list. A copy of the one of `hive`,
/// `enforce::NAME`.
pub const ROUTER_NAME: &str = "router";

/// The name of the rule that says what the router could not ask about a worker. A copy of the one of `hive`,
/// `enforce::NOTE`.
pub const NOTE_NAME: &str = "router-note";

/// The name of the rule built into Hive that holds a call of which a part could not be read. A copy
/// of the rules' `guard::unread::NAME`.
pub const UNREAD_NAME: &str = "unread-part";

/// The rules built into Hive that the daemon switches on and no line of the file does, each with what it does.
const OF_THE_DAEMON: [(&str, &str); 3] = [
    (
        ANSWERS_NAME,
        "keeps the answers to the inbox with the person",
    ),
    (
        LAUNCHES_NAME,
        "keeps the yes to what a launch takes up with the person",
    ),
    (
        UNREAD_NAME,
        "holds a call of which a part could not be read",
    ),
];

/// The names of the rules of the sanitizer, which stand before every other in the list, in their order, and
/// of the one that stands behind every other: the copy of those in the rules' `sanitizer::rules`.
pub const OF_THE_SANITIZER: [&str; 5] = [
    "sanitizer-prompt",
    "sanitizer-call",
    "sanitizer-files",
    "sanitizer-result",
    "sanitizer-unread",
];

/// How long a point waits for its answer, as the rules' `Wait` says it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wait {
    /// Milliseconds: code only.
    Milliseconds,
    /// Seconds: code or a script.
    Seconds,
    /// Minutes: code, a script or an agent.
    Minutes,
}

impl Wait {
    /// Whether a template that runs this may stand on a point that waits this long.
    pub const fn may_run(self, runs: Runs) -> bool {
        match runs {
            Runs::Script => !matches!(self, Self::Milliseconds),
            Runs::Agent => matches!(self, Self::Minutes),
        }
    }
}

/// Every point by its stored name, with how long it waits, in the order of the rules' points.
pub const POINTS: &[(&str, Wait)] = &[
    ("prompt.before_send", Wait::Milliseconds),
    ("tool.before_call", Wait::Milliseconds),
    ("tool.after_call", Wait::Milliseconds),
    ("permission.before_ask", Wait::Milliseconds),
    ("worker.before_start", Wait::Seconds),
    ("worker.after_stop", Wait::Seconds),
    ("session.waits", Wait::Seconds),
    ("session.before_compact", Wait::Seconds),
    ("session.before_rotate", Wait::Seconds),
    ("session.before_close", Wait::Seconds),
    ("agent.says_done", Wait::Minutes),
    ("run.before_start", Wait::Minutes),
    ("run.after_end", Wait::Minutes),
];

/// The schema of `at`: one point at least, each by one of the names of [`POINTS`].
fn points_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let names: Vec<&str> = POINTS.iter().map(|(name, _)| *name).collect();
    schemars::json_schema!({
        "type": "array",
        "minItems": 1,
        "items": { "type": "string", "enum": names },
    })
}

/// How long a point waits, or `None` where its name is no point's.
pub fn wait_of(point: &Point) -> Option<Wait> {
    POINTS
        .iter()
        .find(|(name, _)| *name == point.as_str())
        .map(|(_, wait)| *wait)
}

impl Kind for RulesKind {
    type Fields = RulesFile;
    type Definition = RulesDefinition;
    const NAME: &'static str = "rules";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: RulesFile, file: &FileOf<'_>) -> Result<RulesDefinition, Vec<Problem>> {
        let mut problems = Vec::new();
        let mut rules = Vec::with_capacity(fields.rules.len());
        for (index, entry) in fields.rules.iter().enumerate() {
            let at = Places::item("rule", index);
            if let Some(first) = fields.rules[..index]
                .iter()
                .position(|earlier| earlier.name == entry.name)
            {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own, and `rule[{first}]` above has this one"
                    ),
                ));
            } else if fields.cache_guard.is_some() && entry.name.as_str() == GUARD_NAME {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own, and the cache guard, which `[cache_guard]` switches on, has `{GUARD_NAME}`"
                    ),
                ));
            } else if let Some((name, does)) =
                (OF_THE_DAEMON.iter()).find(|(name, _)| entry.name.as_str() == *name)
            {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own, and the rule built into Hive that {does} has `{name}`"
                    ),
                ));
            } else if OF_THE_SANITIZER.contains(&entry.name.as_str()) {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own, and a rule of the sanitizer has `{}`",
                        entry.name.as_str()
                    ),
                ));
            } else if fields.router.is_some()
                && [ROUTER_NAME, NOTE_NAME].contains(&entry.name.as_str())
            {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    format!(
                        "each rule has a name of its own, and the router's two, whose level `[router]` says, have `{ROUTER_NAME}` and `{NOTE_NAME}`"
                    ),
                ));
            }
            if let Some(rule) = rule_of(entry, &at, file, &mut problems) {
                rules.push(rule);
            }
        }
        if problems.is_empty() {
            Ok(RulesDefinition {
                cache_guard: fields.cache_guard.map(|Table(guard)| guard),
                router: fields.router.map(|Table(router)| router),
                rules,
            })
        } else {
            Err(problems)
        }
    }
}

/// The file of rules as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RulesFile {
    /// The settings of the cache guard, which is on where the table stands.
    pub cache_guard: Option<Table<CacheGuardEntry>>,
    /// What the router does at a placement, which it only records where no table stands.
    pub router: Option<Table<RouterEntry>>,
    /// The rules, in the order in which the list asks them.
    #[serde(default, rename = "rule")]
    pub rules: Vec<RuleEntry>,
}

/// A table of the file, written as a table alone. A struct of `serde` reads from a list as well, its
/// keys in their order, which the schema refuses and nobody means.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(transparent)]
pub struct Table<T>(pub T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Table<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Keys<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Keys<T> {
            type Value = T;

            fn expecting(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str("a table")
            }

            fn visit_map<A: MapAccess<'de>>(self, keys: A) -> Result<T, A::Error> {
                T::deserialize(MapAccessDeserializer::new(keys))
            }
        }

        deserializer.deserialize_map(Keys(PhantomData)).map(Self)
    }
}

/// The schema of what the table holds, which takes a table alone.
impl<T: JsonSchema> JsonSchema for Table<T> {
    fn inline_schema() -> bool {
        T::inline_schema()
    }

    fn schema_name() -> Cow<'static, str> {
        T::schema_name()
    }

    fn schema_id() -> Cow<'static, str> {
        T::schema_id()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        T::json_schema(generator)
    }
}

/// The settings of the cache guard as they are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CacheGuardEntry {
    /// The tokens of context from which a session is large.
    pub large: u64,
}

/// What the router does at a placement, as it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RouterEntry {
    /// `shadow`, `advise` or `enforce`.
    pub level: Level,
}

/// One rule as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleEntry {
    /// The rule's name, unique in the list.
    pub name: RuleName,
    /// The points it stands on, by their stored names: one at least.
    #[schemars(schema_with = "points_schema")]
    pub at: Vec<Point>,
    /// Its condition: every part given holds, and a part left out holds always.
    #[serde(default)]
    pub when: WhenEntry,
    /// Its action.
    #[serde(rename = "do")]
    pub act: Do,
    /// The reason of a `deny` or a `hold`, which the agent reads.
    pub reason: Option<String>,
    /// The text that an `add_context` adds.
    pub text: Option<String>,
    /// The template that a `template` runs.
    pub template: Option<TemplateName>,
    /// What the template runs.
    pub runs: Option<Runs>,
    /// The most that the template may take: a whole number above 0 and `s`, `m` or `h`.
    #[schemars(regex(pattern = r"^[0-9]*[1-9][0-9]*[smh]$"))]
    pub limit: Option<String>,
    /// What the rule does where it cannot be asked. Open where the file says nothing.
    #[serde(default)]
    pub unreachable: Unreachable,
    /// Whether it only reports, and changes nothing.
    #[serde(default)]
    pub reports: bool,
}

/// The condition of a rule as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WhenEntry {
    /// The harness that asks.
    pub harness: Option<HarnessName>,
    /// Who typed the prompt.
    pub typed: Option<Typed>,
    /// Patterns of the harness's name of the tool, in which `*` stands for any characters.
    #[serde(default)]
    #[schemars(inner(length(min = 1)))]
    pub tool: Vec<String>,
    /// Classes of the tool.
    #[serde(default)]
    pub class: Vec<ToolClass>,
    /// Texts that stand in what the subject carries.
    #[serde(default)]
    #[schemars(inner(length(min = 1)))]
    pub input: Vec<String>,
}

/// The action of a rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Do {
    /// Let it pass.
    Allow,
    /// Refuse it with a reason.
    Deny,
    /// Hold it with a reason.
    Hold,
    /// Add a text to the context.
    AddContext,
    /// Run a template.
    Template,
}

/// What a template runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Runs {
    /// A script.
    Script,
    /// An agent.
    Agent,
}

/// What a rule does where it cannot be asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unreachable {
    /// What it would decide passes.
    #[default]
    Open,
    /// What it would decide is refused.
    Closed,
}

/// Who typed a prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Typed {
    /// The person.
    Person,
    /// Nobody: Hive or another agent sent it.
    Nobody,
}

/// What the kind makes of the file.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RulesDefinition {
    /// The settings of the cache guard, where it is on.
    pub cache_guard: Option<CacheGuardEntry>,
    /// What the router does at a placement, where the file says it.
    pub router: Option<RouterEntry>,
    /// The rules, in the order of the file.
    pub rules: Vec<RuleDefinition>,
}

/// One rule of the file, checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RuleDefinition {
    /// Its name.
    pub name: RuleName,
    /// Its points, each one of [`POINTS`].
    pub at: Vec<Point>,
    /// Its condition.
    pub when: WhenEntry,
    /// Its action.
    pub act: Act,
    /// What it does where it cannot be asked.
    pub unreachable: Unreachable,
    /// Whether it only reports.
    pub reports: bool,
}

/// The action of a rule with what it needs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Act {
    /// Let it pass.
    Allow,
    /// Refuse it.
    Deny {
        /// The reason.
        reason: String,
    },
    /// Hold it.
    Hold {
        /// The reason.
        reason: String,
    },
    /// Add a text to the context.
    AddContext {
        /// The text.
        text: String,
    },
    /// Run a template.
    Template {
        /// The template.
        template: TemplateName,
        /// What it runs.
        runs: Runs,
        /// The most that it may take.
        limit: Duration,
    },
}

/// What a limit is, as a problem says it.
const LIMIT: &str = "a limit is a whole number above 0 and `s`, `m` or `h`, as `90s` or `30m`";

/// The rule of an entry, or `None` with its problems.
fn rule_of(
    entry: &RuleEntry,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<RuleDefinition> {
    let before = problems.len();
    let points_at = Places::key(at, "at");
    if entry.at.is_empty() {
        problems.push(file.problem(
            &points_at,
            Code::WrongValue,
            "a rule stands on one point at least",
        ));
    }
    for (index, point) in entry.at.iter().enumerate() {
        let here = Places::item(&points_at, index);
        match (wait_of(point), entry.runs) {
            (None, _) => problems.push(file.problem(&here, Code::WrongValue, unknown_point())),
            (Some(wait), Some(runs)) if entry.act == Do::Template && !wait.may_run(runs) => {
                problems.push(file.problem(
                    &here,
                    Code::WrongValue,
                    may_not_run(&entry.name, runs),
                ));
            }
            _ => {}
        }
    }
    let when_at = Places::key(at, "when");
    for (key, texts, what) in [
        ("tool", &entry.when.tool, "a pattern of a tool"),
        ("input", &entry.when.input, "a text of the input"),
    ] {
        let list_at = Places::key(&when_at, key);
        for (index, _) in texts.iter().enumerate().filter(|(_, text)| text.is_empty()) {
            problems.push(file.problem(
                &Places::item(&list_at, index),
                Code::WrongValue,
                format!("{what} holds one character at least"),
            ));
        }
    }
    if entry.reports && entry.unreachable == Unreachable::Closed {
        problems.push(file.problem(
            &Places::key(at, "unreachable"),
            Code::WrongValue,
            "a rule that only reports fails open where it cannot be asked: it holds nothing back",
        ));
    }
    let act = act_of(entry, at, file, problems);
    if problems.len() != before {
        return None;
    }
    // A rule is never left out without a problem: the file would then load without it.
    let Some(act) = act else {
        problems.push(file.problem(at, Code::WrongValue, "the action of the rule does not read"));
        return None;
    };
    Some(RuleDefinition {
        name: entry.name.clone(),
        at: entry.at.clone(),
        when: entry.when.clone(),
        act,
        unreachable: entry.unreachable,
        reports: entry.reports,
    })
}

/// The action of an entry, with the keys that it needs and none that it does not take.
fn act_of(
    entry: &RuleEntry,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Act> {
    let word = match entry.act {
        Do::Allow => "allow",
        Do::Deny => "deny",
        Do::Hold => "hold",
        Do::AddContext => "add_context",
        Do::Template => "template",
    };
    let takes: &[&str] = match entry.act {
        Do::Allow => &[],
        Do::Deny | Do::Hold => &["reason"],
        Do::AddContext => &["text"],
        Do::Template => &["template", "runs", "limit"],
    };
    let given = [
        ("reason", entry.reason.is_some()),
        ("text", entry.text.is_some()),
        ("template", entry.template.is_some()),
        ("runs", entry.runs.is_some()),
        ("limit", entry.limit.is_some()),
    ];
    for (key, is_given) in given {
        let taken = takes.contains(&key);
        if is_given && !taken {
            problems.push(file.problem(
                &Places::key(at, key),
                Code::WrongValue,
                format!("a rule that does `{word}` takes no `{key}`"),
            ));
        } else if !is_given && taken {
            problems.push(file.problem(
                at,
                Code::MissingKey,
                format!("a rule that does `{word}` needs `{key}`"),
            ));
        }
    }
    let limit = entry.limit.as_deref().and_then(|text| {
        let limit = limit_of(text);
        if limit.is_none() {
            problems.push(file.problem(&Places::key(at, "limit"), Code::WrongValue, LIMIT));
        }
        limit
    });
    Some(match entry.act {
        Do::Allow => Act::Allow,
        Do::Deny => Act::Deny {
            reason: entry.reason.clone()?,
        },
        Do::Hold => Act::Hold {
            reason: entry.reason.clone()?,
        },
        Do::AddContext => Act::AddContext {
            text: entry.text.clone()?,
        },
        Do::Template => Act::Template {
            template: entry.template.clone()?,
            runs: entry.runs?,
            limit: limit?,
        },
    })
}

/// The message of a name that is no point's, which lists the points and not the name.
fn unknown_point() -> String {
    let names: Vec<&str> = POINTS.iter().map(|(name, _)| *name).collect();
    format!("a point is one of {}", names.join(", "))
}

/// The message of the template of the rule `name` on a point that may not run it. It names the
/// rule, as the list's own refusal does, so that the person finds it in the file.
fn may_not_run(name: &RuleName, runs: Runs) -> String {
    let (what, why) = match runs {
        Runs::Script => (
            "a script",
            "a script stands on no point of milliseconds, which every request passes: code alone stands there",
        ),
        Runs::Agent => (
            "an agent",
            "an agent stands only on a point of minutes, where nothing waits on its answer",
        ),
    };
    format!(
        "the rule `{name}` runs {what} here: {why}",
        name = name.as_str()
    )
}

/// The duration of a limit written as a whole number above 0 and `s`, `m` or `h`.
pub fn limit_of(text: &str) -> Option<Duration> {
    let (number, seconds) = [("s", 1), ("m", 60), ("h", 3_600)]
        .into_iter()
        .find_map(|(unit, seconds)| Some((text.strip_suffix(unit)?, seconds)))?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let millis = number
        .parse::<u64>()
        .ok()?
        .checked_mul(seconds)?
        .checked_mul(1_000)?;
    if millis == 0 {
        return None;
    }
    Duration::from_millis(millis).ok()
}

#[cfg(test)]
mod tests;
