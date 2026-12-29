//! The inbox file: `inbox.toml` in the home, and in a project's folder, the standing rules that
//! answer some needs-you items for the person (`docs/concepts/needs-you.md`, standing rules).
//!
//! ```toml
//! # ~/.hive/inbox.toml
//! [[rule]]
//! name = "tests"
//! projects = ["clients/acme"]
//! yes = { classes = ["execute"], patterns = ["cargo test*", "cargo nextest run*"] }
//!
//! [[rule]]
//! name = "questions-after-half-an-hour"
//! recommended = { kinds = ["question"], after = "30m" }
//!
//! [[rule]]
//! name = "never-quietly"
//! ask = { consequences = ["publishes", "merges", "deletes"] }
//! ```
//!
//! # Rules of one file
//!
//! - A `[[rule]]` has a `name`, unique in its file, and exactly one form: `yes`, `recommended` or
//!   `ask`.
//! - `yes` names the tool `classes` it answers, the `patterns` of what a call asks that it allows,
//!   and in `also` the consequences that the person allows in words: `publishes`, `merges` or
//!   `deletes`. A `yes` of the class execute, write, network or a connector names its patterns, or
//!   it would answer every command, every path or every address of its class.
//! - `recommended` names the `kinds` whose recommendation it takes, of `question`, `failure`,
//!   `firing` and `limit`, and the wait `after` the raise: a number and `s`, `m`, `h` or `d`, from
//!   one second to thirty days. No rule takes an item of another kind: a permission has no
//!   recommendation, and a plan, a gate, a done session, a review, a budget, a secret and a handle
//!   are the person's.
//! - `ask` names the `classes`, the `patterns` and the `consequences` that it always asks about.
//!   An `ask` that names none of the three asks about every item.
//! - A pattern is matched against the whole of what a call asks, the command, the path or the
//!   address: `*` stands for any characters, and nothing else is special. It holds 1 to 256
//!   characters and no control character.
//! - `projects` names the paths of the projects in which the rule holds, and those under them. A
//!   rule without it holds everywhere. A path that names no project of the tree is a warning, and
//!   the rule holds in no project of that path.
//! - **A project's file may only ask.** A session can write the files of its project, so a `yes` or
//!   a `recommended` there would let the session answer for the person. A rule of a project's file
//!   holds in its project, and names no `projects`.
//!
//! # A rule that waits for the person
//!
//! A session can write the file of the home as well. So the daemon takes a rule that answers for the
//! person, a `yes` or a `recommended`, only once the person confirmed it, which no build asks for
//! yet (`docs/concepts/needs-you.md`, Standing rules). Such a rule reads, and does nothing. The check
//! says so with a warning of the code `not_built` at the rule, so that nobody relies on it.
//!
//! The registry makes each rule; [`in_force`] gives the rules of a snapshot with their projects
//! found, which the inbox of `hive-orch` decides with. A rule is taken back by taking it out of its
//! file: the next snapshot holds it no longer.
//!
//! The schema for editors, `hive-inbox.schema.json`, refuses what one key alone says: a key that the
//! file does not know, a kind whose recommendation no rule takes, a wait that is none, and a pattern
//! that is too long or empty. The rest of the rules is the load's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use hive_core::event::tool::ToolClass;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::name::{LandscapeName, RuleName};
use hive_core::place::{Spelling, System};
use hive_core::time::Duration;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{FilePath, PROJECTS, Root, Scope as FileScope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern as FilePattern};
use crate::kinds::project::{self, ProjectKind, ProjectPath, WorkspaceEntry};
use crate::place::{Place, Places};
use crate::problem::{Code, Problem, Severity};
use crate::registry::{Origin, Snapshot};

/// The kind of the inbox file.
#[derive(Clone, Copy, Debug, Default)]
pub struct InboxKind;

/// The name of the inbox file, at the top of the home and of the folder of a project.
const FILE: &str = "inbox.toml";

/// The name of the project file beside it.
const PROJECT_FILE: &str = "project.toml";

/// The patterns of the inbox file.
const PATTERNS: &[FilePattern] = &[
    FilePattern {
        scope: FileScope::Installation,
        glob: FILE,
    },
    FilePattern {
        scope: FileScope::Project,
        glob: FILE,
    },
];

/// The kinds of item whose recommendation a `recommended` rule may take, by their names.
pub const RECOMMENDED_KINDS: &[&str] = &["question", "failure", "firing", "limit"];

/// The schema of `kinds`: one kind at least, each of [`RECOMMENDED_KINDS`].
fn kinds_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "array",
        "minItems": 1,
        "items": { "type": "string", "enum": RECOMMENDED_KINDS },
    })
}

