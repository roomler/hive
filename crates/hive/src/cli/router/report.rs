//! The report of `hive router report`: the sessions of `router.sessions` grouped by the rule that
//! gave their tier, by role, by project or one row each, with the measured cost, the predicted
//! cost and the predicted saving, and the caveat beside them.
//!
//! The groups and their sums are made here from the items of the route, and from nothing else:
//! whole micro-dollars added in `u128`, rounded only to be shown, half up to the cent. The rows
//! stand in the order of the text that names them, and of their keys where two texts are one, with
//! the row of the sessions that have no key last, so two runs over one answer print the same
//! bytes. A session with no decision counts in the sessions, the requests and the measured cost of
//! its row, and adds to no prediction and no saving. The saving of a row is the measured less the
//! predicted cost of the requests priced on both sides, and of nothing else. Where no request of a
//! row is priced on both sides, its predicted cost and its saving read `none`, which is no
//! prediction of nothing. Where a row compares some requests and leaves others out, its measured
//! and predicted cost stand over other requests than its saving, and the saving is marked `*`,
//! which a sentence under the table names. A saving is the difference rounded half up to the
//! cent, and below zero only where the rounded difference is. Widths are counted in the columns of
//! a terminal: a character of the wide forms of East Asia, and an emoji, takes two.
//!
//! ```text
//! rule                  sessions  measured  predicted   saving
//! clip-reviews (media)         5    $28.01      $5.60   $22.41
//! ...
//! all                         35   $228.99    $201.40   $27.59
//!
//! One decision per session, and one per worker hosted in a session, whose
//! requests count in that session at the worker's own decision. Workers decided:
//! 0.
//! Requests: 3,049. Not priced as they ran: 0. Not priced at the model decided:
//! 0. Left out of the saving: 0.
//! ...
//! ```

use std::collections::BTreeMap;
use std::io::{self, Write};

use hive_api::contract::router::{RouterDecision, RouterRefusal, RouterSessionView};
use hive_api::contract::views::ProjectView;
use hive_core::id::{ProjectId, SessionId};
use hive_core::placement::TierSource;
use hive_core::spine::AgentRole;

use super::By;

/// The caveat printed under every report: what a prediction leaves out.
pub const CAVEAT: &str = "Predicted from each session's own token counts at the prices of the \
                          model of the tier that the rules chose, with its cache as it was. A \
                          cheaper tier may need more turns, a model of another family counts \
                          tokens otherwise, and effort is not priced.";

/// The most columns of a line of the report.
pub const COLUMNS: usize = 80;

/// What gave the tier of a decision, made orderable.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RuleKey {
    /// The first rule that matched, with the project whose file declares it, `None` for the
    /// installation's own.
    Rule {
        /// The rule.
        name: String,
        /// Its project.
        project: Option<ProjectId>,
    },
    /// The ladder of a rule, with its project.
    Escalation {
        /// The rule.
        name: String,
        /// Its project.
        project: Option<ProjectId>,
    },
    /// The default tier.
    Default,
    /// The default tier of a role.
    Role(String),
    /// A template.
    Template(String),
    /// A step of a workflow.
    Workflow {
        /// The workflow.
        workflow: String,
        /// Its step.
        step: String,
    },
    /// A person.
    Person,
}

impl RuleKey {
    /// The key of a source of a tier.
    pub fn of(source: &TierSource) -> Self {
        match source {
            TierSource::Rule { rule, project } => Self::Rule {
                name: rule.as_str().to_owned(),
                project: *project,
            },
            TierSource::Escalation { rule, project } => Self::Escalation {
                name: rule.as_str().to_owned(),
                project: *project,
            },
            TierSource::Default {} => Self::Default,
            TierSource::Role { role } => Self::Role(role.as_str().to_owned()),
            TierSource::Template { template } => Self::Template(template.as_str().to_owned()),
            TierSource::Workflow { workflow, step } => Self::Workflow {
                workflow: workflow.as_str().to_owned(),
                step: step.as_str().to_owned(),
            },
            TierSource::Person { .. } => Self::Person,
        }
    }

    /// The project whose file declares the rule, where the key is a rule of a project.
    pub fn project(&self) -> Option<ProjectId> {
        match self {
            Self::Rule { project, .. } | Self::Escalation { project, .. } => *project,
            _ => None,
        }
    }

    /// The text that names it: `clip-reviews (media)`, `clip-reviews (media) escalated`,
    /// `default`.
    pub fn label(&self, tree: &Tree) -> String {
        let scoped = |name: &str, project: &Option<ProjectId>| match project {
            Some(project) => format!("{name} ({})", tree.name(*project)),
            None => name.to_owned(),
        };
        match self {
            Self::Rule { name, project } => scoped(name, project),
            Self::Escalation { name, project } => format!("{} escalated", scoped(name, project)),
            Self::Default => "default".to_owned(),
            Self::Role(role) => format!("role {role}"),
            Self::Template(template) => format!("template {template}"),
            Self::Workflow { workflow, step } => format!("workflow {workflow} {step}"),
            Self::Person => "a person".to_owned(),
        }
    }
}

/// The role of an agent, made orderable: a role of Hive, or the name that a harness reported for
/// a worker that it started.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoleKey {
    /// A role of Hive.
    Hive(String),
    /// A name that a harness reported, as it spelled it.
    Reported(String),
}

impl RoleKey {
    /// The key of a role.
    pub fn of(role: &AgentRole) -> Self {
        match role {
            AgentRole::Role { role } => Self::Hive(role.as_str().to_owned()),
            AgentRole::Reported { name } => Self::Reported(name.as_str().to_owned()),
        }
    }

    /// The text that names it: `reviewer`, or `Code Reviewer (reported)`.
    pub fn label(&self) -> String {
        match self {
            Self::Hive(role) => role.clone(),
            Self::Reported(name) => format!("{name} (reported)"),
        }
    }
}

/// The key of a row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    /// What gave the tier, `None` for the sessions with no decision.
    Rule(Option<RuleKey>),
    /// The role, `None` for an agent that nothing gave a role.
    Role(Option<RoleKey>),
    /// The project of the run.
    Project(ProjectId),
    /// One session.
    Session(SessionId),
}

