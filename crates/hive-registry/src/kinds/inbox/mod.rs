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

use hive_core::event::tool::ToolClass;
use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::time::Duration;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{Root, Scope as FileScope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern as FilePattern};
use crate::kinds::project::{self, ProjectKind, ProjectPath};
use crate::place::{Place, Places};
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};

/// The kind of the inbox file.
#[derive(Clone, Copy, Debug, Default)]
pub struct InboxKind;

/// The patterns of the inbox file.
const PATTERNS: &[FilePattern] = &[
    FilePattern {
        scope: FileScope::Installation,
        glob: "inbox.toml",
    },
    FilePattern {
        scope: FileScope::Project,
        glob: "inbox.toml",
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
        let mut names: Vec<String> = Vec::new();
        for (index, rule) in fields.rule.into_iter().enumerate() {
            let at = Places::item("rule", index);
            if names.contains(&rule.name) {
                problems.push(file.problem(
                    &Places::key(&at, "name"),
                    Code::DuplicateName,
                    "each rule of the file has a name of its own",
                ));
            } else {
                names.push(rule.name.clone());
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
    for (index, text) in texts.iter().enumerate() {
        match ToolClass::try_from(text.clone()) {
            Ok(class) if classes.contains(&class) => {}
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

/// The rules in force in a snapshot, as [`declared`] gives them, without where each stands.
pub fn in_force(snapshot: &Snapshot) -> Vec<StandingRule> {
    let declared = declared(snapshot);
    declared.into_iter().map(|declared| declared.rule).collect()
}

/// The rules in force in a snapshot, each with where it stands: the installation's first, then
/// those of each project's file, each in the order of its file. A path of `projects` that names no
/// project holds in none, and a rule of a project's file whose project did not load holds nowhere
/// and is left out.
pub fn declared(snapshot: &Snapshot) -> Vec<DeclaredRule> {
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
            rules.push(DeclaredRule {
                rule: StandingRule {
                    name: rule.name.clone(),
                    project: declared_by,
                    scope,
                    form: rule.form.clone(),
                },
                file: file.to_owned(),
                line: place.line,
            });
        }
    }
    rules
}

#[cfg(test)]
mod tests;