/// The classes whose `yes` names its patterns.
fn names_its_patterns(class: &ToolClass) -> bool {
    matches!(
        class,
        ToolClass::Execute | ToolClass::Write | ToolClass::Network | ToolClass::Connector(_)
    )
}

/// The longest wait of a `recommended` rule: thirty days, in milliseconds.
const LONGEST_WAIT: u64 = 30 * 24 * 3_600_000;

impl Kind for InboxKind {
    type Fields = InboxFile;
    type Definition = InboxDefinition;
    const NAME: &'static str = "inbox";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: InboxFile, file: &FileOf<'_>) -> Result<InboxDefinition, Vec<Problem>> {
        let of_project = !matches!(file.origin, Origin::Root(Root::Home(_)) | Origin::Shipped);
        let mut problems = Vec::new();
        let mut rules: Vec<RuleDefinition> = Vec::new();
        let mut names = BTreeSet::new();
        for (index, rule) in fields.rule.into_iter().enumerate() {
            let at = Places::item("rule", index);
            if !names.insert(rule.name.clone()) {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    "each rule of the file has a name of its own",
                ));
            }
            if let Some(made) = make_rule(rule, &at, of_project, file, &mut problems) {
                rules.push(made);
            }
        }
        if problems.is_empty() {
            Ok(InboxDefinition { rules })
        } else {
            Err(problems)
        }
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let known: Vec<ProjectPath> = snapshot
            .all::<ProjectKind>()
            .iter()
            .map(|one| one.definition.path.clone())
            .collect();
        for one in snapshot.all::<Self>() {
            let shown = snapshot.shown(&one.origin, &one.path).unwrap_or_default();
            // A file that is made holds every rule that it writes, so the place of a rule in the
            // definition is its place in the file.
            for (index, rule) in one.definition.rules.iter().enumerate() {
                if rule.form.answers() {
                    let at = snapshot.place(&one.origin, &one.path, &Places::item("rule", index));
                    problems.push(Problem::warning(
                        shown,
                        at.line,
                        at.column,
                        Code::NotBuilt,
                        "the rule is not in force: a `yes` or a `recommended` waits for the person's confirmation, which no build asks for yet, and until then its items stay the person's",
                    ));
                }
                for (path, at) in &rule.projects {
                    if !known.contains(path) {
                        problems.push(Problem::warning(
                            shown,
                            at.line,
                            at.column,
                            Code::WrongValue,
                            "`projects` names a path that no project file declares: the rule holds in no project of that path",
                        ));
                    }
                }
            }
        }
    }
}