impl Key {
    /// The key of a session's row.
    pub fn of(view: &RouterSessionView, by: By) -> Self {
        match by {
            By::Rule => Self::Rule(match &view.decision {
                RouterDecision::Decided { decided, .. } => {
                    Some(RuleKey::of(&decided.placement.reason.tier))
                }
                _ => None,
            }),
            By::Role => Self::Role(view.role.as_ref().map(RoleKey::of)),
            By::Project => Self::Project(view.project),
            By::Session => Self::Session(view.session),
        }
    }

    /// Whether it is the key of the sessions that have none, whose row stands last.
    pub fn is_none(&self) -> bool {
        matches!(self, Self::Rule(None) | Self::Role(None))
    }

    /// The text that names its row.
    pub fn label(&self, tree: &Tree) -> String {
        match self {
            Self::Rule(Some(rule)) => rule.label(tree),
            Self::Rule(None) => "no decision".to_owned(),
            Self::Role(Some(role)) => role.label(),
            Self::Role(None) => "no role".to_owned(),
            Self::Project(project) => tree.name(*project),
            Self::Session(session) => session.to_string(),
        }
    }
}

/// The sums of a row, or of the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    /// Sessions.
    pub sessions: u64,
    /// Sessions that the router decided.
    pub decided: u64,
    /// Sessions that the router has not decided.
    pub undecided: u64,
    /// Sessions that the router refused.
    pub refused: u64,
    /// Sessions whose launch would wait, since nobody knows which rules hold for them.
    pub waiting: u64,
    /// Sessions whose decision is of a kind that a later revision of the API adds: neither decided
    /// nor undecided.
    pub later: u64,
    /// Sessions with a prediction.
    pub predictions: u64,
    /// Decided sessions without a prediction, since the server does not hold their requests one
    /// by one.
    pub unpredicted: u64,
    /// Requests.
    pub requests: u64,
    /// The measured cost of the requests whose cost is known, in micro-dollars.
    pub measured: u128,
    /// Requests whose measured cost is unknown.
    pub measured_unpriced: u64,
    /// The cost at the decided model of the requests whose cost there is known.
    pub predicted: u128,
    /// Requests of predicted sessions whose cost at the decided model is unknown.
    pub predicted_unpriced: u64,
    /// Requests priced on both sides.
    pub compared: u64,
    /// Their measured cost.
    pub compared_measured: u128,
    /// Their cost at the decided model.
    pub compared_predicted: u128,
    /// Requests that another model answered than the one they asked for.
    pub drifted: u64,
    /// Requests not judged for drift, those of a session whose drift the server does not know
    /// among them.
    pub unjudged: u64,
    /// Sessions whose rule is of a project off the run's line of the tree (B04's note on #19).
    pub off_line: u64,
    /// Workers hosted in the sessions that the router decided, each once: their requests count in
    /// the sessions that host them, priced at their own decisions.
    pub workers: u64,
}

impl Sums {
    /// Adds one session, and whether its rule is off its run's line of the tree.
    pub fn add(&mut self, view: &RouterSessionView, off_line: bool) {
        let requests = view.requests.get();
        self.sessions = self.sessions.saturating_add(1);
        match &view.decision {
            RouterDecision::Decided { .. } => self.decided = self.decided.saturating_add(1),
            RouterDecision::Undecided => self.undecided = self.undecided.saturating_add(1),
            RouterDecision::Refused {
                why: RouterRefusal::Waits { .. },
            } => self.waiting = self.waiting.saturating_add(1),
            RouterDecision::Refused { .. } => self.refused = self.refused.saturating_add(1),
            RouterDecision::Other => self.later = self.later.saturating_add(1),
        }
        self.requests = self.requests.saturating_add(requests);
        self.measured = self
            .measured
            .saturating_add(u128::from(view.measured.money.micros()));
        self.measured_unpriced = self
            .measured_unpriced
            .saturating_add(view.measured.unpriced.get());
        match &view.prediction {
            Some(prediction) => {
                self.predictions = self.predictions.saturating_add(1);
                self.predicted = self
                    .predicted
                    .saturating_add(u128::from(prediction.cost.money.micros()));
                self.predicted_unpriced = self
                    .predicted_unpriced
                    .saturating_add(prediction.cost.unpriced.get());
                self.compared = self
                    .compared
                    .saturating_add(prediction.compared.requests.get());
                self.compared_measured = self
                    .compared_measured
                    .saturating_add(u128::from(prediction.compared.measured.micros()));
                self.compared_predicted = self
                    .compared_predicted
                    .saturating_add(u128::from(prediction.compared.predicted.micros()));
            }
            None if matches!(view.decision, RouterDecision::Decided { .. }) => {
                self.unpredicted = self.unpredicted.saturating_add(1);
            }
            None => {}
        }
        match &view.drift {
            Some(drift) => {
                self.drifted = self.drifted.saturating_add(drift.drifted.get());
                self.unjudged = self.unjudged.saturating_add(drift.unjudged.get());
            }
            None => self.unjudged = self.unjudged.saturating_add(requests),
        }
        if off_line {
            self.off_line = self.off_line.saturating_add(1);
        }
        self.workers = self
            .workers
            .saturating_add(u64::try_from(view.workers.len()).unwrap_or(u64::MAX));
    }

    /// The requests that the saving leaves out: those not priced on both sides.
    pub fn left_out(&self) -> u64 {
        self.requests.saturating_sub(self.compared)
    }
}

/// The project tree as `projects.list` gives it: each project's path and parent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    /// Each project by id: the names from the root down to it, joined by `/`, and its parent.
    pub projects: BTreeMap<ProjectId, (String, Option<ProjectId>)>,
}

impl Tree {
    /// The tree of the items of `projects.list`.
    pub fn of(views: &[ProjectView]) -> Self {
        Self {
            projects: views
                .iter()
                .map(|view| (view.project.id, (view.path.clone(), view.project.parent)))
                .collect(),
        }
    }

