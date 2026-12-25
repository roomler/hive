//! The template file: `templates/<name>.yaml` in a project's folder and in the home, YAML
//! (`docs/concepts/template.md`).
//!
//! ```yaml
//! # .hive/templates/second-opinion.yaml
//! name: second-opinion
//! at: agent.says_done
//! when: { role: developer, paths: ["crates/media/**"] }
//! takes: [diff, brief]
//! gives: [findings]
//! ladder:
//!   - script: "cargo test -p media"
//!   - agent: { role: reviewer, harness: other-family, tier: deep }
//! limits: { budget_usd: 3, timeout: 20m }
//! ```
//!
//! # Rules of one file
//!
//! - The file's stem is the template's name, by the rule of every name. `name` may be left out,
//!   and where it is written it equals the stem, or the file is `name_differs`.
//! - `at` is one point or a list of points, each once and each one of
//!   [`POINTS`](crate::kinds::rules::POINTS). A template without `at` stands on no point and is
//!   used by its name alone, as by a step of a workflow.
//! - `ladder` has a rung at least, and each rung is one of `code`, `script` and `agent`. The rungs
//!   are written cheapest first: no code after a script, and nothing after an agent, so a ladder
//!   has one agent at the most.
//! - What a rung runs may stand on each point of `at`: a script on no point of milliseconds, an
//!   agent only on a point of minutes. A template with an agent on a hot point is `wrong_value` at
//!   the rung, and the message names the template, the point and the line of `at`.
//! - `script` is a program and its arguments, separated by blanks, each of which may stand in
//!   quotes ([`words`]). It is started without a shell, so a sign that a shell would read is
//!   refused. `shell` beside it names the shell that is given the text as it stands. `cmd` reads one
//!   line and no more, so a text for it has one.
//! - `takes` and `gives` are names, each once, and no list of a file holds more than [`MOST`].
//! - `limits` holds `budget_usd`, `timeout`, `questions` and `on_fail`. A template with an agent
//!   has a budget above 0, and one without takes no `budget_usd` and no `questions`. `timeout` is a
//!   whole number above 0 and `s`, `m` or `h`, at most [`SECONDS`] on a point of seconds, and none
//!   on a point of milliseconds. Each use has the time that its own point can wait, also where a rule
//!   puts the template there, and where the file writes none a default by the point and the rungs, so
//!   that no use is without a limit of time ([`TemplateDefinition::time_at`]).
//! - `on_fail` is `needs-you`, `refuse` or `go-on`. `refuse` stands on no point after which nothing
//!   is left to refuse, such as the end of a run. Where it is left out, each use has what holds at its
//!   own point: `go-on` on such a point, and `refuse` on every other and where a use has no point
//!   ([`Limits::on_fail_at`]). So a template on points of both kinds lets nothing pass at the one
//!   because it stands on the other, and neither does one that a rule puts on a second point.
//!   A rule gives a limit of time of its own, and the lesser of the two holds. Whichever of them ends a
//!   use, `on_fail` says what happens. The `unreachable` of the rule is for the case that no use began.
//!
//! # Across files
//!
//! A template of a project replaces the template of one name of the installation, and one of the
//! installation replaces one that Hive ships. A template with `setting: limit` is replaced by none:
//! a nearer file of its name is `duplicate_name`. Three distances are told apart here: a project, the
//! home, and what ships. Which project lies below which is not, so a limit of a grouping that the home
//! keeps is not held here against a file of a project below it. Which definition is in force is decided
//! above this crate, which knows the tree and holds every limit, also where such a file loads.
//!
//! A rule of `rules.toml` may put a template on a point that the template does not name itself. So the
//! template that a rule names is held against each point of the rule, as if the template named it: an
//! agent or a script on a point that does not wait for one is `wrong_value` at the rule, and so is
//! `on_fail: refuse` on a point after which nothing is left to refuse. A template that runs an agent
//! where the rule says `runs = "script"` is `wrong_value` at `runs`: the person's rule says what it may
//! cost, and a file of a project cannot raise that. A rule that names a template which no file declares,
//! or whose file does not load, is a warning, as it runs nothing. What ships is not held against a rule
//! where a file of the home replaces it. A rule with such an error stays in the list, so whoever starts a
//! use asks [`unfit`] again of the template that is in force.
//!
//! No message repeats a value of the file but the names of points, and the name of the template,
//! which is that of the file. One of a rule names the file of the template too, since several may
//! declare one of its name.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_core::cost::Money;
use hive_core::event::KindName;
use hive_core::event::schedule::OutputName;
use hive_core::event::template::Point;
use hive_core::event::tool::ToolClass;
use hive_core::name::{HarnessName, RoleName, TemplateName};
use hive_core::placement::Tier;
use hive_core::time::Duration;