/// Makes one rule, or pushes its problems.
fn make_rule(
    rule: RuleFile,
    at: &str,
    of_project: bool,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<RuleDefinition> {
    let before = problems.len();
    let name = rule.name.parse::<RuleName>().ok();
    if name.is_none() {
        problems.push(file.problem(
            &Places::key(at, "name"),
            Code::WrongValue,
            "a rule's name is a name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
        ));
    }
    let mut projects = Vec::new();
    if of_project && !rule.projects.is_empty() {
        problems.push(file.problem(
            &Places::key(at, "projects"),
            Code::WrongValue,
            "a rule of a project's file holds in its project: leave `projects` out",
        ));
    }
    for (index, text) in rule.projects.iter().enumerate() {
        let path = Places::item(&Places::key(at, "projects"), index);
        match ProjectPath::new(text) {
            Some(project) => projects.push((project, file.places.at(&path))),
            None => problems.push(file.problem(
                &path,
                Code::WrongValue,
                "a project's path is its names joined by `/`",
            )),
        }
    }
    let written = [
        rule.yes.is_some(),
        rule.recommended.is_some(),
        rule.ask.is_some(),
    ]
    .into_iter()
    .filter(|written| *written)
    .count();
    let form = if written > 1 {
        problems.push(file.problem(
            at,
            Code::WrongValue,
            "a rule has one form: `yes`, `recommended` or `ask`, never two",
        ));
        None
    } else if of_project && rule.ask.is_none() && written == 1 {
        problems.push(file.problem(
            at,
            Code::WrongValue,
            "a project's file may only ask: a session can write it, so a rule that answers stands in the installation's `inbox.toml` alone",
        ));
        None
    } else if let Some(yes) = rule.yes {
        make_yes(yes, &Places::key(at, "yes"), file, problems)
    } else if let Some(recommended) = rule.recommended {
        make_recommended(recommended, &Places::key(at, "recommended"), file, problems)
    } else if let Some(ask) = rule.ask {
        make_ask(ask, &Places::key(at, "ask"), file, problems)
    } else {
        problems.push(file.problem(
            at,
            Code::MissingKey,
            "a rule has a form: `yes`, `recommended` or `ask`",
        ));
        None
    };
    match (name, form) {
        (Some(name), Some(form)) if problems.len() == before => Some(RuleDefinition {
            name,
            projects,
            form,
        }),
        _ => None,
    }
}

/// Makes the form `yes`.
fn make_yes(
    yes: YesFile,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Form> {
    let classes = classes(&yes.classes, &Places::key(at, "classes"), file, problems);
    let patterns = patterns(&yes.patterns, &Places::key(at, "patterns"), file, problems);
    if classes.is_empty() {
        problems.push(file.problem(
            &Places::key(at, "classes"),
            Code::MissingKey,
            "a `yes` names the tool classes it answers",
        ));
    }
    if patterns.is_empty() && classes.iter().any(names_its_patterns) {
        problems.push(file.problem(
            at,
            Code::MissingKey,
            "a `yes` of the class execute, write, network or a connector names the `patterns` it allows",
        ));
    }
    Some(Form::Yes {
        classes,
        patterns,
        also: once(yes.also),
    })
}

/// Makes the form `recommended`.
fn make_recommended(
    recommended: RecommendedFile,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Form> {
    let mut kinds: Vec<String> = Vec::new();
    for (index, kind) in recommended.kinds.iter().enumerate() {
        if !RECOMMENDED_KINDS.contains(&kind.as_str()) {
            problems.push(file.problem(
                &Places::item(&Places::key(at, "kinds"), index),
                Code::WrongValue,
                "a rule takes the recommendation of a question, a failure, a firing or a limit; every other kind is the person's",
            ));
        } else if !kinds.contains(kind) {
            kinds.push(kind.clone());
        }
    }
    if recommended.kinds.is_empty() {
        problems.push(file.problem(
            &Places::key(at, "kinds"),
            Code::MissingKey,
            "a `recommended` names the kinds whose recommendation it takes",
        ));
    }
    let after = wait(&recommended.after);
    if after.is_none() {
        problems.push(file.problem(
            &Places::key(at, "after"),
            Code::WrongValue,
            "a wait is a number and `s`, `m`, `h` or `d`, from one second to thirty days: `30m`",
        ));
    }
    after.map(|after| Form::Recommended { kinds, after })
}

/// Makes the form `ask`.
fn make_ask(
    ask: AskFile,
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<Form> {
    Some(Form::Ask {
        classes: classes(&ask.classes, &Places::key(at, "classes"), file, problems),
        patterns: patterns(&ask.patterns, &Places::key(at, "patterns"), file, problems),
        consequences: once(ask.consequences),
    })
}

/// The tool classes of a list, each once.
fn classes(
    texts: &[String],
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Vec<ToolClass> {
    let mut classes = Vec::new();
    let mut known = BTreeSet::new();
    for (index, text) in texts.iter().enumerate() {
        match ToolClass::try_from(text.clone()) {
            Ok(class) if !known.insert(class.clone()) => {}
            Ok(class) => classes.push(class),
            Err(_) => problems.push(file.problem(
                &Places::item(at, index),
                Code::WrongValue,
                "a tool class is read, write, execute, network, browser, delegate or connector:<name>",
            )),
        }
    }
    classes
}

/// The patterns of a list.
fn patterns(
    texts: &[String],
    at: &str,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Vec<Pattern> {
    let mut patterns = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        match Pattern::new(text) {
            Some(pattern) => patterns.push(pattern),
            None => problems.push(file.problem(
                &Places::item(at, index),
                Code::BadPattern,
                "a pattern holds 1 to 256 characters and no control character",
            )),
        }
    }
    patterns
}

/// The consequences of a list, each once, in their order.
fn once(mut consequences: Vec<Consequence>) -> Vec<Consequence> {
    consequences.sort_unstable();
    consequences.dedup();
    consequences
}

/// The wait of a text: a number and `s`, `m`, `h` or `d`, from one second to thirty days.
pub fn wait(text: &str) -> Option<Duration> {
    let unit = text.chars().last()?;
    let millis_of_one: u64 = match unit {
        's' => 1_000,
        'm' => 60_000,
        'h' => 3_600_000,
        'd' => 86_400_000,
        _ => return None,
    };
    let number = &text[..text.len() - 1];
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let millis = number.parse::<u64>().ok()?.checked_mul(millis_of_one)?;
    (1_000..=LONGEST_WAIT)
        .contains(&millis)
        .then(|| Duration::from_millis(millis).ok())
        .flatten()
}

/// The inbox file as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InboxFile {
    /// The standing rules, in their order.
    #[serde(default)]
    pub rule: Vec<RuleFile>,
}

/// A `[[rule]]` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleFile {
    /// Its name, unique in its file.
    #[schemars(with = "RuleName")]
    pub name: String,
    /// The paths of the projects in which it holds, and those under them; none for everywhere.
    #[serde(default)]
    pub projects: Vec<String>,
    /// Always yes to a permission of these classes and patterns.
    pub yes: Option<YesFile>,
    /// Take the recommendation after a wait.
    pub recommended: Option<RecommendedFile>,
    /// Always ask.
    pub ask: Option<AskFile>,
}

/// The form `yes` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YesFile {
    /// The tool classes it answers.
    #[schemars(with = "Vec<ToolClass>")]
    #[serde(default)]
    pub classes: Vec<String>,
    /// The patterns of what a call asks that it allows.
    #[serde(default)]
    #[schemars(inner(length(min = 1, max = 256)))]
    pub patterns: Vec<String>,
    /// The consequences the person allows in words.
    #[serde(default)]
    pub also: Vec<Consequence>,
}

/// The form `recommended` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecommendedFile {
    /// The kinds whose recommendation it takes: `question`, `failure`, `firing` or `limit`.
    #[schemars(schema_with = "kinds_schema")]
    pub kinds: Vec<String>,
    /// The wait from the raise: a number and `s`, `m`, `h` or `d`.
    #[schemars(regex(pattern = r"^[0-9]*[1-9][0-9]*[smhd]$"))]
    pub after: String,
}

/// The form `ask` as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AskFile {
    /// The tool classes it asks about, or none for every class.
    #[schemars(with = "Vec<ToolClass>")]
    #[serde(default)]
    pub classes: Vec<String>,
    /// The patterns of what a call asks that it asks about, or none for every call.
    #[serde(default)]
    #[schemars(inner(length(min = 1, max = 256)))]
    pub patterns: Vec<String>,
    /// The consequences it always asks about.
    #[serde(default)]
    pub consequences: Vec<Consequence>,
}