    /// Whether `of` is the project `run` or one of its ancestors. A project that the tree does not
    /// know has no ancestor, and a parent that leads round in a ring ends the walk.
    pub fn on_line(&self, of: ProjectId, run: ProjectId) -> bool {
        let mut at = Some(run);
        for _ in 0..=self.projects.len() {
            match at {
                Some(project) if project == of => return true,
                Some(project) => at = self.projects.get(&project).and_then(|(_, up)| *up),
                None => return false,
            }
        }
        false
    }

    /// The path of a project, or its id where the tree does not know it.
    pub fn name(&self, project: ProjectId) -> String {
        self.projects
            .get(&project)
            .map_or_else(|| project.to_string(), |(path, _)| path.clone())
    }
}

/// The rule that gave a session's tier, where it is of a project off its run's line of the tree:
/// a fault that the report names. A rule of the installation's own is on every line.
pub fn off_line(view: &RouterSessionView, tree: &Tree) -> Option<RuleKey> {
    let RouterDecision::Decided { decided, .. } = &view.decision else {
        return None;
    };
    let rule = RuleKey::of(&decided.placement.reason.tier);
    let project = rule.project()?;
    (!tree.on_line(project, view.project)).then_some(rule)
}

/// A report: its rows in their order, its total, and the rules off the line of the tree with the
/// sessions whose tier each gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// What the rows are.
    pub by: By,
    /// The rows.
    pub rows: Vec<(Key, Sums)>,
    /// The sum of every session.
    pub total: Sums,
    /// The rules of a project off the run's line of the tree, in their order, each with its
    /// sessions.
    pub off_line: Vec<(RuleKey, u64)>,
    /// Why launches would wait, in words, each with its sessions.
    pub waits: BTreeMap<String, u64>,
}

/// The rows of a report and its total.
pub fn group(views: &[RouterSessionView], by: By, tree: &Tree) -> Report {
    let mut rows: BTreeMap<Key, Sums> = BTreeMap::new();
    let mut total = Sums::default();
    let mut off: BTreeMap<RuleKey, u64> = BTreeMap::new();
    let mut waits: BTreeMap<String, u64> = BTreeMap::new();
    for view in views {
        if let RouterDecision::Refused {
            why: RouterRefusal::Waits { said, .. },
        } = &view.decision
        {
            let sessions = waits.entry(said.clone()).or_default();
            *sessions = sessions.saturating_add(1);
        }
        let rule = off_line(view, tree);
        let is_off = rule.is_some();
        if let Some(rule) = rule {
            let sessions = off.entry(rule).or_default();
            *sessions = sessions.saturating_add(1);
        }
        rows.entry(Key::of(view, by)).or_default().add(view, is_off);
        total.add(view, is_off);
    }
    let mut rows: Vec<(Key, Sums)> = rows.into_iter().collect();
    rows.sort_by_cached_key(|(key, _)| (key.is_none(), key.label(tree), key.clone()));
    let mut off_line: Vec<(RuleKey, u64)> = off.into_iter().collect();
    off_line.sort_by_cached_key(|(rule, _)| (rule.label(tree), rule.clone()));
    Report {
        by,
        rows,
        total,
        off_line,
        waits,
    }
}

/// The word of the first column.
fn heading(by: By) -> &'static str {
    match by {
        By::Rule => "rule",
        By::Role => "role",
        By::Project => "project",
        By::Session => "session",
    }
}

/// The mark of a saving that stands over fewer requests than its row.
const MARK: &str = "*";

/// The cells of the figures of a row: the prediction and the saving are `none` where no request
/// of the row is priced on both sides, which is no prediction of nothing, and the saving is marked
/// with [`MARK`] where the row leaves some of its requests out of it.
fn figures(sums: &Sums) -> [String; 4] {
    let (predicted, saved) = if sums.compared == 0 {
        ("none".to_owned(), "none".to_owned())
    } else if marked(sums) {
        (dollars(sums.predicted), format!("{}{MARK}", saving(sums)))
    } else {
        (dollars(sums.predicted), saving(sums))
    };
    [
        thousands(u128::from(sums.sessions)),
        dollars(sums.measured),
        predicted,
        saved,
    ]
}

/// Whether a row compares some of its requests and leaves others out of its saving, so that its
/// measured and predicted cost stand over other requests than its saving.
fn marked(sums: &Sums) -> bool {
    sums.compared > 0 && sums.left_out() > 0
}