use crate::file::{Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Loaded, Pattern, Shipped};
use crate::kinds::router::{PathGlob, TIERS, tier_of};
use crate::kinds::rules::{Act, POINTS, RulesKind, Runs, Unreachable, Wait, limit_of, wait_of};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};
use crate::value::{Amount, PlainName};

mod written;

pub mod words;

pub use written::{
    AgentEntry, LimitsEntry, OnFail, OneOrMore, RungEntry, Setting, Shell, TemplateFile, WhenEntry,
};

/// The kind of the template file.
#[derive(Clone, Copy, Debug, Default)]
pub struct TemplateKind;

/// The patterns of the template file.
const PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "templates/*.yaml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "templates/*.yaml",
    },
];

/// The files that Hive ships. A template of them acts once this build has the code that its ladder
/// names, which is decided above this crate.
const SHIPPED: &[Shipped] = &[
    Shipped {
        path: "templates/analyser.yaml",
        text: include_str!("shipped/analyser.yaml"),
    },
    Shipped {
        path: "templates/optimizer.yaml",
        text: include_str!("shipped/optimizer.yaml"),
    },
    Shipped {
        path: "templates/planner.yaml",
        text: include_str!("shipped/planner.yaml"),
    },
    Shipped {
        path: "templates/sanitizer.yaml",
        text: include_str!("shipped/sanitizer.yaml"),
    },
    Shipped {
        path: "templates/verifier.yaml",
        text: include_str!("shipped/verifier.yaml"),
    },
];

/// The most that a use may take on a point of seconds, in milliseconds.
pub const SECONDS: u64 = 60_000;

/// The most entries of a list of a file: its points, its rungs, its names, its tools and its paths.
/// More is no template, and each is held against the others.
pub const MOST: usize = 64;

/// The points after which nothing is left to refuse: what they tell of has happened.
const HAPPENED: &[&str] = &["worker.after_stop", "session.waits", "run.after_end"];

/// A template as the registry loaded it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TemplateDefinition {
    /// Its name.
    pub name: TemplateName,
    /// One line on what it does.
    pub description: Option<String>,
    /// Whether a nearer file may replace it.
    pub setting: Setting,
    /// The points it stands on, each one of the rules' points, or none where it is used by its
    /// name alone.
    pub at: Vec<Point>,
    /// For which agent and which paths it acts at its points.
    pub when: When,
    /// What it takes in.
    pub takes: Vec<OutputName>,
    /// What it gives back.
    pub gives: Vec<OutputName>,
    /// What carries it out, cheapest first: one rung at least, and an agent only as the last.
    pub ladder: Vec<Rung>,
    /// Its limits.
    pub limits: Limits,
}

impl TemplateDefinition {
    /// The agent of its ladder, where it has one.
    pub fn agent(&self) -> Option<&Agent> {
        self.ladder.iter().find_map(|rung| match rung {
            Rung::Agent(agent) => Some(agent),
            Rung::Code(_) | Rung::Script(_) => None,
        })
    }

    /// The dearest that its ladder runs beside code, or `None` where it runs code alone.
    pub fn runs(&self) -> Option<Runs> {
        if self.agent().is_some() {
            Some(Runs::Agent)
        } else {
            let script = |rung: &Rung| matches!(rung, Rung::Script(_));
            self.ladder.iter().any(script).then_some(Runs::Script)
        }
    }

    /// The most that a use at `point` may take, or one at no point, as a step of a workflow. A point of
    /// milliseconds gives its code the time that it has, and one of seconds waits no longer than
    /// [`SECONDS`], whatever the file says for its other points or for the one of a rule. Where the file
    /// says nothing, it follows from the point and the rungs.
    pub fn time_at(&self, point: Option<&Point>) -> Duration {
        let written = self.limits.time.map(Duration::as_millis);
        let millis = match (point.and_then(wait_of), written) {
            (Some(Wait::Milliseconds), _) => 30,
            (Some(Wait::Seconds), written) => written.unwrap_or(SECONDS / 2).min(SECONDS),
            (_, Some(written)) => written,
            (_, None) => match self.runs() {
                Some(Runs::Agent) => 3_600_000,
                Some(Runs::Script) => 600_000,
                None => SECONDS,
            },
        };
        Duration::from_millis(millis).unwrap_or(Duration::ZERO)
    }
}

/// For which agent and which paths a template acts at its points. A part left out holds always.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct When {
    /// The role of the agent.
    pub role: Option<RoleName>,
    /// The kind of its task.
    pub kind: Option<PlainName>,
    /// Patterns of the paths it touched, or none for all.
    pub paths: Vec<PathGlob>,
}

/// One rung of a ladder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Rung {
    /// Code built into Hive, by its name, such as `plan.match`.
    Code(KindName),
    /// A script.
    Script(Script),
    /// An agent.
    Agent(Agent),
}

/// What a script rung starts.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Script {
    /// A program and its arguments, started without a shell.
    Words {
        /// The program.
        program: String,
        /// Its arguments.
        arguments: Vec<String>,
    },
    /// A text that a shell is given.
    Shell {
        /// The shell.
        shell: Shell,
        /// The text, as it stands in the file.
        text: String,
    },
}

/// The agent of an agent rung, which the router places.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Agent {
    /// Its role.
    pub role: RoleName,
    /// The harness that the router is asked for, where the file names one: the name of a harness,
    /// or `other-family` as in a rule of the router.
    pub harness: Option<HarnessName>,
    /// The tier, where the file names one. The role's holds otherwise.
    pub tier: Option<Tier>,
    /// What it may use, or `None` where the file writes no `tools` and the role's hold.
    pub tools: Option<Vec<Tool>>,
    /// The skills it is given beside those of its role.
    pub skills: Vec<PlainName>,
}

/// What an agent rung allows its agent to use.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Tool {
    /// A class of tools.
    Class(ToolClass),
    /// A tool of Hive's toolbelt, by its name, such as `ask_person`.
    Toolbelt(PlainName),
}

/// The limits of a use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// The most that its agent may cost, where it has one.
    pub budget: Option<Money>,
    /// The most that a use may take, all its rungs together, as the file says it, or `None` where it says
    /// nothing. What holds for a use is [`TemplateDefinition::time_at`].
    pub time: Option<Duration>,
    /// The most questions that its agent may ask the person, where the file says it.
    pub questions: Option<u32>,
    /// What the file says happens when no rung answered, or `None` where it says nothing. What holds
    /// for a use is [`Limits::on_fail_at`].
    pub on_fail: Option<OnFail>,
}

impl Limits {
    /// What happens when no rung answered in a use at `point`, or in one at no point, as a step of a
    /// workflow. Where the file says nothing, what waits at the point is refused, and goes on where
    /// nothing is left to refuse.
    pub fn on_fail_at(&self, point: Option<&Point>) -> OnFail {
        self.on_fail.unwrap_or(if point.is_some_and(happened) {
            OnFail::GoOn
        } else {
            OnFail::Refuse
        })
    }
}

/// Whether a point tells of what has happened, so that nothing is left to refuse there.
fn happened(point: &Point) -> bool {
    HAPPENED.contains(&point.as_str())
}

impl Kind for TemplateKind {
    type Fields = TemplateFile;
    type Definition = TemplateDefinition;
    const NAME: &'static str = "template";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Yaml,
            patterns: PATTERNS,
        }
    }

    fn shipped(&self) -> &'static [Shipped] {
        SHIPPED
    }

    fn make(
        &self,
        fields: TemplateFile,
        file: &FileOf<'_>,
    ) -> Result<TemplateDefinition, Vec<Problem>> {
        let mut making = Making {
            file,
            problems: Vec::new(),
        };
        let name = making.name(fields.name.as_ref());
        let shown = name.as_ref().map_or("", TemplateName::as_str);
        if !making.short(&fields) {
            return Err(making.problems);
        }
        let ladder = making.ladder(&fields.ladder);
        making.points(shown, &fields.at.0, &fields.ladder);
        let when = making.when(&fields.when);
        making.once("takes", &fields.takes);
        making.once("gives", &fields.gives);
        let limits = making.limits(&fields.limits, &fields.at.0, &fields.ladder);
        match (name, ladder, when, limits) {
            (Some(name), Some(ladder), Some(when), Some(limits)) if making.problems.is_empty() => {
                Ok(TemplateDefinition {
                    name,
                    description: fields.description,
                    setting: fields.setting,
                    at: fields.at.0,
                    when,
                    takes: fields.takes,
                    gives: fields.gives,
                    ladder,
                    limits,
                })
            }
            _ => Err(making.problems),
        }
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let all = snapshot.all::<TemplateKind>();
        // Of each name, how far out its furthest limit lies.
        let mut limits: BTreeMap<&TemplateName, u8> = BTreeMap::new();
        for one in &all {
            if one.definition.setting == Setting::Limit {
                let far = limits.entry(&one.definition.name).or_default();
                *far = distance(&one.origin).max(*far);
            }
        }
        for nearer in &all {
            let limited = limits
                .get(&nearer.definition.name)
                .is_some_and(|far| *far > distance(&nearer.origin));
            if limited {
                problems.push(snapshot.problem(
                    &nearer.origin,
                    &nearer.path,
                    "name",
                    Code::DuplicateName,
                    format!(
                        "`{}` is a limit where it is declared further out, and no nearer file replaces a limit: that one holds, so give this template a name of its own",
                        nearer.definition.name
                    ),
                ));
            }
        }
        of_rules(snapshot, &all, problems);
    }
}

/// Holds the template that each rule names against the points of the rule. The rules stand in the home
/// alone and hold in every project, and a project may replace a template of the home. So a rule may
/// meet each template of the name, wherever that is declared, and each is held.
fn of_rules(snapshot: &Snapshot, all: &[&Loaded<TemplateDefinition>], problems: &mut Vec<Problem>) {
    let mut by_name: BTreeMap<&TemplateName, Vec<&Loaded<TemplateDefinition>>> = BTreeMap::new();
    for one in all {
        by_name.entry(&one.definition.name).or_default().push(one);
    }
    // A file that does not load has a problem.
    let broken: BTreeSet<&str> = (snapshot.problems().iter())
        .filter_map(|problem| template_of(Path::new(&problem.file)))
        .collect();
    for file in snapshot.all::<RulesKind>() {
        // A file that is made holds every rule that it writes, so the place of a rule in the
        // definition is its place in the file.
        for (index, rule) in file.definition.rules.iter().enumerate() {
            let Act::Template { template, runs, .. } = &rule.act else {
                continue;
            };
            let at = |key: &str| Places::key(&Places::item("rule", index), key);
            let Some(named) = by_name.get(template) else {
                let place = snapshot.place(&file.origin, &file.path, &at("template"));
                problems.push(Problem::warning(
                    snapshot.shown(&file.origin, &file.path).unwrap_or_default(),
                    place.line,
                    place.column,
                    Code::WrongValue,
                    runs_nothing(broken.contains(template.as_str()), rule.unreachable),
                ));
                continue;
            };
            // What ships is in force in no project where the home replaces it.
            let of_home = |one: &&Loaded<TemplateDefinition>| distance(&one.origin) == 1;
            let replaced = named.iter().any(of_home);
            // One template is named: the person mends that, and the next one is found after it.
            let refused = named.iter().find_map(|one| {
                let ships = one.origin == Origin::Shipped;
                if ships && replaced && one.definition.setting == Setting::Default {
                    return None;
                }
                let (key, why) = unfit(&one.definition, &rule.at, *runs)?;
                Some((one, key, why))
            });
            if let Some((one, key, why)) = refused {
                let of = snapshot.shown(&one.origin, &one.path).unwrap_or_default();
                problems.push(snapshot.problem(
                    &file.origin,
                    &file.path,
                    &at(key),
                    Code::WrongValue,
                    format!("the template `{template}` of {of} {why}"),
                ));
            }
        }
    }
}

/// Why a rule on these points, which says what it runs, cannot run a template: the key of the rule
/// and the reason, or `None` where it can. A rule that names such a template stands in the list all the
/// same, with an error of `hive check`, so the start of a use asks this too.
pub fn unfit(
    template: &TemplateDefinition,
    at: &[Point],
    says: Runs,
) -> Option<(&'static str, String)> {
    let runs = template.runs();
    let hot = runs.and_then(|runs| {
        at.iter().find_map(|point| {
            let wait = wait_of(point)?;
            (!wait.may_run(runs)).then_some((runs, point, wait))
        })
    });
    if let Some((runs, point, wait)) = hot {
        let why = format!(
            "runs {} and the rule puts it on the point `{}`: {}",
            in_words(runs),
            point.as_str(),
            allowed(wait)
        );
        return Some(("template", why));
    }
    if template.limits.on_fail == Some(OnFail::Refuse)
        && let Some(point) = at.iter().find(|point| happened(point))
    {
        let why = format!(
            "refuses where it fails, and the rule puts it on the point `{}`, where nothing is left to refuse",
            point.as_str()
        );
        return Some(("template", why));
    }
    (runs == Some(Runs::Agent) && says == Runs::Script).then(|| {
        let why = "runs an agent, which costs money, and the rule says that it runs a script: write `runs = \"agent\"`, or name another template";
        ("runs", why.to_owned())
    })
}

/// The name of the template that a file declares, or `None` where it is no template file.
fn template_of(file: &Path) -> Option<&str> {
    let folder = file.parent()?.file_name()?;
    let is_one = folder == "templates" && file.extension()? == "yaml";
    file.file_stem()?.to_str().filter(|_| is_one)
}

/// What is said of a rule whose template does not load, or of which there is none.
const fn runs_nothing(is_there: bool, unreachable: Unreachable) -> &'static str {
    match (is_there, unreachable) {
        (true, Unreachable::Open) => {
            "the template of this name does not load: until its file does, the rule runs nothing and what waits at its points goes on"
        }
        (true, Unreachable::Closed) => {
            "the template of this name does not load: until its file does, the rule runs nothing and refuses what waits at its points"
        }
        (false, Unreachable::Open) => {
            "no file declares a template of this name, and Hive ships none: the rule runs nothing and what waits at its points goes on"
        }
        (false, Unreachable::Closed) => {
            "no file declares a template of this name, and Hive ships none: the rule runs nothing and refuses what waits at its points"
        }
    }
}

/// What a template runs, in words.
const fn in_words(runs: Runs) -> &'static str {
    match runs {
        Runs::Script => "a script",
        Runs::Agent => "an agent",
    }
}

/// How far out an origin lies: a project is nearest, whichever root holds it, then the home, then what
/// Hive ships.
fn distance(origin: &Origin) -> u8 {
    match origin {
        Origin::Root(Root::Repository(_) | Root::Kept { .. }) => 0,
        Origin::Root(Root::Home(_)) => 1,
        Origin::Shipped => 2,
    }
}

/// The rungs that a template runs on a point that waits this long, in words.
const fn allowed(wait: Wait) -> &'static str {
    match wait {
        Wait::Milliseconds => {
            "every request of every session passes it and waits for milliseconds, so code alone stands there"
        }
        Wait::Seconds => "it waits for seconds, so code or a script stands there",
        Wait::Minutes => "it waits for minutes",
    }
}

/// The shortest wait of the points that a template stands on, or `None` where it stands on none.
fn shortest(at: &[Point]) -> Option<Wait> {
    let waits: Vec<Wait> = at.iter().filter_map(wait_of).collect();
    [Wait::Milliseconds, Wait::Seconds, Wait::Minutes]
        .into_iter()
        .find(|wait| waits.contains(wait))
}

/// What is made of one file, with the problems found so far.
struct Making<'a, 'f> {
    file: &'a FileOf<'f>,
    problems: Vec<Problem>,
}

impl Making<'_, '_> {
    /// Keeps a problem at a path of the file.
    fn wrong(&mut self, at: &str, code: Code, message: impl Into<String>) {
        self.problems.push(self.file.problem(at, code, message));
    }

    /// Whether no list of the file is longer than [`MOST`]. It is asked before anything is held against
    /// the rest of its list, so that a long list costs one problem and no time.
    fn short(&mut self, fields: &TemplateFile) -> bool {
        let before = self.problems.len();
        let mut list = |at: &str, count: usize| {
            if count > MOST {
                self.wrong(
                    at,
                    Code::WrongValue,
                    format!("a list of a template holds {MOST} entries at the most"),
                );
            }
        };
        list("at", fields.at.0.len());
        list("takes", fields.takes.len());
        list("gives", fields.gives.len());
        list(&Places::key("when", "paths"), fields.when.paths.len());
        list("ladder", fields.ladder.len());
        for (index, rung) in fields.ladder.iter().take(MOST).enumerate() {
            if let Some(agent) = &rung.agent {
                let at = Places::key(&Places::item("ladder", index), "agent");
                let tools = agent.tools.as_ref().map_or(0, Vec::len);
                list(&Places::key(&at, "tools"), tools);
                list(&Places::key(&at, "skills"), agent.skills.len());
            }
        }
        self.problems.len() == before
    }

    /// The name of the template: the stem of the file.
    fn name(&mut self, written: Option<&TemplateName>) -> Option<TemplateName> {
        let path = self.file.path.as_str();
        let stem = path.rsplit('/').next().unwrap_or_default();
        let stem = stem.strip_suffix(".yaml").unwrap_or(stem);
        let Ok(name) = stem.parse::<TemplateName>() else {
            self.wrong(
                "",
                Code::WrongValue,
                "the name of the file without `.yaml` is the template's name, and it is no name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
            );
            return None;
        };
        if written.is_some_and(|written| *written != name) {
            self.wrong(
                "name",
                Code::NameDiffers,
                "`name` differs from the name of the file, which is the template's name: write that name, or leave `name` out",
            );
        }
        Some(name)
    }

    /// The rungs of the ladder in their order, or `None` with the problems of what does not read.
    fn ladder(&mut self, entries: &[RungEntry]) -> Option<Vec<Rung>> {
        if entries.is_empty() {
            self.wrong(
                "ladder",
                Code::WrongValue,
                "a ladder has one rung at least: `code`, `script` or `agent`",
            );
            return None;
        }
        let mut rungs = Vec::with_capacity(entries.len());
        let mut dearest = 0;
        for (index, entry) in entries.iter().enumerate() {
            let at = Places::item("ladder", index);
            let Some(rung) = self.rung(entry, &at) else {
                continue;
            };
            let dear = match rung {
                Rung::Code(_) => 0,
                Rung::Script(_) => 1,
                Rung::Agent(_) => 2,
            };
            if dearest == 2 {
                self.wrong(
                    &at,
                    Code::WrongValue,
                    "an agent is the last rung of a ladder: nothing stands after it",
                );
            } else if dear < dearest {
                self.wrong(
                    &at,
                    Code::WrongValue,
                    "a ladder is written cheapest first, code, then scripts, then an agent: code stands before a script",
                );
            }
            dearest = dearest.max(dear);
            rungs.push(rung);
        }
        (rungs.len() == entries.len()).then_some(rungs)
    }

    /// One rung, or `None` with its problems.
    fn rung(&mut self, entry: &RungEntry, at: &str) -> Option<Rung> {
        let shell_at = Places::key(at, "shell");
        if entry.shell.is_some() && entry.script.is_none() {
            self.wrong(
                &shell_at,
                Code::WrongValue,
                "`shell` names the shell of a `script`, and this rung has none",
            );
        }
        match (&entry.code, &entry.script, &entry.agent) {
            (Some(code), None, None) => self.code(code, &Places::key(at, "code")),
            (None, Some(text), None) => self
                .script(text, entry.shell, &Places::key(at, "script"))
                .map(Rung::Script),
            (None, None, Some(agent)) => self
                .agent(agent, &Places::key(at, "agent"))
                .map(Rung::Agent),
            (None, None, None) => {
                self.wrong(
                    at,
                    Code::MissingKey,
                    "a rung is one of `code`, `script` and `agent`",
                );
                None
            }
            _ => {
                self.wrong(
                    at,
                    Code::WrongValue,
                    "a rung is one of `code`, `script` and `agent`, and not two of them: write each as a rung of its own",
                );
                None
            }
        }
    }

    /// A code rung.
    fn code(&mut self, text: &str, at: &str) -> Option<Rung> {
        let name = KindName::try_from(text.to_owned()).ok();
        if name.is_none() {
            self.wrong(
                at,
                Code::WrongValue,
                "`code` names a function built into Hive, two words joined by a dot, as `plan.match`",
            );
        }
        name.map(Rung::Code)
    }

    /// What a script rung starts.
    fn script(&mut self, text: &str, shell: Option<Shell>, at: &str) -> Option<Script> {
        if let Some(shell) = shell {
            // `pwsh` reads its command from the input where the text is `-`, and that is empty.
            let none = text.trim().is_empty() || (shell == Shell::Pwsh && text.trim() == "-");
            if none || text.contains('\0') {
                self.wrong(at, Code::WrongValue, "a script has a command");
                return None;
            }
            // `cmd` ends its command at the first end of a line, and gives the exit of that one alone.
            if shell == Shell::Cmd && text.trim_end().contains(['\n', '\r']) {
                self.wrong(
                    at,
                    Code::WrongValue,
                    "`cmd` runs one line and leaves the others out: join the commands with `&&`, or write them into a file of their own",
                );
                return None;
            }
            return Some(Script::Shell {
                shell,
                text: text.to_owned(),
            });
        }
        match words::words(text) {
            Ok((program, arguments)) => Some(Script::Words { program, arguments }),
            Err(why) => {
                self.wrong(at, Code::WrongValue, why.to_string());
                None
            }
        }
    }

    /// The agent of an agent rung.
    fn agent(&mut self, entry: &AgentEntry, at: &str) -> Option<Agent> {
        let before = self.problems.len();
        let tier = entry.tier.as_deref().and_then(|text| {
            let tier = tier_of(text);
            if tier.is_none() {
                self.wrong(&Places::key(at, "tier"), Code::UnknownTier, TIERS);
            }
            tier
        });
        let tools_at = Places::key(at, "tools");
        let mut tools = Vec::new();
        for (index, text) in entry.tools.iter().flatten().enumerate() {
            let here = Places::item(&tools_at, index);
            let tool = ToolClass::try_from(text.clone())
                .map(Tool::Class)
                .or_else(|_| PlainName::try_from(text.clone()).map(Tool::Toolbelt));
            match tool {
                Ok(tool) if tools.contains(&tool) => self.wrong(
                    &here,
                    Code::DuplicateName,
                    "each tool of `tools` is written once",
                ),
                Ok(tool) => tools.push(tool),
                Err(_) => self.wrong(
                    &here,
                    Code::WrongValue,
                    "a tool is a class, read, write, execute, network, browser, delegate or connector:<name>, or the name of a tool of Hive's toolbelt",
                ),
            }
        }
        self.once(&Places::key(at, "skills"), &entry.skills);
        (self.problems.len() == before).then(|| Agent {
            role: entry.role.clone(),
            harness: entry.harness.clone(),
            tier,
            tools: entry.tools.is_some().then_some(tools),
            skills: entry.skills.clone(),
        })
    }

    /// The points: each one of the rules', each once, and each of them may run every rung.
    fn points(&mut self, name: &str, at: &[Point], ladder: &[RungEntry]) {
        for (index, point) in at.iter().enumerate() {
            // One point that is written as a text has the place of `at`, which is the nearest above.
            let here = Places::item("at", index);
            if at[..index].contains(point) {
                self.wrong(
                    &here,
                    Code::DuplicateName,
                    "each point of `at` is written once",
                );
            } else if wait_of(point).is_none() {
                let names: Vec<&str> = POINTS.iter().map(|(name, _)| *name).collect();
                self.wrong(
                    &here,
                    Code::WrongValue,
                    format!("a point is one of {}", names.join(", ")),
                );
            }
        }
        for (rung, entry) in ladder.iter().enumerate() {
            let (runs, key) = if entry.agent.is_some() {
                (Runs::Agent, "agent")
            } else if entry.script.is_some() {
                (Runs::Script, "script")
            } else {
                continue;
            };
            let refused = at.iter().enumerate().find_map(|(index, point)| {
                let wait = wait_of(point)?;
                (!wait.may_run(runs)).then_some((index, point, wait))
            });
            if let Some((index, point, wait)) = refused {
                let line = self.file.places.at(&Places::item("at", index)).line;
                let rung_at = Places::key(&Places::item("ladder", rung), key);
                self.wrong(
                    &rung_at,
                    Code::WrongValue,
                    format!(
                        "the template `{name}` runs {} here and stands on the point `{}` (line {line}): {}",
                        in_words(runs),
                        point.as_str(),
                        allowed(wait)
                    ),
                );
            }
        }
    }

    /// The condition.
    fn when(&mut self, entry: &WhenEntry) -> Option<When> {
        let mut paths = Vec::with_capacity(entry.paths.len());
        for (index, text) in entry.paths.iter().enumerate() {
            match PathGlob::new(text) {
                Some(glob) => paths.push(glob),
                None => self.wrong(
                    &Places::item(&Places::key("when", "paths"), index),
                    Code::BadPattern,
                    "a pattern of paths in a workspace: names joined by `/`, `**` alone in its name, `*` within a name, and no `:`, `\\`, control character, empty name, `.` or `..`",
                ),
            }
        }
        (paths.len() == entry.paths.len()).then(|| When {
            role: entry.role.clone(),
            kind: entry.kind.clone(),
            paths,
        })
    }

    /// A list whose names stand in it once.
    fn once<T: PartialEq>(&mut self, at: &str, names: &[T]) {
        for (index, name) in names.iter().enumerate() {
            if names[..index].contains(name) {
                self.wrong(
                    &Places::item(at, index),
                    Code::DuplicateName,
                    "each name of the list is written once",
                );
            }
        }
    }

    /// The limits, with a time where the file writes none.
    fn limits(
        &mut self,
        entry: &LimitsEntry,
        at: &[Point],
        ladder: &[RungEntry],
    ) -> Option<Limits> {
        let before = self.problems.len();
        let agent = ladder.iter().position(|rung| rung.agent.is_some());
        let budget_at = Places::key("limits", "budget_usd");
        let budget = entry
            .budget_usd
            .as_ref()
            .and_then(|amount| amount.money().ok());
        match (agent, &entry.budget_usd) {
            (Some(rung), None) => self.wrong(
                &Places::key(&Places::item("ladder", rung), "agent"),
                Code::MissingKey,
                "an agent costs money, so a template with one needs `budget_usd` in its `limits`",
            ),
            (Some(_), Some(_)) if budget.is_none_or(|budget| budget == Money::ZERO) => self.wrong(
                &budget_at,
                Code::WrongValue,
                "a budget is above 0: a template that may cost nothing has no agent",
            ),
            (None, Some(_)) => self.wrong(
                &budget_at,
                Code::WrongValue,
                "code and scripts cost no money, so a template without an agent takes no `budget_usd`",
            ),
            _ => {}
        }
        if agent.is_none() && entry.questions.is_some() {
            self.wrong(
                &Places::key("limits", "questions"),
                Code::WrongValue,
                "an agent alone asks the person, so a template without one takes no `questions`",
            );
        }
        let time = entry.timeout.as_deref();
        let time = time.and_then(|text| self.time(text, shortest(at)));
        if at.iter().any(happened) && entry.on_fail == Some(OnFail::Refuse) {
            self.wrong(
                &Places::key("limits", "on_fail"),
                Code::WrongValue,
                format!(
                    "nothing is left to refuse at {}: `needs-you` or `go-on`",
                    HAPPENED.join(", ")
                ),
            );
        }
        (self.problems.len() == before).then_some(Limits {
            budget,
            time,
            questions: entry.questions,
            on_fail: entry.on_fail,
        })
    }

    /// The time that the file writes, held to what its points can wait, or `None` with a problem.
    fn time(&mut self, text: &str, wait: Option<Wait>) -> Option<Duration> {
        let at = Places::key("limits", "timeout");
        let Some(time) = limit_of(text) else {
            self.wrong(
                &at,
                Code::WrongValue,
                "a limit is a whole number above 0 and `s`, `m` or `h`, as `90s` or `30m`",
            );
            return None;
        };
        match wait {
            Some(Wait::Milliseconds) => {
                self.wrong(
                    &at,
                    Code::WrongValue,
                    "a point of milliseconds gives its code the time that it has: leave `timeout` out",
                );
                None
            }
            Some(Wait::Seconds) if time.as_millis() > SECONDS => {
                self.wrong(
                    &at,
                    Code::WrongValue,
                    "a point of seconds waits a minute at the most: `60s` or less",
                );
                None
            }
            _ => Some(time),
        }
    }
}

#[cfg(test)]
mod tests;