/// A pattern over what a call asks: the command, the path, the address or the tool, matched
/// whole. `*` stands for any characters, and nothing else is special.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pattern(String);

impl Pattern {
    /// A pattern, from its text: 1 to 256 characters, no control character.
    pub fn new(text: &str) -> Option<Self> {
        let fits =
            !text.is_empty() && text.chars().count() <= 256 && !text.chars().any(char::is_control);
        fits.then(|| Self(text.to_owned()))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it matches the whole of `asked`.
    pub fn matches(&self, asked: &str) -> bool {
        let mut pieces = self.0.split('*');
        let first = pieces.next().unwrap_or_default();
        let Some(mut rest) = asked.strip_prefix(first) else {
            return false;
        };
        let pieces: Vec<&str> = pieces.collect();
        let Some((last, middle)) = pieces.split_last() else {
            return rest.is_empty();
        };
        for piece in middle {
            match rest.find(piece) {
                Some(at) => rest = &rest[at + piece.len()..],
                None => return false,
            }
        }
        rest.len() >= last.len() && rest.ends_with(last)
    }
}

/// What a call may do that no rule allows unless it says so in words.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Consequence {
    /// It sends work out: a push, a publish of a package, a release.
    Publishes,
    /// It merges a branch or a pull request.
    Merges,
    /// It deletes files, branches or anything else.
    Deletes,
}

/// The form of a rule.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Form {
    /// Always yes to a permission of these classes. A call matches where its class is one of these
    /// and each part of what it asks matches one of the patterns; a class that does not name its
    /// patterns matches every call of it.
    Yes {
        /// The classes.
        classes: Vec<ToolClass>,
        /// The patterns.
        patterns: Vec<Pattern>,
        /// The consequences the person allowed in words.
        also: Vec<Consequence>,
    },
    /// Take the recommendation after a wait, and keep the item open.
    Recommended {
        /// The kinds it takes, by their names: `question`, `failure`, `firing` or `limit`.
        kinds: Vec<String>,
        /// The wait, from the raise.
        after: Duration,
    },
    /// Always ask: no rule answers what this matches.
    Ask {
        /// The classes, or empty for every class.
        classes: Vec<ToolClass>,
        /// The patterns, or empty for every call of those classes.
        patterns: Vec<Pattern>,
        /// The consequences it always asks about.
        consequences: Vec<Consequence>,
    },
}

impl Consequence {
    /// Its name, as a file writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Publishes => "publishes",
            Self::Merges => "merges",
            Self::Deletes => "deletes",
        }
    }
}

impl Form {
    /// Whether a rule of this form answers for the person, by a yes or by taking a recommendation,
    /// and so waits for the person's confirmation.
    pub fn answers(&self) -> bool {
        match self {
            Self::Yes { .. } | Self::Recommended { .. } => true,
            Self::Ask { .. } => false,
        }
    }