/// The columns that a terminal gives a character: two for the wide forms of East Asia and for an
/// emoji, by a fixed table of their blocks, and one for every other.
fn char_columns(c: char) -> usize {
    match u32::from(c) {
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xA000..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

/// The columns that a terminal gives a text.
pub fn columns(text: &str) -> usize {
    text.chars().map(char_columns).sum()
}

/// The longest start of a text that takes at most `width` columns, and the rest of it.
fn split_at_columns(text: &str, width: usize) -> (&str, &str) {
    let mut taken = 0;
    for (at, c) in text.char_indices() {
        taken += char_columns(c);
        if taken > width {
            return text.split_at(at);
        }
    }
    (text, "")
}

/// A label cut to `width` columns, its end marked with `...` where it was cut.
fn cut(label: &str, width: usize) -> String {
    if columns(label) <= width {
        return label.to_owned();
    }
    let (kept, _) = split_at_columns(label, width.saturating_sub(3));
    format!("{kept}...")
}

/// A label cut to `width` columns and filled with spaces to them.
fn padded(label: &str, width: usize) -> String {
    let label = cut(label, width);
    let fill = width.saturating_sub(columns(&label));
    format!("{label}{}", " ".repeat(fill))
}

/// Writes the report as text: the heading, one line for each row and one for the total in
/// [`COLUMNS`] columns, then the counts of what was not decided, not priced, not judged or off the
/// line, and [`CAVEAT`], each wrapped at [`COLUMNS`].
pub fn render(report: &Report, tree: &Tree, output: &mut dyn Write) -> io::Result<()> {
    const HEADINGS: [&str; 4] = ["sessions", "measured", "predicted", "saving"];
    let mut lines: Vec<(String, [String; 4])> = report
        .rows
        .iter()
        .map(|(key, sums)| (key.label(tree), figures(sums)))
        .collect();
    lines.push(("all".to_owned(), figures(&report.total)));
    let mut widths = HEADINGS.map(str::len);
    for (_, cells) in &lines {
        for (width, cell) in widths.iter_mut().zip(cells) {
            *width = (*width).max(cell.len());
        }
    }
    let figures_width: usize = widths.iter().map(|width| width + 2).sum();
    let first = heading(report.by);
    let longest = lines
        .iter()
        .map(|(label, _)| columns(label))
        .max()
        .unwrap_or(0)
        .max(first.len());
    let label_width = longest
        .min(COLUMNS.saturating_sub(figures_width))
        .max(first.len());
    let line = |label: &str, cells: &[String]| {
        let mut text = padded(label, label_width);
        for (cell, width) in cells.iter().zip(widths) {
            text.push_str(&format!("  {cell:>width$}"));
        }
        text
    };
    let headings = HEADINGS.map(str::to_owned);
    writeln!(output, "{}", line(first, &headings))?;
    for (label, cells) in &lines {
        writeln!(output, "{}", line(label, cells))?;
    }
    writeln!(output)?;
    for paragraph in counts(report, tree) {
        for wrapped in wrap(&paragraph, COLUMNS) {
            writeln!(output, "{wrapped}")?;
        }
    }
    writeln!(output)?;
    for wrapped in wrap(CAVEAT, COLUMNS) {
        writeln!(output, "{wrapped}")?;
    }
    Ok(())
}

/// The sentences under the rows: what was not decided, not priced, not judged or off the line.
fn counts(report: &Report, tree: &Tree) -> Vec<String> {
    let total = &report.total;
    let mut sentences = Vec::new();
    if total.undecided > 0 || total.refused > 0 || total.waiting > 0 || total.later > 0 {
        let mut kinds = vec![
            format!("{} undecided", thousands(u128::from(total.undecided))),
            format!(
                "{} refused by the router",
                thousands(u128::from(total.refused))
            ),
        ];
        if total.waiting > 0 {
            kinds.push(format!(
                "{} that would wait",
                thousands(u128::from(total.waiting))
            ));
        }
        if total.later > 0 {
            kinds.push(format!(
                "{} of a kind that this build does not know",
                thousands(u128::from(total.later))
            ));
        }
        sentences.push(format!(
            "Sessions without a decision: {}. They count in the measured cost alone.",
            kinds.join(", ")
        ));
    }
    for (said, sessions) in &report.waits {
        sentences.push(format!(
            "Hive took no decision, since {said}. Once the router enforces, a launch waits while that stands. Sessions: {}.",
            thousands(u128::from(*sessions))
        ));
    }
    if total.unpredicted > 0 {
        sentences.push(format!(
            "Decided sessions without a prediction, since the daemon does not hold their requests one by one: {}.",
            thousands(u128::from(total.unpredicted))
        ));
    }
    sentences.push(format!(
        "One decision per session, and one per worker hosted in a session, whose requests count in that session at the worker's own decision. Workers decided: {}.",
        thousands(u128::from(total.workers)),
    ));
    sentences.push(format!(
        "Requests: {}. Not priced as they ran: {}. Not priced at the model decided: {}. Left out of the saving: {}.",
        thousands(u128::from(total.requests)),
        thousands(u128::from(total.measured_unpriced)),
        thousands(u128::from(total.predicted_unpriced)),
        thousands(u128::from(total.left_out())),
    ));
    if marked(total) {
        sentences.push(format!(
            "A saving marked {MARK} is over the requests of its row priced on both sides alone, which its measured and predicted cost are not."
        ));
    }
    sentences.push(format!(
        "Requests answered by another model than they asked for: {}. Not judged: {}.",
        thousands(u128::from(total.drifted)),
        thousands(u128::from(total.unjudged)),
    ));
    if !report.off_line.is_empty() {
        let named: Vec<String> = report
            .off_line
            .iter()
            .map(|(rule, sessions)| {
                format!("{}: {}", rule.label(tree), thousands(u128::from(*sessions)))
            })
            .collect();
        sentences.push(format!(
            "Rules of a project that is neither the run's nor above it in the tree, a fault, with the sessions whose tier each gave: {}.",
            named.join(", ")
        ));
    }
    sentences
}

/// A text broken into lines of at most `width` columns at its spaces. A word longer than a line
/// is broken where the line ends, and goes on at the start of the next.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        let mut rest = word;
        while !rest.is_empty() {
            if !line.is_empty() && columns(&line) + 1 + columns(rest) > width {
                lines.push(std::mem::take(&mut line));
            }
            let (piece, after) = if line.is_empty() && columns(rest) > width {
                match split_at_columns(rest, width) {
                    ("", _) => rest.split_at(rest.chars().next().map_or(0, char::len_utf8)),
                    split => split,
                }
            } else {
                (rest, "")
            };
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(piece);
            rest = after;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// A whole number with a comma between each three digits: `3,049`.
pub fn thousands(n: u128) -> String {
    let digits = n.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// Money in micro-dollars as dollars and cents, half up: `$22.41`, `$1,204.50`.
pub fn dollars(micros: u128) -> String {
    let cents = micros.saturating_add(5_000) / 10_000;
    format!("${}.{:02}", thousands(cents / 100), cents % 100)
}

/// The saving of a row: the measured less the predicted cost of the requests compared, rounded
/// half up to the cent, as `$22.41`, or `-$3.10` where the rules would have cost more. The minus
/// stands where the rounded difference is below zero alone, so a difference of less than half a
/// cent either way is `$0.00`.
pub fn saving(sums: &Sums) -> String {
    let whole = |micros: u128| i128::try_from(micros).unwrap_or(i128::MAX);
    let difference = whole(sums.compared_measured).saturating_sub(whole(sums.compared_predicted));
    let cents = difference.saturating_add(5_000).div_euclid(10_000);
    let shown = format!(
        "${}.{:02}",
        thousands(cents.unsigned_abs() / 100),
        cents.unsigned_abs() % 100
    );
    if cents < 0 {
        format!("-{shown}")
    } else {
        shown
    }
}

#[cfg(test)]
mod tests {
    use hive_api::contract::router::WorkerDecision;
    use serde_json::{Value, json};

    use super::*;

    fn id(n: u16) -> String {
        format!("019af463-8f9b-7{n:03x}-8203-040506070809")
    }

    fn project(n: u16) -> ProjectId {
        id(n).parse().expect("an id of the test reads")
    }

    /// The tree of the tests: `media`, `media/shorts` under it, and `other` beside it.
    fn tree() -> Tree {
        Tree {
            projects: [
                (project(1), ("media".to_owned(), None)),
                (project(2), ("media/shorts".to_owned(), Some(project(1)))),
                (project(3), ("other".to_owned(), None)),
            ]
            .into_iter()
            .collect(),
        }
    }

    /// The tier source of a rule, of a project or of the installation's own.
    fn rule(name: &str, of: Option<u16>) -> Value {
        json!({ "kind": "rule", "rule": name, "project": of.map(id) })
    }

    /// A decision at the level `shadow` whose tier the source gave.
    fn decided(tier: Value) -> Value {
        json!({
            "kind": "decided",
            "event": id(900),
            "decided": {
                "level": "shadow",
                "placement": {
                    "harness": "claude-code",
                    "node": id(901),
                    "workspace": id(902),
                    "tier": "fast",
                    "model": "model-fast-1",
                    "effort": null,
                    "account": null,
                    "reason": {
                        "harness": null,
                        "tier": tier,
                        "downgraded_from": null,
                        "account": null,
                        "node": null,
                        "workspace": null
                    }
                }
            }
        })
    }

    /// A session of the tests, as the route gives it.
    #[derive(Clone)]
    struct Made {
        session: u16,
        project: u16,
        role: Value,
        decision: Value,
        requests: u64,
        measured: Value,
        prediction: Value,
        drift: Value,
    }

    impl Made {
        /// An undecided session of the project `media` with no role: ten requests that cost a
        /// dollar, each judged the same model.
        fn new(session: u16) -> Self {
            Self {
                session,
                project: 1,
                role: Value::Null,
                decision: json!({ "kind": "undecided" }),
                requests: 10,
                measured: json!({ "money": 1_000_000, "unpriced": 0 }),
                prediction: Value::Null,
                drift: json!({ "same": 10, "drifted": 0, "unjudged": 0 }),
            }
        }

        fn of(mut self, project: u16) -> Self {
            self.project = project;
            self
        }

        fn role(mut self, role: &str) -> Self {
            self.role = json!({ "kind": "role", "role": role });
            self
        }

        /// Its requests, all of them judged the same model.
        fn requests(mut self, requests: u64) -> Self {
            self.requests = requests;
            self.drift = json!({ "same": requests, "drifted": 0, "unjudged": 0 });
            self
        }

        /// Decided by `tier`, every request priced on both sides: what it cost as it ran, and at
        /// the model decided.
        fn decided(mut self, tier: Value, measured: u64, predicted: u64) -> Self {
            self.decision = decided(tier);
            self.measured = json!({ "money": measured, "unpriced": 0 });
            self.prediction = json!({
                "cost": { "money": predicted, "unpriced": 0 },
                "compared": { "requests": self.requests, "measured": measured, "predicted": predicted }
            });
            self
        }

        fn view(&self) -> RouterSessionView {
            serde_json::from_value(json!({
                "session": id(self.session),
                "agent": id(self.session + 100),
                "run": id(200),
                "project": id(self.project),
                "role": self.role,
                "started_at": "2030-01-07T10:00:00.000Z",
                "decision": self.decision,
                "requests": self.requests,
                "measured": self.measured,
                "prediction": self.prediction,
                "drift": self.drift
            }))
            .expect("a view of the test reads as the route gives it")
        }
    }

    /// Four sessions: two reviewers of `media/shorts` that the rule `clip-reviews` of `media`
    /// moves to a model that costs a fifth, a coordinator that the default leaves as it was, and
    /// an undecided session with no role.
    fn four() -> Vec<RouterSessionView> {
        vec![
            Made::new(11)
                .of(2)
                .role("reviewer")
                .decided(rule("clip-reviews", Some(1)), 4_000_000, 800_000)
                .view(),
            Made::new(12)
                .of(2)
                .role("reviewer")
                .requests(5)
                .decided(rule("clip-reviews", Some(1)), 2_000_000, 400_000)
                .view(),
            Made::new(13)
                .role("coordinator")
                .requests(20)
                .decided(json!({ "kind": "default" }), 3_000_000, 3_000_000)
                .view(),
            Made::new(14).requests(2).view(),
        ]
    }

    fn text(report: &Report, tree: &Tree) -> String {
        let mut output = Vec::new();
        render(report, tree, &mut output).expect("a report is written to memory");
        String::from_utf8(output).expect("a report is text")
    }

    /// A line of the table as the tests expect it: the label in 20 columns, then the four
    /// figures, right-aligned in 8, 8, 9 and 6 columns two apart.
    fn line(label: &str, cells: [&str; 4]) -> String {
        format!(
            "{label:<20}  {:>8}  {:>8}  {:>9}  {:>6}",
            cells[0], cells[1], cells[2], cells[3]
        )
    }

    /// The three parts of a report's text: the table, the counts and the caveat, each with its
    /// lines joined by a space where they were wrapped.
    fn parts(text: &str) -> (String, String, String) {
        let parts: Vec<&str> = text.trim_end().split("\n\n").collect();
        let [table, counts, caveat] = parts[..] else {
            panic!("a report is a table, the counts and the caveat, each apart: {text}");
        };
        (
            table.to_owned(),
            counts.replace('\n', " "),
            caveat.replace('\n', " "),
        )
    }

    #[test]
    fn report_groups_by_rule_role_project_session() {
        let tree = tree();
        let report = group(&four(), By::Rule, &tree);
        let (table, counts, caveat) = parts(&text(&report, &tree));
        assert_eq!(
            table,
            [
                line("rule", ["sessions", "measured", "predicted", "saving"]),
                line("clip-reviews (media)", ["2", "$6.00", "$1.20", "$4.80"]),
                line("default", ["1", "$3.00", "$3.00", "$0.00"]),
                line("no decision", ["1", "$1.00", "none", "none"]),
                line("all", ["4", "$10.00", "$4.20", "$4.80*"]),
            ]
            .join("\n"),
            "a row for each rule with its project, the default, and the sessions with no decision last; the total's saving leaves out the requests of the undecided session, which its measured cost holds, and is marked"
        );
        assert_eq!(
            counts,
            "Sessions without a decision: 1 undecided, 0 refused by the router. They count in the measured cost alone. \
             One decision per session, and one per worker hosted in a session, whose requests count in that session at the worker's own decision. Workers decided: 0. \
             Requests: 37. Not priced as they ran: 0. Not priced at the model decided: 0. Left out of the saving: 2. \
             A saving marked * is over the requests of its row priced on both sides alone, which its measured and predicted cost are not. \
             Requests answered by another model than they asked for: 0. Not judged: 0."
        );
        assert_eq!(caveat, CAVEAT, "the caveat stands under every report");
        let labels = |by: By| -> Vec<String> {
            group(&four(), by, &tree)
                .rows
                .iter()
                .map(|(key, _)| key.label(&tree))
                .collect()
        };
        assert_eq!(labels(By::Role), ["coordinator", "reviewer", "no role"]);
        assert_eq!(labels(By::Project), ["media", "media/shorts"]);
        assert_eq!(
            labels(By::Session),
            [id(11), id(12), id(13), id(14)],
            "one row a session, in the order of their ids"
        );
        for by in [By::Rule, By::Role, By::Project, By::Session] {
            let report = group(&four(), by, &tree);
            let mut added = Sums::default();
            for (_, sums) in &report.rows {
                added.sessions += sums.sessions;
                added.requests += sums.requests;
                added.measured += sums.measured;
                added.predicted += sums.predicted;
                added.compared_measured += sums.compared_measured;
                added.compared_predicted += sums.compared_predicted;
            }
            assert_eq!(
                (
                    added.sessions,
                    added.requests,
                    added.measured,
                    added.predicted,
                    added.compared_measured,
                    added.compared_predicted
                ),
                (
                    report.total.sessions,
                    report.total.requests,
                    report.total.measured,
                    report.total.predicted,
                    report.total.compared_measured,
                    report.total.compared_predicted
                ),
                "the rows by {by:?} add up to the total"
            );
        }
    }

    #[test]
    fn two_answers_in_another_order_print_the_same_bytes() {
        let tree = tree();
        for by in [By::Rule, By::Role, By::Project, By::Session] {
            let mut reversed = four();
            reversed.reverse();
            assert_eq!(
                text(&group(&four(), by, &tree), &tree),
                text(&group(&reversed, by, &tree), &tree),
                "the report by {by:?} depends on the sessions and not on their order"
            );
        }
    }

    #[test]
    fn report_fits_80_columns() {
        let tree = Tree {
            projects: [(
                project(1),
                (
                    "clients/a-client-whose-name-is-long/a-project-whose-name-is-longer".to_owned(),
                    None,
                ),
            )]
            .into_iter()
            .collect(),
        };
        let long = "a-rule-whose-name-runs-on-and-on-past-what-one-column-of-a-line";
        let views = vec![
            Made::new(11)
                .role(long)
                .decided(rule(long, Some(1)), 123_456_789_012_345, 98_765_432_109_876)
                .view(),
            Made::new(12)
                .decided(rule("texts", None), 5_000, 1_000)
                .view(),
            Made::new(13).view(),
        ];
        for by in [By::Rule, By::Role, By::Project, By::Session] {
            let text = text(&group(&views, by, &tree), &tree);
            for line in text.lines() {
                assert!(
                    line.chars().count() <= COLUMNS,
                    "the line {line:?} of the report by {by:?} is wider than {COLUMNS} columns"
                );
                assert_eq!(
                    line.trim_end(),
                    line,
                    "the line {line:?} ends with no space"
                );
            }
            if by != By::Session {
                assert!(
                    text.lines().nth(1).is_some_and(|line| line.contains("...")),
                    "a label too long for its column is cut, and its end marked: {text}"
                );
            }
        }
        assert!(
            text(&group(&views, By::Rule, &tree), &tree).contains("$123,456,789.01"),
            "a sum is shown whole, with a comma between each three digits"
        );
    }

    #[test]
    fn a_negative_saving_prints_a_minus() {
        let tree = tree();
        let views = vec![
            Made::new(11)
                .decided(rule("deeper", None), 1_000_000, 3_100_000)
                .view(),
        ];
        let report = group(&views, By::Rule, &tree);
        assert_eq!(saving(&report.total), "-$2.10");
        let (table, _, _) = parts(&text(&report, &tree));
        assert!(
            table
                .lines()
                .all(|line| line.ends_with("-$2.10") || line.ends_with("saving")),
            "the rule and the total would have cost $2.10 more: {table}"
        );
        assert_eq!(
            saving(&Sums {
                compared_measured: 1_000_000,
                compared_predicted: 1_000_000,
                ..Sums::default()
            }),
            "$0.00",
            "no saving is no minus"
        );
    }

    #[test]
    fn unpriced_and_undecided_are_counted_under_the_total() {
        let tree = tree();
        let mut priced_in_part = Made::new(11).decided(json!({ "kind": "default" }), 0, 0);
        priced_in_part.measured = json!({ "money": 2_000_000, "unpriced": 1 });
        priced_in_part.prediction = json!({
            "cost": { "money": 500_000, "unpriced": 2 },
            "compared": { "requests": 7, "measured": 1_500_000, "predicted": 400_000 }
        });
        priced_in_part.drift = json!({ "same": 7, "drifted": 1, "unjudged": 2 });
        let mut undecided = Made::new(12).requests(3);
        undecided.drift = Value::Null;
        let mut refused = Made::new(13).requests(4);
        refused.decision = json!({ "kind": "refused", "why": { "kind": "no_dial", "tier": "deep", "harness": "codex" } });
        let mut waits = Made::new(16).requests(2);
        waits.decision = json!({ "kind": "refused", "why": { "kind": "waits", "file": "router.toml", "said": "the router file router.toml never loaded" } });
        let mut later = Made::new(14).requests(1);
        later.decision = json!({ "kind": "held", "until": "2030-01-08T00:00:00.000Z" });
        let mut unpredicted = Made::new(15).requests(5);
        unpredicted.decision = decided(rule("texts", None));
        unpredicted.drift = Value::Null;
        let views: Vec<RouterSessionView> = [
            priced_in_part,
            undecided,
            refused,
            waits,
            later,
            unpredicted,
        ]
        .iter()
        .map(Made::view)
        .collect();
        let report = group(&views, By::Rule, &tree);
        assert_eq!(
            report.total,
            Sums {
                sessions: 6,
                decided: 2,
                undecided: 1,
                refused: 1,
                waiting: 1,
                later: 1,
                predictions: 1,
                unpredicted: 1,
                requests: 25,
                measured: 7_000_000,
                measured_unpriced: 1,
                predicted: 500_000,
                predicted_unpriced: 2,
                compared: 7,
                compared_measured: 1_500_000,
                compared_predicted: 400_000,
                drifted: 1,
                unjudged: 10,
                off_line: 0,
                workers: 0,
            },
            "an unknown cost is counted apart and never as nothing, a session without a decision adds to no prediction, and the requests of a session whose drift is unknown are not judged"
        );
        let (_, counts, _) = parts(&text(&report, &tree));
        assert_eq!(
            counts,
            "Sessions without a decision: 1 undecided, 1 refused by the router, 1 that would wait, 1 of a kind that this build does not know. They count in the measured cost alone. \
             Hive took no decision, since the router file router.toml never loaded. Once the router enforces, a launch waits while that stands. Sessions: 1. \
             Decided sessions without a prediction, since the daemon does not hold their requests one by one: 1. \
             One decision per session, and one per worker hosted in a session, whose requests count in that session at the worker's own decision. Workers decided: 0. \
             Requests: 25. Not priced as they ran: 1. Not priced at the model decided: 2. Left out of the saving: 18. \
             A saving marked * is over the requests of its row priced on both sides alone, which its measured and predicted cost are not. \
             Requests answered by another model than they asked for: 1. Not judged: 10."
        );
        assert_eq!(
            saving(&report.total),
            "$1.10",
            "the saving is over the requests priced on both sides alone"
        );
    }

    #[test]
    fn off_line_rules_are_named() {
        let tree = tree();
        let escalated = json!({ "kind": "escalation", "rule": "texts", "project": id(1) });
        let views = vec![
            // A rule of `media/shorts` for a run of `other`: off the line.
            Made::new(11)
                .of(3)
                .decided(rule("clip-reviews", Some(2)), 1_000_000, 200_000)
                .view(),
            // A rule of `media`, above the run's `media/shorts`: on it.
            Made::new(12)
                .of(2)
                .decided(rule("clip-reviews", Some(1)), 1_000_000, 200_000)
                .view(),
            // A rule of the installation's own, and a rule of the run's own project, which the
            // tree does not know: on it.
            Made::new(13)
                .decided(rule("net", None), 1_000_000, 1_000_000)
                .view(),
            Made::new(14)
                .of(9)
                .decided(rule("local", Some(9)), 1_000_000, 1_000_000)
                .view(),
            // The ladder of a rule of `media` for a run of `other`: off the line.
            Made::new(15)
                .of(3)
                .decided(escalated, 1_000_000, 1_000_000)
                .view(),
        ];
        let named: Vec<Option<String>> = views
            .iter()
            .map(|view| off_line(view, &tree).map(|rule| rule.label(&tree)))
            .collect();
        assert_eq!(
            named,
            [
                Some("clip-reviews (media/shorts)".to_owned()),
                None,
                None,
                None,
                Some("texts (media) escalated".to_owned()),
            ]
        );
        let report = group(&views, By::Project, &tree);
        assert_eq!(report.total.off_line, 2);
        let (_, counts, _) = parts(&text(&report, &tree));
        assert!(
            counts.ends_with(
                "Rules of a project that is neither the run's nor above it in the tree, a fault, with the sessions whose tier each gave: clip-reviews (media/shorts): 1, texts (media) escalated: 1."
            ),
            "the report names each rule off the line: {counts}"
        );
    }

    #[test]
    fn a_tree_whose_parents_lead_round_ends_its_walk() {
        let ring = Tree {
            projects: [
                (project(1), ("a".to_owned(), Some(project(2)))),
                (project(2), ("b".to_owned(), Some(project(1)))),
            ]
            .into_iter()
            .collect(),
        };
        assert!(ring.on_line(project(2), project(1)));
        assert!(!ring.on_line(project(3), project(1)));
        assert_eq!(
            ring.name(project(3)),
            id(3),
            "a project that the tree does not know is named by its id"
        );
    }

    #[test]
    fn money_is_shown_half_up_to_the_cent() {
        assert_eq!(dollars(0), "$0.00");
        assert_eq!(dollars(4_999), "$0.00");
        assert_eq!(dollars(5_000), "$0.01");
        assert_eq!(dollars(22_414_999), "$22.41");
        assert_eq!(dollars(22_415_000), "$22.42");
        assert_eq!(dollars(1_234_567_890_000), "$1,234,567.89");
        assert_eq!(thousands(3_049), "3,049");
        assert_eq!(thousands(100), "100");
        assert_eq!(thousands(1_000_000), "1,000,000");
        assert_eq!(
            wrap("one two three", 7),
            ["one two", "three"],
            "a line breaks at a space"
        );
    }

    /// A session decided to a model that the table does not price has a prediction that compares
    /// no request: its row shows no predicted cost and no saving, and never a prediction of
    /// nothing. In a row with a priced session, the measured cost holds requests that the saving
    /// leaves out, and the saving is marked, with a sentence under the table that says why.
    #[test]
    fn an_unpriced_decided_model_shows_no_prediction_and_a_mixed_row_is_marked() {
        let tree = tree();
        let mut unpriced = Made::new(11).decided(rule("mechanical", None), 0, 0);
        unpriced.measured = json!({ "money": 50_000_000, "unpriced": 0 });
        unpriced.prediction = json!({
            "cost": { "money": 0, "unpriced": 10 },
            "compared": { "requests": 0, "measured": 0, "predicted": 0 }
        });
        let row = |views: &[RouterSessionView]| {
            let shown = text(&group(views, By::Rule, &tree), &tree);
            let row = shown
                .lines()
                .find(|line| line.starts_with("mechanical"))
                .expect("the row of the rule")
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            (row, parts(&shown).1)
        };
        let (alone, counts) = row(&[unpriced.view()]);
        assert_eq!(alone, ["mechanical", "1", "$50.00", "none", "none"]);
        assert!(!counts.contains("marked"), "{counts}");
        let priced = Made::new(12).decided(rule("mechanical", None), 10_000_000, 2_000_000);
        let (both, counts) = row(&[unpriced.view(), priced.view()]);
        assert_eq!(
            both,
            ["mechanical", "2", "$60.00", "$2.00", "$8.00*"],
            "the saving of the ten requests compared, marked beside a measured cost of twenty"
        );
        assert!(
            counts.contains(
                "A saving marked * is over the requests of its row priced on both sides alone"
            ),
            "{counts}"
        );
    }

    /// A saving is the difference rounded half up to the cent, and shows a minus only where the
    /// rounded difference is below zero.
    #[test]
    fn a_saving_below_zero_under_half_a_cent_prints_no_minus() {
        let shown = |measured: u128, predicted: u128| {
            saving(&Sums {
                compared_measured: measured,
                compared_predicted: predicted,
                ..Sums::default()
            })
        };
        assert_eq!(
            shown(1_000_000, 1_004_000),
            "$0.00",
            "less than half a cent more"
        );
        assert_eq!(
            shown(1_000_000, 1_005_000),
            "$0.00",
            "half a cent more rounds up to nothing"
        );
        assert_eq!(shown(1_000_000, 1_005_001), "-$0.01");
        assert_eq!(
            shown(1_000_000, 1_015_000),
            "-$0.01",
            "a cent and a half more, half up"
        );
        assert_eq!(shown(1_005_000, 1_000_000), "$0.01");
        assert_eq!(shown(1_000_000, 3_100_000), "-$2.10");
    }

    /// The columns that a terminal gives a character, by a table of this test's own: two for the
    /// wide forms of East Asia.
    fn terminal_columns(line: &str) -> usize {
        line.chars()
            .map(|c| match u32::from(c) {
                0x1100..=0x115F
                | 0x2E80..=0x303E
                | 0x3041..=0x33FF
                | 0x3400..=0x4DBF
                | 0x4E00..=0x9FFF
                | 0xAC00..=0xD7A3
                | 0xF900..=0xFAFF
                | 0xFF00..=0xFF60 => 2,
                _ => 1,
            })
            .sum()
    }

    /// The report says that the router decides once per session and once per worker hosted in a
    /// session, and counts the workers decided; a worker adds to the decisions and never to the
    /// sessions, whose requests and costs hold its own (`docs/concepts/router.md`, "Shadow mode").
    #[test]
    fn the_report_counts_the_workers_decided_in_their_sessions() {
        let tree = tree();
        let mut views = four();
        let worker = |n: u16| -> WorkerDecision {
            let RouterDecision::Decided { event, decided } =
                serde_json::from_value(decided(json!({ "kind": "default" })))
                    .expect("a decision of the tests reads")
            else {
                panic!("a decision of the tests is decided");
            };
            WorkerDecision::new(id(n).parse().expect("an id of the tests"), event, *decided)
        };
        views[0] = views[0]
            .clone()
            .with_workers(vec![worker(301), worker(302)]);
        views[2] = views[2].clone().with_workers(vec![worker(303)]);
        let report = group(&views, By::Rule, &tree);
        assert_eq!(
            (
                report.total.sessions,
                report.total.decided,
                report.total.workers
            ),
            (4, 3, 3),
            "three workers decided in two sessions, which stay four sessions"
        );
        assert_eq!(
            report.total.requests,
            group(&four(), By::Rule, &tree).total.requests,
            "a worker's requests are the session's"
        );
        let (_, counts, _) = parts(&text(&report, &tree));
        assert!(
            counts.contains(
                "One decision per session, and one per worker hosted in a session, whose requests count in that session at the worker's own decision. Workers decided: 3."
            ),
            "{counts}"
        );
        for line in text(&report, &tree).lines() {
            assert!(terminal_columns(line) <= COLUMNS, "{line}");
        }
    }

    /// A role reported in a wide script, and a rule off the line of a project whose path holds no
    /// space, print no line wider than 80 columns of a terminal.
    #[test]
    fn lines_of_a_wide_script_and_of_a_long_word_fit_80_columns() {
        let tree = Tree {
            projects: [
                (project(1), ("media".to_owned(), None)),
                (
                    project(2),
                    (format!("{}/{}", "a".repeat(64), "b".repeat(30)), None),
                ),
            ]
            .into_iter()
            .collect(),
        };
        let mut reported = Made::new(11).decided(rule("texts", Some(2)), 1_000_000, 200_000);
        reported.role = json!({ "kind": "reported", "name": "日本語の名前を持つとても長い作業者の種類日本語の名前を持つとても長い" });
        let views = vec![reported.view()];
        let mut wide = Vec::new();
        for by in [By::Role, By::Rule] {
            let shown = text(&group(&views, by, &tree), &tree);
            for line in shown.lines() {
                if terminal_columns(line) > COLUMNS {
                    wide.push(format!(
                        "{by:?}: {} columns: {line}",
                        terminal_columns(line)
                    ));
                }
            }
            assert!(shown.contains("..."), "the wide label is cut: {shown}");
        }
        assert!(wide.is_empty(), "{wide:#?}");
        assert_eq!(
            wrap("a bcdefgh", 4),
            ["a", "bcde", "fgh"],
            "a word longer than a line is broken where the line ends"
        );
        assert_eq!(
            wrap("日本語の", 5),
            ["日本", "語の"],
            "by the columns of a terminal"
        );
    }
}