    /// The form in the words of its file: `yes`, `recommended` or `ask`, and what it names, as
    /// `recommended = { kinds = ["question"], after = "30m" }`. A list that names nothing is left
    /// out, and a wait is in the longest unit that holds it whole.
    pub fn says(&self) -> String {
        let list = |key: &str, texts: Vec<String>| {
            let quoted: Vec<String> = texts.iter().map(|text| quoted(text)).collect();
            (!texts.is_empty()).then(|| format!("{key} = [{}]", quoted.join(", ")))
        };
        let classes = |classes: &[ToolClass]| {
            list("classes", classes.iter().map(ToString::to_string).collect())
        };
        let patterns = |patterns: &[Pattern]| {
            let texts = patterns.iter().map(|pattern| pattern.as_str().to_owned());
            list("patterns", texts.collect())
        };
        let consequences = |key: &str, named: &[Consequence]| {
            list(key, named.iter().map(|one| one.name().to_owned()).collect())
        };
        let (form, parts) = match self {
            Self::Yes {
                classes: of,
                patterns: matched,
                also,
            } => (
                "yes",
                vec![classes(of), patterns(matched), consequences("also", also)],
            ),
            Self::Recommended { kinds, after } => (
                "recommended",
                vec![
                    list("kinds", kinds.clone()),
                    Some(format!("after = \"{}\"", wait_text(*after))),
                ],
            ),
            Self::Ask {
                classes: of,
                patterns: matched,
                consequences: named,
            } => (
                "ask",
                vec![
                    classes(of),
                    patterns(matched),
                    consequences("consequences", named),
                ],
            ),
        };
        let parts: Vec<String> = parts.into_iter().flatten().collect();
        if parts.is_empty() {
            format!("{form} = {{}}")
        } else {
            format!("{form} = {{ {} }}", parts.join(", "))
        }
    }
}

/// A text as a string of TOML: in `"`, with `\` and `"` escaped. A pattern holds no control
/// character.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A wait as a file writes it, in the longest unit that holds it whole. A rule waits whole seconds
/// ([`wait`]).
fn wait_text(wait: Duration) -> String {
    let seconds = wait.as_millis() / 1_000;
    let (unit, of) = [("d", 86_400), ("h", 3_600), ("m", 60)]
        .into_iter()
        .find(|(_, of)| seconds >= *of && seconds.is_multiple_of(*of))
        .unwrap_or(("s", 1));
    format!("{}{unit}", seconds / of)
}

/// A rule as its file declares it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RuleDefinition {
    /// Its name, unique in its file.
    pub name: RuleName,
    /// The paths of the projects it holds in, each with its place in the file.
    pub projects: Vec<(ProjectPath, Place)>,
    /// What it does.
    pub form: Form,
}

/// An inbox file as the registry loaded it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InboxDefinition {
    /// Its rules, in their order.
    pub rules: Vec<RuleDefinition>,
}

/// Where a rule in force holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    /// In every project, and for an item of no project.
    Everywhere,
    /// In these projects and the projects under them.
    Projects(Vec<ProjectId>),
    /// In these projects alone, and in none that stands under one of them.
    Only(Vec<ProjectId>),
}

/// A standing rule in force, with its projects found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StandingRule {
    /// Its name.
    pub name: RuleName,
    /// The project whose file declares it, or `None` for the installation's own.
    pub project: Option<ProjectId>,
    /// Where it holds.
    pub scope: Scope,
    /// What it does.
    pub form: Form,
}

/// A standing rule in force, with where it stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DeclaredRule {
    /// The rule.
    pub rule: StandingRule,
    /// The file that declares it, as a problem of the registry names it.
    pub file: String,
    /// The line of the file at which it stands, from 1.
    pub line: u32,
}

/// A rule as a person confirms it: all that decides an answer, and the file that declares it.
///
/// A rule for a project holds in the projects under it as well. Here each of them is named, so that
/// one which a session puts under them later is a change that the person sees.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spelled {
    /// Its name.
    pub name: RuleName,
    /// The file that declares it, as the registry shows it. With the name it says which rule this
    /// is, since the checkouts of one project may each declare one of a name.
    pub file: String,
    /// The project whose file declares it, or `None` for the installation's own.
    pub project: Option<ProjectId>,
    /// The paths of the projects that it names, in their order and each once, also those at which no
    /// project stands. None for a rule that names no project.
    pub names: Vec<String>,
    /// Where it holds.
    pub holds_in: Reach,
    /// What it does.
    pub form: Form,
}

/// Where a rule holds, as a person confirms it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reach {
    /// Everywhere: for a rule that answers, in each project that is confirmed with it.
    Everywhere,
    /// In these projects, those that it names or whose file declares it, and those under them, in
    /// the order of their paths.
    Projects(Vec<ProjectId>),
}

/// A project of the tree, with its place there. Many are in the order of their paths, by their
/// bytes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct ProjectAt {
    /// Its names from the top, joined by `/`. The last is its own.
    pub path: String,
    /// The project.
    pub project: ProjectId,
    /// The project under which it stands, or `None` at the top.
    pub parent: Option<ProjectId>,
}

/// A rule as a file declares it now: what a person confirms of it, and where it stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SpelledAt {
    /// What a person confirms.
    pub rule: Spelled,
    /// The line of the file at which it stands, from 1.
    pub line: u32,
    /// The folder of the checkout whose file it is, or `None` for a file of the home.
    pub checkout: Option<PathBuf>,
}

/// The rules that [`declared`] gives of a snapshot, in its order, each as a person confirms it,
/// where `projects` are those of the tree ([`projects`]).
pub fn spelled(snapshot: &Snapshot, projects: &[ProjectAt]) -> Vec<SpelledAt> {
    let spell = |(names, checkout, declared): (Vec<ProjectPath>, Option<PathBuf>, DeclaredRule)| {
        let names: BTreeSet<String> = names.iter().map(text_of).collect();
        let below = |path: &str| {
            (names.iter()).any(|named| {
                let below = path.strip_prefix(named.as_str());
                below.is_some_and(|below| below.is_empty() || below.starts_with('/'))
            })
        };
        let holds_in = match declared.rule.project {
            None if names.is_empty() => Reach::Everywhere,
            None => Reach::Projects(
                (projects.iter())
                    .filter(|at| below(&at.path))
                    .map(|at| at.project)
                    .collect(),
            ),
            Some(own) => Reach::Projects(under(own, projects)),
        };
        SpelledAt {
            rule: Spelled {
                name: declared.rule.name,
                file: declared.file,
                project: declared.rule.project,
                names: names.into_iter().collect(),
                holds_in,
                form: declared.rule.form,
            },
            line: declared.line,
            checkout,
        }
    };
    named(snapshot).into_iter().map(spell).collect()
}

/// The project `own` and those under it, in the order of `projects`, where each stands after the one
/// above it.
fn under(own: ProjectId, projects: &[ProjectAt]) -> Vec<ProjectId> {
    let mut held: Vec<ProjectId> = Vec::new();
    for at in projects {
        if at.project == own || at.parent.is_some_and(|above| held.contains(&above)) {
            held.push(at.project);
        }
    }
    held
}

/// The projects of a snapshot about which every file that loads says the same ([`project::Tree::agreed`]),
/// each once, in the order of their paths. One of which another file says another path or another id is none
/// of them, nor is one below it, also where the tree holds it by the file that goes before the other: a
/// session can write either file, and the person confirms a rule for one place of a project. So no rule is
/// confirmed for it until the files agree.
pub fn projects(snapshot: &Snapshot) -> Vec<ProjectAt> {
    let placed = placed(snapshot);
    let mut projects: Vec<ProjectAt> = (placed.iter())
        .map(|(path, project)| ProjectAt {
            path: text_of(path),
            project: *project,
            parent: path.parent().and_then(|above| placed.get(&above).copied()),
        })
        .collect();
    projects.sort_unstable();
    projects
}

/// A project file that loads, whether the tree holds its project or leaves it out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Claim {
    /// The file, as the registry shows it.
    pub file: String,
    /// The folder of the checkout whose file it is, or `None` for a file of the home.
    pub checkout: Option<PathBuf>,
    /// The id that it gives its project.
    pub project: ProjectId,
    /// The path that it gives it.
    pub path: String,
    /// The folders that it names, each with the node where it names one.
    pub folders: Vec<(Option<LandscapeName>, Folder)>,
}

/// Every project file of a snapshot, with what it claims. Two files that claim one id with two paths,
/// or one path with two ids, leave both projects out of [`projects`], and two that name one folder leave
/// open whose it is. A session can write such a file in a folder of its own.
///
/// A folder of this node that lies on another machine ([`hive_core::place::reach`]) is none of a claim, so that
/// nobody asks the disk for it. Its file counts as one that does not read ([`unread`]).
pub fn claims(snapshot: &Snapshot) -> Vec<Claim> {
    (snapshot.all::<ProjectKind>().iter())
        .map(|one| {
            let file = snapshot.shown(&one.origin, &one.path).unwrap_or_default();
            let of = &one.definition;
            Claim {
                file: file.to_owned(),
                checkout: checkout_of(&one.origin),
                project: of.id,
                path: text_of(&of.path),
                folders: (of.workspaces.iter())
                    .filter(|named| !names_elsewhere(&one.origin, named))
                    .map(|one| (one.node.clone(), one.path.clone()))
                    .collect(),
            }
        })
        .collect()
}

/// Whether a project file that comes from `origin` names, with `named`, a folder of this node that lies on
/// another machine ([`hive_core::place::reach`]).
fn names_elsewhere(origin: &Origin, named: &WorkspaceEntry) -> bool {
    let spelled = |folder: &Folder| Spelling::of(System::here(), folder);
    let lies_in = match origin {
        Origin::Root(root) => Folder::new(root.folder().display().to_string()).ok(),
        _ => None,
    };
    let is_elsewhere = |lies_in: &Folder| spelled(&named.path).is_elsewhere(&spelled(lies_in));
    named.node.is_none() && lies_in.is_none_or(|lies_in| is_elsewhere(&lies_in))
}

/// The folder of the checkout from which a definition comes.
fn checkout_of(origin: &Origin) -> Option<PathBuf> {
    match origin {
        Origin::Root(Root::Repository(checkout)) => Some(checkout.clone()),
        _ => None,
    }
}

/// The id of each project about which the files of a snapshot agree, by its path: they all give it the
/// same one.
fn placed(snapshot: &Snapshot) -> BTreeMap<ProjectPath, ProjectId> {
    let tree = project::tree(snapshot);
    let ids: BTreeSet<ProjectId> = tree.agreed().map(|project| project.id).collect();
    (snapshot.all::<ProjectKind>().iter())
        .map(|one| (one.definition.path.clone(), one.definition.id))
        .filter(|(_, id)| ids.contains(id))
        .collect()
}

/// Whether the installation's own file reads now, or is not there. A file that does not load any
/// more keeps in the snapshot what it said last, so its rules alone do not tell. `false` for a snapshot
/// without a home, as one from before the first load: it does not say what the file says.
pub fn reads(snapshot: &Snapshot) -> bool {
    let homes = (snapshot.roots().iter()).filter(|root| matches!(root, Root::Home(_)));
    let mut places: Vec<String> = Vec::new();
    for home in homes {
        places.push(home.folder().display().to_string());
        let own = FilePath::new(FILE).and_then(|path| {
            let shown = snapshot.shown(&Origin::Root(home.clone()), &path);
            shown.map(str::to_owned)
        });
        places.extend(own);
    }
    let kept_out = |problem: &Problem| places.contains(&problem.file) && stops(problem);
    !places.is_empty() && !snapshot.problems().iter().any(kept_out)
}

/// A file that may declare a rule or a project and that does not load now, or a folder that may hold
/// one and that cannot be listed.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct NotRead {
    /// The file or the folder, as the registry shows it.
    pub file: String,
    /// Where it lies, which says whose it is while nobody can read it.
    pub lies_in: LiesIn,
}

/// Where a file that does not load lies.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum LiesIn {
    /// In the home, and in the folder of no project: the installation's own.
    Home,
    /// In the folder that the home keeps for the project of this path, its names joined by `/`, or it
    /// is that folder. Empty for the folder of all of them.
    Kept(String),
    /// In this checkout.
    Checkout(PathBuf),
}

/// The files that may declare a rule or a project and that do not load now, in their order and each
/// once: the installation's own, and those of every project. A folder that is not read may hold such
/// a file, so it counts as one, and so does a project file that names a folder on another machine, for which
/// nobody asks ([`claims`]).
pub fn unread(snapshot: &Snapshot) -> Vec<NotRead> {
    // Every file of another kind has one of these endings, and no folder of definitions has.
    let of_another_kind = |file: &str| {
        let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
        let ends = |ending: &&str| name.ends_with(ending);
        ![FILE, PROJECT_FILE].contains(&name) && [".toml", ".md", ".yaml"].iter().any(ends)
    };
    let problems = (snapshot.problems().iter())
        .filter(|problem| stops(problem) && !of_another_kind(&problem.file))
        .map(|problem| problem.file.as_str());
    let elsewhere = (snapshot.all::<ProjectKind>().into_iter())
        .filter(|one| {
            let mut named = one.definition.workspaces.iter();
            named.any(|named| names_elsewhere(&one.origin, named))
        })
        .filter_map(|one| snapshot.shown(&one.origin, &one.path));
    let files: BTreeSet<&str> = problems.chain(elsewhere).collect();
    (files.into_iter())
        .map(|file| NotRead {
            file: file.to_owned(),
            lies_in: lies_in(snapshot, file),
        })
        .collect()
}

/// Where the file that the registry shows as `file` lies: in the innermost checkout around it, or in
/// the home.
fn lies_in(snapshot: &Snapshot, file: &str) -> LiesIn {
    // A folder of a root is held against the file as it is shown, also where its name is no text.
    let below = |folder: &Path| {
        let folder = folder.display().to_string();
        Path::new(file).strip_prefix(folder).map(Path::to_owned)
    };
    let checkouts = snapshot.roots().iter().filter_map(|root| match root {
        Root::Repository(checkout) => Some((checkout, below(checkout).ok()?)),
        Root::Home(_) | Root::Kept { .. } => None,
    });
    let innermost = checkouts.min_by_key(|(_, below)| below.components().count());
    if let Some((checkout, _)) = innermost {
        return LiesIn::Checkout(checkout.clone());
    }
    let kept = snapshot.roots().iter().find_map(|root| match root {
        Root::Home(home) => below(&home.join(PROJECTS)).ok(),
        Root::Repository(_) | Root::Kept { .. } => None,
    });
    kept.map_or(LiesIn::Home, |below| {
        let names = below.iter().map(|name| name.to_string_lossy());
        let names: Vec<_> = names
            .filter(|name| ![FILE, PROJECT_FILE].contains(&name.as_ref()))
            .collect();
        LiesIn::Kept(names.join("/"))
    })
}

/// Whether `problem` says that a file or a folder is not read: a folder that cannot be listed is a
/// warning, and a file that does not load is an error. An error of a file that loads all the same
/// ([`Problem::is_of_a_file_that_loads`]) keeps nothing of it from being read.
fn stops(problem: &Problem) -> bool {
    let is_error = problem.severity == Severity::Error && !problem.is_of_a_file_that_loads();
    is_error || problem.code == Code::Unreadable
}

/// The text of a path: its names joined by `/`.
fn text_of(path: &ProjectPath) -> String {
    let names: Vec<&str> = path.names().iter().map(|name| name.as_str()).collect();
    names.join("/")
}

/// The rules in force in a snapshot, as [`declared`] gives them, without where each stands.
pub fn in_force(snapshot: &Snapshot) -> Vec<StandingRule> {
    let declared = declared(snapshot);
    declared.into_iter().map(|declared| declared.rule).collect()
}

/// The rules in force in a snapshot, each with where it stands: the installation's first, then
/// those of each project's file, each in the order of its file. A path of `projects` that names no
/// project holds in none, and a rule of a project's file whose project did not load holds nowhere
/// and is left out.
///
/// Where two files disagree about a project, a rule holds in what either says of it, so that one that asks
/// goes on asking in both. [`projects`] gives none of the two, and one of the files does not read
/// ([`unread`]), so no rule answers there.
pub fn declared(snapshot: &Snapshot) -> Vec<DeclaredRule> {
    let named = named(snapshot);
    named.into_iter().map(|(_, _, declared)| declared).collect()
}

/// The rules of [`declared`], each with the paths of the projects that its file names, and with the
/// checkout whose file it is.
fn named(snapshot: &Snapshot) -> Vec<(Vec<ProjectPath>, Option<PathBuf>, DeclaredRule)> {
    let projects: Vec<(ProjectPath, ProjectId)> = snapshot
        .all::<ProjectKind>()
        .iter()
        .map(|one| (one.definition.path.clone(), one.definition.id))
        .collect();
    let mut loaded = snapshot.all::<InboxKind>();
    loaded.sort_by_key(|one| !matches!(one.origin, Origin::Root(Root::Home(_))));
    let mut rules = Vec::new();
    for one in loaded {
        let declared_by = match &one.origin {
            Origin::Root(Root::Home(_)) | Origin::Shipped => None,
            origin => match project::project_of(snapshot, origin) {
                Some(id) => Some(id),
                None => continue,
            },
        };
        let file = snapshot.shown(&one.origin, &one.path).unwrap_or_default();
        // A file that is made holds every rule that it writes, so the place of a rule in the
        // definition is its place in the file.
        for (index, rule) in one.definition.rules.iter().enumerate() {
            let place = snapshot.place(&one.origin, &one.path, &Places::item("rule", index));
            let scope = match declared_by {
                Some(id) => Scope::Projects(vec![id]),
                None if rule.projects.is_empty() => Scope::Everywhere,
                None => Scope::Projects(
                    projects
                        .iter()
                        .filter(|(path, _)| rule.projects.iter().any(|(named, _)| named == path))
                        .map(|(_, id)| *id)
                        .collect(),
                ),
            };
            let declared = DeclaredRule {
                rule: StandingRule {
                    name: rule.name.clone(),
                    project: declared_by,
                    scope,
                    form: rule.form.clone(),
                },
                file: file.to_owned(),
                line: place.line,
            };
            let names = rule.projects.iter().map(|(path, _)| path.clone());
            rules.push((names.collect(), checkout_of(&one.origin), declared));
        }
    }
    rules
}

#[cfg(test)]
mod tests;
