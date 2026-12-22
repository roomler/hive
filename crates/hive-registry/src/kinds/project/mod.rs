//! The project file: `project.toml` in a project's folder, the `.hive/` of its repository or its
//! folder under `~/.hive/projects/`.
//!
//! ```toml
//! id = "0193a5b2-7c00-7abc-8def-0123456789ab"
//! name = "shop-backend"
//! parent = "clients/acme"
//! tags = ["lang-rust"]
//!
//! [tracker]
//! kind = "github"
//! repo = "acme/shop-backend"
//! trigger_label = "ready-for-agent"
//!
//! [[workspace]]
//! node = "laptop"
//! path = "C:/dev/shop-backend"
//!
//! [defaults]
//! swarm = "feature-delivery"
//! tiers = { reviewer = "deep" }
//!
//! [limits]
//! budget_per_run_usd = 40
//! accounts = ["tag:acme"]
//! ```
//!
//! # Rules of one file
//!
//! - `id` is the project's id, a UUID in its canonical spelling, and is required. It stays when
//!   the project is renamed or moved, and Hive never writes it into the file: `hive check` prints
//!   a fresh id for a file without one, and `hive project init` (B27) writes a new file with one.
//! - `name` is the project's name within its parent. In a repository it is required. In a kept
//!   folder the folder's name is the name, and a `name` written there must equal it.
//! - `parent` is the path of the parent project, names joined by `/`, or none at the top. In a
//!   kept folder the folders above give the parent, and a `parent` written there must equal it.
//! - `tags` are names (the type `Tag` of `hive-core`), each once.
//! - `accounts` under `[limits]` are `tag:<tag>`, or an account's name in a kept folder. A file in
//!   a repository names an account by a tag alone, since a repository file names nobody's account:
//!   a name there is `account_by_name`. A file without the list restricts no account, and an empty
//!   list would read the same, though whoever writes one most likely means that the project may use
//!   none. So an empty list is refused in a project that is not sealed. A sealed project with no
//!   account listed may use none, with the key or without it.
//! - `handles` under `[limits]` are handles, `vault:` and names joined by `/`, where the last name
//!   may be `*` for every handle below. Any other text there is `not_a_handle`, and the problem
//!   does not repeat it.
//! - A money amount is a whole number, a decimal or a decimal text of US dollars, as
//!   `Money::from_dollars` reads it.
//!
//! # Rules across files
//!
//! - Project files of one id that all come from repositories and that give one path, so the same
//!   name and the same parent, are the checkouts of one project: a main checkout, its worktrees
//!   and other clones. The tree holds the project once, at that path, sealed where any of them
//!   says so. Each checkout declares it, and so does each `[[workspace]]` of each, an equal one
//!   once. What a run reads of the files of its project is what its own checkout holds, since a
//!   file belongs to its root.
//! - Any other two project files of one id are `duplicate_id` at the later one in the order of the
//!   snapshot, naming the first of that id: a folder of the home and a repository, two folders of
//!   the home, or two repositories whose files give two paths, where the message says that the
//!   checkouts of one project agree on its name and its parent. Every file of that id is left out
//!   of the tree.
//! - Two project files of one path and two ids are `duplicate_name` at the later one, naming the
//!   first, and both are left out of the tree. The checkouts of one project are never this.
//! - A parent path that no project has is `unknown_parent`. Such a project is left out of the
//!   tree, and so is everything below it: it is never placed at the top, where it would inherit
//!   across a seal it should be inside.
//! - A circle of parents cannot be written. A parent is named by its whole path, which is shorter
//!   than its child's, so the files of a circle name paths that no project has, and each is
//!   `unknown_parent`. The code `cycle` is left for a later way of naming a parent.
//!
//! The tree's defaults, limits and seals are B27's (`crate::tree`). This module gives B27 the
//! projects with their parents found, and gives the daemon the records of `hive-core` and the
//! folders that declare each project.

use std::collections::BTreeMap;
use std::path::PathBuf;

use hive_core::account::{AccountName, Tag};
use hive_core::cost::Money;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::name::{
    HarnessName, LandscapeName, ProjectName, RoleName, SwarmName, TemplateName, WorkflowName,
};
use hive_core::placement::Tier;
use hive_core::plan::ConnectorName;
use hive_core::spine::{Project, ProjectFields};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{FilePath, Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::kinds::router::{TIERS, tier_of};
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Origin, Snapshot};
use crate::value::{Amount, PlainName};

/// The name of the project file in its folder.
const PROJECT_FILE: &str = "project.toml";

/// The kind of the project file.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectKind;

impl Kind for ProjectKind {
    type Fields = ProjectFile;
    type Definition = ProjectDefinition;
    const NAME: &'static str = "project";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Toml,
            patterns: &[Pattern {
                scope: Scope::Project,
                glob: PROJECT_FILE,
            }],
        }
    }

    fn make(
        &self,
        fields: ProjectFile,
        file: &FileOf<'_>,
    ) -> Result<ProjectDefinition, Vec<Problem>> {
        let mut problems = Vec::new();
        let id = match fields.id.as_deref() {
            None => {
                problems.push(file.problem(
                    "",
                    Code::NoId,
                    "a project file names the project's id, `id = \"<id>\"`: `hive check` prints a fresh one to write",
                ));
                None
            }
            Some(text) => {
                let id = text.parse::<ProjectId>().ok();
                if id.is_none() {
                    problems.push(file.problem(
                        "id",
                        Code::WrongValue,
                        "expected a project's id, a UUID of version 7 or 8 in its canonical spelling: `hive check` prints a fresh one to write",
                    ));
                }
                id
            }
        };
        let path = path_of(&fields, file, &mut problems);
        let mut tags: Vec<Tag> = Vec::new();
        for (index, tag) in fields.tags.into_iter().enumerate() {
            if tags.contains(&tag) {
                problems.push(file.problem(
                    &Places::item("tags", index),
                    Code::DuplicateName,
                    "each tag of `tags` is written once",
                ));
            } else {
                tags.push(tag);
            }
        }
        if let Some(tracker) = &fields.tracker {
            check_tracker(tracker, file, &mut problems);
        }
        let defaults = defaults_of(fields.defaults, file, &mut problems);
        let limits = limits_of(fields.limits, fields.sealed, file, &mut problems);
        match (id, path) {
            (Some(id), Some(path)) if problems.is_empty() => Ok(ProjectDefinition {
                id,
                path,
                sealed: fields.sealed,
                tags,
                tracker: fields.tracker,
                workspaces: fields.workspaces,
                defaults,
                limits,
            }),
            _ => Err(problems),
        }
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        problems.extend(tree(snapshot).problems);
    }
}

/// A project file as it is written.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectFile {
    /// The project's id. Read as text, so that a file without one, or with another text, is told
    /// what to write.
    #[schemars(with = "ProjectId")]
    pub id: Option<String>,
    /// The project's name within its parent.
    pub name: Option<ProjectName>,
    /// The path of the parent, names joined by `/`.
    pub parent: Option<String>,
    /// Whether the project is sealed.
    #[serde(default)]
    pub sealed: bool,
    /// Free labels, each a name.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// The tracker of its tickets.
    pub tracker: Option<Tracker>,
    /// Its checkouts, each on a node.
    #[serde(default, rename = "workspace")]
    pub workspaces: Vec<WorkspaceEntry>,
    /// What a child replaces.
    #[serde(default)]
    pub defaults: Defaults,
    /// What a child may only tighten.
    #[serde(default)]
    pub limits: Limits,
}

/// The tracker of a project's tickets, as it is written. One table for every kind of tracker, so
/// that each key that is no key of it is reported at its own place: `make` asks for the keys
/// that the kind needs, `repo` for GitHub and `site` and `project` for Jira, and refuses the
/// others.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tracker {
    /// The kind of tracker.
    pub kind: TrackerKind,
    /// The repository of GitHub, as `owner/name`.
    pub repo: Option<String>,
    /// The site of Jira, as its domain name.
    pub site: Option<String>,
    /// The key of the Jira project.
    pub project: Option<String>,
    /// The label whose setting on a ticket triggers a run.
    pub trigger_label: Option<String>,
}

/// The kinds of tracker (`docs/concepts/project.md`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackerKind {
    /// GitHub Issues of one repository.
    Github,
    /// Jira, one project of one site.
    Jira,
}

/// A checkout of the project on a node.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceEntry {
    /// The node, by the name the person gives it, or none for the node of the home.
    pub node: Option<LandscapeName>,
    /// The folder of the checkout, as the node's system spells it.
    pub path: Folder,
}

/// What a child project replaces.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// The swarm to use.
    pub swarm: Option<SwarmName>,
    /// The harness to use where no rule names one.
    pub harness: Option<HarnessName>,
    /// A tier per role. Read as text, so that a tier that is none is `unknown_tier`.
    #[serde(default)]
    #[schemars(with = "BTreeMap<RoleName, Tier>")]
    pub tiers: BTreeMap<RoleName, String>,
    /// The roles on offer.
    #[serde(default)]
    pub roles: Vec<RoleName>,
    /// The workflows on offer.
    #[serde(default)]
    pub workflows: Vec<WorkflowName>,
    /// The templates on offer.
    #[serde(default)]
    pub templates: Vec<TemplateName>,
    /// The connectors switched on.
    #[serde(default)]
    pub connectors: Vec<ConnectorName>,
    /// The skills on offer.
    #[serde(default)]
    pub skills: Vec<PlainName>,
}

/// What a child project may only tighten.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// The most a run may cost, in US dollars.
    pub budget_per_run_usd: Option<Amount>,
    /// The most a day may cost, in US dollars.
    pub budget_per_day_usd: Option<Amount>,
    /// The accounts allowed: `tag:<tag>`, or a name in a kept folder. An empty list is refused in a
    /// project that is not sealed.
    pub accounts: Option<Vec<String>>,
    /// The landscapes allowed.
    #[serde(default)]
    pub landscapes: Vec<LandscapeName>,
    /// The handles allowed: handles, the last name of each may be `*`.
    #[serde(default)]
    pub handles: Vec<String>,
}

/// The path of a project: its name and the names of its parents, `clients/acme/shop-backend`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ProjectPath(Vec<ProjectName>);

impl ProjectPath {
    /// The path of a text of names joined by `/`, or `None` where it is none.
    pub fn new(text: &str) -> Option<Self> {
        let names: Option<Vec<ProjectName>> =
            text.split('/').map(|name| name.parse().ok()).collect();
        names.filter(|names| !names.is_empty()).map(Self)
    }

    /// Its names, from the top.
    pub fn names(&self) -> &[ProjectName] {
        &self.0
    }

    /// The path of the parent, or `None` at the top.
    pub fn parent(&self) -> Option<Self> {
        (self.0.len() > 1).then(|| Self(self.0[..self.0.len() - 1].to_vec()))
    }

    /// Its last name: the project's name within its parent.
    pub fn name(&self) -> &ProjectName {
        // A path has a name at least, as `new` and `of_names` make it.
        &self.0[self.0.len() - 1]
    }

    /// The path of a child of this project.
    #[must_use]
    pub fn child(&self, name: ProjectName) -> Self {
        let mut names = self.0.clone();
        names.push(name);
        Self(names)
    }
}

/// The path of a project from its file and the root it stands in, with the checks of its name
/// and its parent.
fn path_of(
    fields: &ProjectFile,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> Option<ProjectPath> {
    let parent = match fields.parent.as_deref() {
        None => None,
        Some(text) => {
            let parent = ProjectPath::new(text);
            if parent.is_none() {
                problems.push(file.problem(
                    "parent",
                    Code::WrongValue,
                    "expected the path of the parent project: project names joined by `/`",
                ));
                return None;
            }
            parent
        }
    };
    if let Origin::Root(Root::Kept { path: below, .. }) = file.origin {
        let Some(kept) = ProjectPath::new(below.as_str()) else {
            problems.push(file.problem(
                "",
                Code::WrongValue,
                "the name of the folder is the project's name, and it is no name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
            ));
            return None;
        };
        if fields.name.as_ref().is_some_and(|name| name != kept.name()) {
            problems.push(file.problem(
                "name",
                Code::NameDiffers,
                "`name` differs from the name of the folder, which is the project's name: write that name, or leave `name` out",
            ));
        }
        if fields.parent.is_some() && parent != kept.parent() {
            problems.push(file.problem(
                "parent",
                Code::NameDiffers,
                "`parent` differs from the folders above this one under `projects`, which give the parent: write their path, or leave `parent` out",
            ));
        }
        return Some(kept);
    }
    let Some(name) = fields.name.clone() else {
        problems.push(file.problem(
            "",
            Code::MissingKey,
            "a project file in a repository names the project, `name = \"<name>\"`",
        ));
        return None;
    };
    Some(match parent {
        Some(parent) => parent.child(name),
        None => ProjectPath(vec![name]),
    })
}

/// The checks of a tracker: the keys that its kind needs, and none that it has not.
fn check_tracker(tracker: &Tracker, file: &FileOf<'_>, problems: &mut Vec<Problem>) {
    // Each key, whether it is written, and whether the kind needs it (or else refuses it).
    let github = tracker.kind == TrackerKind::Github;
    let keys = [
        ("repo", tracker.repo.is_some(), github),
        ("site", tracker.site.is_some(), !github),
        ("project", tracker.project.is_some(), !github),
    ];
    for (key, written, needed) in keys {
        if needed && !written {
            problems.push(file.problem(
                "tracker",
                Code::MissingKey,
                format!("a tracker of this kind needs `{key}`"),
            ));
        }
    }
    for (key, written, needed) in keys {
        if !needed && written {
            problems.push(file.problem(
                &Places::key("tracker", key),
                Code::UnknownKey,
                format!("a tracker of this kind has no `{key}`"),
            ));
        }
    }
    if let (TrackerKind::Github, Some(repo)) = (tracker.kind, &tracker.repo) {
        let fits = repo.split_once('/').is_some_and(|(owner, name)| {
            [owner, name].iter().all(|part| {
                !part.is_empty()
                    && part.chars().all(|character| {
                        character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
                    })
            })
        });
        if !fits {
            problems.push(file.problem(
                "tracker.repo",
                Code::WrongValue,
                "expected a repository of GitHub, as `owner/name`",
            ));
        }
    }
}

/// The defaults read, with an `unknown_tier` problem for each tier that is none.
fn defaults_of(
    defaults: Defaults,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> DefaultsDefinition {
    let above = Places::key("defaults", "tiers");
    let mut tiers = Vec::new();
    for (role, text) in defaults.tiers {
        match tier_of(&text) {
            Some(tier) => tiers.push((role, tier)),
            None => problems.push(file.problem(
                &Places::key(&above, role.as_str()),
                Code::UnknownTier,
                TIERS,
            )),
        }
    }
    DefaultsDefinition {
        swarm: defaults.swarm,
        harness: defaults.harness,
        tiers,
        roles: defaults.roles,
        workflows: defaults.workflows,
        templates: defaults.templates,
        connectors: defaults.connectors,
        skills: defaults.skills,
    }
}

/// The limits read: money, accounts by tag or by name, and handles. `sealed` says whether the file
/// seals the project.
fn limits_of(
    limits: Limits,
    sealed: bool,
    file: &FileOf<'_>,
    problems: &mut Vec<Problem>,
) -> LimitsDefinition {
    let mut money = |amount: Option<Amount>, key: &str| -> Option<Money> {
        let money = amount.as_ref().map(Amount::money)?;
        if money.is_err() {
            problems.push(file.problem(
                &Places::key("limits", key),
                Code::WrongValue,
                "expected an amount of US dollars, as 40, 0.3 or \"0.30\"",
            ));
        }
        money.ok()
    };
    let budget_per_run = money(limits.budget_per_run_usd, "budget_per_run_usd");
    let budget_per_day = money(limits.budget_per_day_usd, "budget_per_day_usd");
    let in_repository = matches!(file.origin, Origin::Root(root) if root.in_repository());
    let accounts_at = Places::key("limits", "accounts");
    let mut accounts = Vec::new();
    if !sealed && limits.accounts.as_ref().is_some_and(Vec::is_empty) {
        problems.push(file.problem(
            &accounts_at,
            Code::WrongValue,
            "an empty list lets every account through, as no list does: leave the key out, name the tags of the accounts allowed, or seal the project to let none through",
        ));
    }
    for (index, text) in limits.accounts.iter().flatten().enumerate() {
        let at = Places::item(&accounts_at, index);
        let selector = match text.strip_prefix("tag:") {
            Some(tag) => tag.parse().ok().map(AccountSelector::Tag),
            None if in_repository => {
                problems.push(file.problem(
                    &at,
                    Code::AccountByName,
                    "a project file in a repository names no one's account: write `tag:<tag>`, and the person tags their own accounts",
                ));
                continue;
            }
            None => text.parse().ok().map(AccountSelector::Name),
        };
        match selector {
            Some(selector) => accounts.push(selector),
            None => problems.push(file.problem(
                &at,
                Code::WrongValue,
                "expected `tag:<tag>`, or in a folder of the home an account's name: each a name of 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
            )),
        }
    }
    let handles_at = Places::key("limits", "handles");
    let mut handles = Vec::new();
    for (index, text) in limits.handles.iter().enumerate() {
        match HandlePattern::new(text) {
            Some(pattern) => handles.push(pattern),
            None => {
                if let Err(problem) = file.handle(&Places::item(&handles_at, index), text) {
                    problems.push(problem);
                }
            }
        }
    }
    LimitsDefinition {
        budget_per_run,
        budget_per_day,
        accounts,
        landscapes: limits.landscapes,
        handles,
    }
}

/// Which accounts a project allows.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum AccountSelector {
    /// Every account with this tag.
    Tag(Tag),
    /// One account by its name, written in a kept folder alone.
    Name(AccountName),
}

/// A handle, or every handle below a path: `vault:acme/*`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct HandlePattern(String);

impl HandlePattern {
    /// The pattern of a text, or `None` where it is none. Nothing of a refused text is kept.
    pub fn new(text: &str) -> Option<Self> {
        let handle = text.strip_suffix("/*").unwrap_or(text);
        hive_core::handle::Handle::try_from(handle.to_owned())
            .ok()
            .map(|_| Self(text.to_owned()))
    }

    /// Its text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it covers a handle: the same handle, or one below the path before its `/*`.
    pub fn covers(&self, handle: &hive_core::handle::Handle) -> bool {
        let handle = handle.as_str();
        match self.0.strip_suffix("/*") {
            Some(above) => handle
                .strip_prefix(above)
                .is_some_and(|rest| rest.starts_with('/')),
            None => handle == self.0,
        }
    }
}

/// A project as the registry loaded it.
#[derive(Clone, PartialEq, Debug)]
pub struct ProjectDefinition {
    /// The project's id.
    pub id: ProjectId,
    /// Its path in the tree.
    pub path: ProjectPath,
    /// Whether it is sealed.
    pub sealed: bool,
    /// Its tags.
    pub tags: Vec<Tag>,
    /// Its tracker.
    pub tracker: Option<Tracker>,
    /// Its checkouts.
    pub workspaces: Vec<WorkspaceEntry>,
    /// What a child replaces, tiers read.
    pub defaults: DefaultsDefinition,
    /// What a child may only tighten, read.
    pub limits: LimitsDefinition,
}

/// The defaults of a project, read.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DefaultsDefinition {
    /// The swarm to use.
    pub swarm: Option<SwarmName>,
    /// The harness to use where no rule names one.
    pub harness: Option<HarnessName>,
    /// A tier per role.
    pub tiers: Vec<(RoleName, Tier)>,
    /// The roles on offer.
    pub roles: Vec<RoleName>,
    /// The workflows on offer.
    pub workflows: Vec<WorkflowName>,
    /// The templates on offer.
    pub templates: Vec<TemplateName>,
    /// The connectors switched on.
    pub connectors: Vec<ConnectorName>,
    /// The skills on offer.
    pub skills: Vec<PlainName>,
}

/// The limits of a project, read.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LimitsDefinition {
    /// The most a run may cost.
    pub budget_per_run: Option<Money>,
    /// The most a day may cost.
    pub budget_per_day: Option<Money>,
    /// The accounts allowed, or none where the file has no list, since an empty list is refused
    /// unless the project is sealed. A sealed project with none here may use no account.
    pub accounts: Vec<AccountSelector>,
    /// The landscapes allowed.
    pub landscapes: Vec<LandscapeName>,
    /// The handles allowed.
    pub handles: Vec<HandlePattern>,
}

/// The projects of a snapshot with their parents found.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Tree {
    /// The records of `hive-core`, which `check_projects` holds: what the daemon gives the server
    /// of the API (B14's `World::projects`).
    pub projects: Vec<Project>,
    /// The problems of the tree: `duplicate_id`, `duplicate_name` and `unknown_parent`.
    pub problems: Vec<Problem>,
}

/// The tree of a snapshot's projects, by the rules across files of the module doc.
pub fn tree(snapshot: &Snapshot) -> Tree {
    let loaded = snapshot.all::<ProjectKind>();
    let count = loaded.len();
    // The path of each project: a kept one's from the path of its root below the home.
    let paths: Vec<ProjectPath> = loaded
        .iter()
        .map(|one| one.definition.path.clone())
        .collect();
    let shown = |index: usize| {
        snapshot
            .shown(&loaded[index].origin, &loaded[index].path)
            .unwrap_or_default()
            .to_owned()
    };
    let in_repository =
        |index: usize| matches!(loaded[index].origin, Origin::Root(Root::Repository(_)));
    let mut problems: Vec<(usize, Problem)> = Vec::new();
    let mut out = vec![false; count];
    // The first file of each file's project: itself, or the first file of its id where both are
    // checkouts of one project. The first file stands for the project, and its `out` holds for all.
    let mut first_of: Vec<usize> = (0..count).collect();
    for (index, one) in loaded.iter().enumerate() {
        let first = loaded[..index]
            .iter()
            .position(|other| other.definition.id == one.definition.id);
        if let Some(first) = first {
            let checkouts = in_repository(first) && in_repository(index);
            if checkouts && paths[first] == paths[index] {
                first_of[index] = first;
                continue;
            }
            let why = if checkouts {
                "declares this id with another name or parent, and the checkouts of one project agree on its name and its parent"
            } else {
                "declares this id too, and a project is kept in one folder of the home or in its repositories, never in both"
            };
            problems.push((
                index,
                snapshot.problem(
                    &one.origin,
                    &one.path,
                    "id",
                    Code::DuplicateId,
                    format!("the project file {} {why}", shown(first)),
                ),
            ));
            out[index] = true;
            out[first] = true;
        }
    }
    let out_by_id = out.clone();
    let stands = |index: usize| first_of[index] == index;
    for index in (0..count).filter(|index| stands(*index)) {
        let first = (0..index)
            .find(|other| stands(*other) && !out_by_id[*other] && paths[*other] == paths[index]);
        if let (false, Some(first)) = (out_by_id[index], first) {
            problems.push((
                index,
                snapshot.problem(
                    &loaded[index].origin,
                    &loaded[index].path,
                    "name",
                    Code::DuplicateName,
                    format!(
                        "the project file {} declares a project of this path too, and a path names one project",
                        shown(first)
                    ),
                ),
            ));
            out[index] = true;
            out[first] = true;
        }
    }
    // A parent is placed before its children, since its path is shorter.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by_key(|index| paths[*index].names().len());
    let mut placed: Vec<Option<ProjectId>> = vec![None; count];
    let mut projects: Vec<(usize, Project)> = Vec::new();
    for index in order {
        if !stands(index) || out[index] {
            continue;
        }
        let one = loaded[index];
        // The file itself and the other checkouts of its project.
        let checkouts: Vec<usize> = (index..count)
            .filter(|other| first_of[*other] == index)
            .collect();
        let parent = match paths[index].parent() {
            None => None,
            Some(above) => {
                if !(0..count).any(|other| paths[other] == above) {
                    for &checkout in &checkouts {
                        problems.push((
                            checkout,
                            snapshot.problem(
                                &loaded[checkout].origin,
                                &loaded[checkout].path,
                                "parent",
                                Code::UnknownParent,
                                "no project file that loads declares the parent of this project, so it is left out of the tree with everything below it",
                            ),
                        ));
                    }
                    out[index] = true;
                    continue;
                }
                // A parent in error leaves its children out, and its problem is said already.
                let Some(parent) = (0..count)
                    .filter(|other| paths[*other] == above)
                    .find_map(|other| placed[other])
                else {
                    out[index] = true;
                    continue;
                };
                Some(parent)
            }
        };
        let record = Project::new(ProjectFields {
            id: one.definition.id,
            name: paths[index].name().clone(),
            parent,
            sealed: checkouts
                .iter()
                .any(|checkout| loaded[*checkout].definition.sealed),
        });
        if let Ok(record) = record {
            placed[index] = Some(one.definition.id);
            projects.push((index, record));
        }
    }
    projects.sort_by_key(|(index, _)| *index);
    problems.sort_by_key(|(index, _)| *index);
    Tree {
        projects: projects.into_iter().map(|(_, project)| project).collect(),
        problems: problems.into_iter().map(|(_, problem)| problem).collect(),
    }
}

/// A folder that declares a project, for the attribution of a run that the ingest opens (B09).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Declaration {
    /// The project.
    pub project: ProjectId,
    /// The node, by its name, or none for the node of the home.
    pub node: Option<LandscapeName>,
    /// The folder: the checkout of a repository whose `.hive/project.toml` declares the project,
    /// or a `[[workspace]]` path of the project's file.
    pub folder: Folder,
}

/// Every folder that declares a project of the tree, in the order of the snapshot, each equal one
/// once: each checkout of its repository and each `[[workspace]]` of each checkout's file. The
/// daemon resolves and spells each with the node's rules (B09's `place`) and compares the keys.
pub fn declarations(snapshot: &Snapshot) -> Vec<Declaration> {
    let placed: Vec<ProjectId> = tree(snapshot)
        .projects
        .iter()
        .map(|project| project.id)
        .collect();
    let mut declarations: Vec<Declaration> = Vec::new();
    let mut declare = |declaration: Declaration| {
        if !declarations.contains(&declaration) {
            declarations.push(declaration);
        }
    };
    for one in snapshot.all::<ProjectKind>() {
        let project = one.definition.id;
        if !placed.contains(&project) {
            continue;
        }
        if let Origin::Root(Root::Repository(checkout)) = &one.origin
            && let Ok(folder) = Folder::new(checkout.display().to_string())
        {
            declare(Declaration {
                project,
                node: None,
                folder,
            });
        }
        for workspace in &one.definition.workspaces {
            declare(Declaration {
                project,
                node: workspace.node.clone(),
                folder: workspace.path.clone(),
            });
        }
    }
    declarations
}

/// The project whose folder a file comes from: the project that the `project.toml` of the same
/// root declares, where it loaded. A file of the home or a shipped file has none. The router (B19)
/// names a rule with this project, and B27 places the definitions of a folder in the tree by it.
pub fn project_of(snapshot: &Snapshot, origin: &crate::registry::Origin) -> Option<ProjectId> {
    match origin {
        Origin::Root(Root::Repository(_) | Root::Kept { .. }) => {
            let path = FilePath::new(PROJECT_FILE)?;
            snapshot
                .find::<ProjectKind>(origin, &path)
                .map(|one| one.definition.id)
        }
        Origin::Root(Root::Home(_)) | Origin::Shipped => None,
    }
}

/// The folder under `~/.hive/projects/` that keeps a project of this path.
pub fn kept_folder(home: &std::path::Path, path: &ProjectPath) -> PathBuf {
    let mut folder = home.join(crate::file::PROJECTS);
    for name in path.names() {
        folder.push(name.as_str());
    }
    folder
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::Memory;
    use crate::kind::Kinds;
    use crate::registry::load;

    const A: &str = "019af463-8f9b-7001-8203-040506070809";
    const B: &str = "019af463-8f9b-7002-8203-040506070809";
    const C: &str = "019af463-8f9b-7003-8203-040506070809";

    /// The files of a test: each a path below the folder of the test, and a text.
    fn loaded(files: &[(&str, &str)], roots: &[Root]) -> Snapshot {
        let memory = Memory::new();
        for (path, text) in files {
            let file = path
                .split('/')
                .fold(PathBuf::new(), |file, name| file.join(name));
            memory.write(&file, text.as_bytes());
        }
        load(&Kinds::new().with(ProjectKind), roots, &memory)
    }

    /// The home, `home`.
    fn home() -> Root {
        Root::Home(PathBuf::from("home"))
    }

    /// A repository, by its checkout.
    fn repository(checkout: &str) -> Root {
        Root::Repository(PathBuf::from(checkout))
    }

    /// The line, the column and the code of each problem.
    fn said(snapshot: &Snapshot) -> Vec<(u32, u32, Code)> {
        snapshot
            .problems()
            .iter()
            .map(|problem| (problem.line, problem.column, problem.code))
            .collect()
    }

    /// The project of a root.
    fn project(snapshot: &Snapshot, root: Root) -> ProjectDefinition {
        let path = FilePath::new(PROJECT_FILE).unwrap_or_else(|| panic!("a path"));
        match snapshot.find::<ProjectKind>(&Origin::Root(root), &path) {
            Some(one) => one.definition.clone(),
            None => panic!("the project did not load: {:?}", snapshot.problems()),
        }
    }

    /// An id of a text that is one.
    fn id(text: &str) -> ProjectId {
        text.parse().unwrap_or_else(|_| panic!("{text} is an id"))
    }

    /// The names and the parents of the projects of a tree, by id.
    fn placed(tree: &Tree) -> Vec<(ProjectId, String, Option<ProjectId>)> {
        tree.projects
            .iter()
            .map(|project| (project.id, project.name.to_string(), project.parent))
            .collect()
    }

    #[test]
    fn a_project_of_a_repository_loads_with_its_fields() {
        let text = format!(
            "id = \"{A}\"\nname = \"shop-backend\"\nparent = \"clients/acme\"\ntags = [\"lang-rust\"]\nsealed = true\n\n\
             [tracker]\nkind = \"github\"\nrepo = \"acme/shop-backend\"\ntrigger_label = \"ready-for-agent\"\n\n\
             [[workspace]]\nnode = \"laptop\"\npath = \"C:/dev/shop-backend\"\n\n\
             [defaults]\nswarm = \"feature-delivery\"\ntiers = {{ reviewer = \"deep\" }}\n\n\
             [limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = \"120.50\"\naccounts = [\"tag:acme\"]\nhandles = [\"vault:acme/deploy\", \"vault:acme/ci/*\"]\n"
        );
        let snapshot = loaded(
            &[
                (
                    "home/projects/clients/project.toml",
                    &format!("id = \"{B}\"\n"),
                ),
                (
                    "home/projects/clients/acme/project.toml",
                    &format!("id = \"{C}\"\n"),
                ),
                ("shop/.hive/project.toml", &text),
            ],
            &[home(), repository("shop")],
        );
        assert_eq!(snapshot.problems(), &[]);
        let project = project(&snapshot, repository("shop"));
        assert_eq!(project.id, id(A));
        let names: Vec<&str> = project
            .path
            .names()
            .iter()
            .map(ProjectName::as_str)
            .collect();
        assert_eq!(names, ["clients", "acme", "shop-backend"]);
        assert!(project.sealed);
        assert_eq!(project.tags.len(), 1);
        assert_eq!(project.workspaces.len(), 1);
        assert_eq!(project.defaults.tiers.len(), 1);
        assert_eq!(project.defaults.tiers[0].1, Tier::Deep);
        assert_eq!(
            project.limits.budget_per_run,
            Money::from_dollars("40").ok()
        );
        assert_eq!(
            project.limits.budget_per_day,
            Money::from_dollars("120.5").ok()
        );
        assert_eq!(
            project.limits.accounts,
            [AccountSelector::Tag(
                "acme".parse().unwrap_or_else(|_| panic!("a tag"))
            )]
        );
        assert_eq!(project.limits.handles.len(), 2);
    }

    #[test]
    fn a_project_file_without_an_id_is_no_id_and_an_id_that_is_none_is_wrong_value() {
        let snapshot = loaded(
            &[("app/.hive/project.toml", "name = \"app\"\n")],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(1, 1, Code::NoId)]);
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                "name = \"app\"\nid = \"not-an-id\"\n",
            )],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(2, 1, Code::WrongValue)]);
        assert!(!snapshot.problems()[0].message.contains("not-an-id"));
    }

    #[test]
    fn a_project_of_a_repository_names_itself() {
        let snapshot = loaded(
            &[("app/.hive/project.toml", &format!("id = \"{A}\"\n"))],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(1, 1, Code::MissingKey)]);
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                &format!("id = \"{A}\"\nname = \"app\"\nparent = \"a//b\"\n"),
            )],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(3, 1, Code::WrongValue)]);
    }

    #[test]
    fn a_kept_folder_gives_the_name_and_the_parent() {
        let snapshot = loaded(
            &[
                (
                    "home/projects/clients/project.toml",
                    &format!("id = \"{A}\"\n"),
                ),
                (
                    "home/projects/clients/acme/project.toml",
                    &format!("id = \"{B}\"\nname = \"acme\"\nparent = \"clients\"\n"),
                ),
            ],
            &[home()],
        );
        assert_eq!(snapshot.problems(), &[]);
        assert_eq!(
            placed(&tree(&snapshot)),
            [
                (id(A), "clients".to_owned(), None),
                (id(B), "acme".to_owned(), Some(id(A))),
            ]
        );
        // A name or a parent written in the file has to agree with the folders.
        let snapshot = loaded(
            &[
                (
                    "home/projects/clients/project.toml",
                    &format!("id = \"{A}\"\nname = \"other\"\n"),
                ),
                (
                    "home/projects/clients/acme/project.toml",
                    &format!("id = \"{B}\"\nparent = \"elsewhere\"\n"),
                ),
            ],
            &[home()],
        );
        assert_eq!(
            said(&snapshot),
            [(2, 1, Code::NameDiffers), (2, 1, Code::NameDiffers)]
        );
        for problem in snapshot.problems() {
            assert!(!problem.message.contains("other") && !problem.message.contains("elsewhere"));
        }
    }

    #[test]
    fn the_path_of_a_kept_folder_is_its_path_below_the_home() {
        // The tree takes the path below the home of the snapshot, whatever the home's own path.
        let snapshot = loaded(
            &[
                (
                    "srv/projects/hive/projects/top/project.toml",
                    &format!("id = \"{A}\"\n"),
                ),
                (
                    "srv/projects/hive/projects/top/below/project.toml",
                    &format!("id = \"{B}\"\n"),
                ),
            ],
            &[Root::Home(["srv", "projects", "hive"].iter().collect())],
        );
        assert_eq!(
            placed(&tree(&snapshot)),
            [
                (id(A), "top".to_owned(), None),
                (id(B), "below".to_owned(), Some(id(A))),
            ]
        );
    }

    #[test]
    fn each_tag_is_written_once() {
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                &format!("id = \"{A}\"\nname = \"app\"\ntags = [\"a\", \"b\", \"a\"]\n"),
            )],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(3, 19, Code::DuplicateName)]);
    }

    #[test]
    fn a_repository_names_an_account_by_tag_alone() {
        let limits = "[limits]\naccounts = [\"tag:work\", \"personal-max\"]\n";
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                &format!("id = \"{A}\"\nname = \"app\"\n{limits}"),
            )],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(4, 25, Code::AccountByName)]);
        assert!(!snapshot.problems()[0].message.contains("personal-max"));
        // A folder of the home names an account by its name too.
        let snapshot = loaded(
            &[(
                "home/projects/app/project.toml",
                &format!("id = \"{A}\"\n{limits}"),
            )],
            &[home()],
        );
        assert_eq!(snapshot.problems(), &[]);
        let kept = project(
            &snapshot,
            Root::Kept {
                home: PathBuf::from("home"),
                path: FilePath::new("app").unwrap_or_else(|| unreachable!()),
            },
        );
        assert_eq!(
            kept.limits.accounts[1],
            AccountSelector::Name("personal-max".parse().unwrap_or_else(|_| panic!("a name")))
        );
    }

    #[test]
    fn an_empty_list_of_accounts_is_refused_unless_the_project_is_sealed() {
        for (rest, problems) in [
            ("[limits]\naccounts = []\n", vec![(4, 1, Code::WrongValue)]),
            (
                "sealed = false\n[limits]\naccounts = []\n",
                vec![(5, 1, Code::WrongValue)],
            ),
            // A sealed project with no account listed may use none, so the two say the same.
            ("sealed = true\n[limits]\naccounts = []\n", vec![]),
            ("sealed = true\n", vec![]),
            ("[limits]\n", vec![]),
            ("[limits]\naccounts = [\"tag:work\"]\n", vec![]),
        ] {
            let text = format!("id = \"{A}\"\nname = \"app\"\n{rest}");
            for (file, root) in [
                ("app/.hive/project.toml", repository("app")),
                ("home/projects/app/project.toml", home()),
            ] {
                let snapshot = loaded(&[(file, &text)], &[root]);
                assert_eq!(said(&snapshot), problems, "{file}: {rest}");
                // A file with a problem gives no definition, so nobody takes it for no list.
                let read = snapshot.all::<ProjectKind>().len();
                assert_eq!(read, usize::from(problems.is_empty()), "{file}: {rest}");
            }
        }
    }

    #[test]
    fn a_value_where_a_handle_belongs_is_not_a_handle_and_is_not_repeated() {
        let secret = "sk-live-0123456789abcdefghijklmnopqrstuv";
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                &format!(
                    "id = \"{A}\"\nname = \"app\"\n[limits]\nhandles = [\"vault:ok\", \"{secret}\", \"vault:a/*/b\"]\n"
                ),
            )],
            &[repository("app")],
        );
        assert_eq!(
            said(&snapshot),
            [(4, 24, Code::NotAHandle), (4, 68, Code::NotAHandle)]
        );
        for problem in snapshot.problems() {
            assert!(!problem.message.contains(secret), "{problem}");
            assert!(!problem.to_string().contains("sk-live"), "{problem}");
        }
    }

    #[test]
    fn a_handle_pattern_covers_its_handle_or_those_below_it() {
        let handle = |text: &str| {
            hive_core::handle::Handle::try_from(text.to_owned())
                .unwrap_or_else(|_| panic!("{text} is a handle"))
        };
        let pattern =
            |text: &str| HandlePattern::new(text).unwrap_or_else(|| panic!("{text} is a pattern"));
        assert!(pattern("vault:a/b").covers(&handle("vault:a/b")));
        assert!(!pattern("vault:a/b").covers(&handle("vault:a/b/c")));
        assert!(pattern("vault:a/*").covers(&handle("vault:a/b")));
        assert!(pattern("vault:a/*").covers(&handle("vault:a/b/c")));
        assert!(!pattern("vault:a/*").covers(&handle("vault:a")));
        assert!(!pattern("vault:a/*").covers(&handle("vault:ab/c")));
        for text in [
            "vault:*",
            "vault:a/*/b",
            "a/b",
            "vault:",
            "vault:a/",
            "vault:A",
        ] {
            assert_eq!(HandlePattern::new(text), None, "{text}");
        }
    }

    #[test]
    fn a_tracker_has_the_keys_of_its_kind() {
        let with = |tracker: &str| {
            loaded(
                &[(
                    "app/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"app\"\n[tracker]\n{tracker}"),
                )],
                &[repository("app")],
            )
        };
        // A key that is missing is said at the name of the table, in its header.
        assert_eq!(
            said(&with("kind = \"github\"\n")),
            [(3, 2, Code::MissingKey)]
        );
        assert_eq!(
            said(&with(
                "kind = \"github\"\nrepo = \"a/b\"\nsite = \"x.example\"\n"
            )),
            [(6, 1, Code::UnknownKey)]
        );
        assert_eq!(
            said(&with("kind = \"github\"\nrepo = \"no-slash\"\n")),
            [(5, 1, Code::WrongValue)]
        );
        assert_eq!(
            said(&with(
                "kind = \"jira\"\nsite = \"x.example\"\nrepo = \"a/b\"\n"
            )),
            [(3, 2, Code::MissingKey), (6, 1, Code::UnknownKey)]
        );
        assert_eq!(
            said(&with(
                "kind = \"jira\"\nsite = \"x.example\"\nproject = \"SHOP\"\n"
            )),
            []
        );
    }

    #[test]
    fn a_tier_of_the_defaults_that_is_none_is_unknown_tier() {
        let snapshot = loaded(
            &[(
                "app/.hive/project.toml",
                &format!(
                    "id = \"{A}\"\nname = \"app\"\n[defaults]\ntiers = {{ reviewer = \"huge\" }}\n"
                ),
            )],
            &[repository("app")],
        );
        assert_eq!(said(&snapshot), [(4, 11, Code::UnknownTier)]);
    }

    #[test]
    fn two_files_of_one_id_are_duplicate_id_and_left_out_of_the_tree() {
        let snapshot = loaded(
            &[
                (
                    "home/projects/tools/project.toml",
                    &format!("id = \"{A}\"\n"),
                ),
                (
                    "home/projects/tools/web/project.toml",
                    &format!("id = \"{B}\"\n"),
                ),
                (
                    "web/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"web\"\n"),
                ),
            ],
            &[home(), repository("web")],
        );
        assert_eq!(said(&snapshot), [(1, 1, Code::DuplicateId)]);
        let problem = &snapshot.problems()[0];
        assert!(
            problem.file.ends_with("project.toml") && problem.file.starts_with("web"),
            "{problem}"
        );
        assert!(
            problem.message.contains("web"),
            "the first file is named: {problem}"
        );
        assert_eq!(
            placed(&tree(&snapshot)),
            [(id(A), "tools".to_owned(), None)]
        );
    }

    #[test]
    fn two_files_of_one_path_are_duplicate_name() {
        let snapshot = loaded(
            &[
                ("home/projects/web/project.toml", &format!("id = \"{A}\"\n")),
                (
                    "web/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"web\"\n"),
                ),
            ],
            &[home(), repository("web")],
        );
        assert_eq!(said(&snapshot), [(2, 1, Code::DuplicateName)]);
        assert_eq!(placed(&tree(&snapshot)), []);
    }

    /// The folder and the node of each declaration, with its project.
    fn declared(snapshot: &Snapshot) -> Vec<(ProjectId, Option<String>, String)> {
        declarations(snapshot)
            .into_iter()
            .map(|one| {
                (
                    one.project,
                    one.node.map(|node| node.to_string()),
                    one.folder.as_str().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn the_checkouts_of_one_repository_are_one_project() {
        // A main checkout and two worktrees: one file as it is, and one that differs in what is
        // no name and no parent, which is sealed and declares a checkout of its own.
        let text = format!(
            "id = \"{B}\"\nname = \"shop\"\nparent = \"clients\"\n[[workspace]]\nnode = \"laptop\"\npath = \"C:/dev/shop\"\n"
        );
        let other = format!(
            "id = \"{B}\"\nname = \"shop\"\nparent = \"clients\"\nsealed = true\ntags = [\"wt\"]\n\
             [[workspace]]\nnode = \"laptop\"\npath = \"C:/dev/shop\"\n\
             [[workspace]]\nnode = \"build\"\npath = \"/srv/shop\"\n"
        );
        let roots = [
            home(),
            repository("shop"),
            repository("shop-wt-1"),
            repository("shop-wt-2"),
        ];
        let snapshot = loaded(
            &[
                (
                    "home/projects/clients/project.toml",
                    &format!("id = \"{A}\"\n"),
                ),
                ("shop/.hive/project.toml", &text),
                ("shop-wt-1/.hive/project.toml", &text),
                ("shop-wt-2/.hive/project.toml", &other),
            ],
            &roots,
        );
        assert_eq!(snapshot.problems(), &[]);
        assert!(crate::check::Report::of(&snapshot).holds());
        let tree = tree(&snapshot);
        assert_eq!(
            placed(&tree),
            [
                (id(A), "clients".to_owned(), None),
                (id(B), "shop".to_owned(), Some(id(A))),
            ]
        );
        assert!(tree.projects[1].sealed, "sealed where any checkout says so");
        assert_eq!(hive_core::spine::check_projects(&tree.projects), Ok(()));
        assert_eq!(
            declared(&snapshot),
            [
                (id(B), None, "shop".to_owned()),
                (id(B), Some("laptop".to_owned()), "C:/dev/shop".to_owned()),
                (id(B), None, "shop-wt-1".to_owned()),
                (id(B), None, "shop-wt-2".to_owned()),
                (id(B), Some("build".to_owned()), "/srv/shop".to_owned()),
            ]
        );
        // Each checkout reads its own file.
        for root in &roots[1..] {
            assert_eq!(
                project_of(&snapshot, &Origin::Root(root.clone())),
                Some(id(B))
            );
        }
        assert!(project(&snapshot, repository("shop-wt-2")).sealed);
        assert!(!project(&snapshot, repository("shop")).sealed);
    }

    #[test]
    fn checkouts_that_differ_in_name_or_parent_are_duplicate_id() {
        for (changed, column) in [
            ("name = \"shop-two\"\nparent = \"clients\"\n", 1),
            ("name = \"shop\"\n", 1),
        ] {
            let snapshot = loaded(
                &[
                    (
                        "home/projects/clients/project.toml",
                        &format!("id = \"{A}\"\n"),
                    ),
                    (
                        "shop/.hive/project.toml",
                        &format!("id = \"{B}\"\nname = \"shop\"\nparent = \"clients\"\n"),
                    ),
                    (
                        "shop-wt-1/.hive/project.toml",
                        &format!("id = \"{B}\"\nname = \"shop\"\nparent = \"clients\"\n"),
                    ),
                    (
                        "shop-wt-2/.hive/project.toml",
                        &format!("id = \"{B}\"\n{changed}"),
                    ),
                ],
                &[
                    home(),
                    repository("shop"),
                    repository("shop-wt-1"),
                    repository("shop-wt-2"),
                ],
            );
            assert_eq!(
                said(&snapshot),
                [(1, column, Code::DuplicateId)],
                "{changed}"
            );
            let problem = &snapshot.problems()[0];
            assert!(problem.file.starts_with("shop-wt-2"), "{problem}");
            assert!(
                problem.message.contains("agree on its name and its parent"),
                "{problem}"
            );
            assert!(!problem.message.contains("shop-two"), "{problem}");
            assert_eq!(
                placed(&tree(&snapshot)),
                [(id(A), "clients".to_owned(), None)]
            );
            assert_eq!(declared(&snapshot), []);
        }
    }

    #[test]
    fn two_ids_of_one_path_are_duplicate_name_and_the_checkouts_of_one_project_never_are() {
        let snapshot = loaded(
            &[
                (
                    "shop/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"shop\"\n"),
                ),
                (
                    "shop-wt-1/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"shop\"\n"),
                ),
                (
                    "store/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"shop\"\n"),
                ),
            ],
            &[
                repository("shop"),
                repository("shop-wt-1"),
                repository("store"),
            ],
        );
        assert_eq!(said(&snapshot), [(2, 1, Code::DuplicateName)]);
        assert!(snapshot.problems()[0].file.starts_with("store"));
        assert_eq!(placed(&tree(&snapshot)), []);
        // A checkout whose parent no project has is said at each checkout, as each file names it.
        let snapshot = loaded(
            &[
                (
                    "shop/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"shop\"\nparent = \"nowhere\"\n"),
                ),
                (
                    "shop-wt-1/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"shop\"\nparent = \"nowhere\"\n"),
                ),
            ],
            &[repository("shop"), repository("shop-wt-1")],
        );
        assert_eq!(
            said(&snapshot),
            [(3, 1, Code::UnknownParent), (3, 1, Code::UnknownParent)]
        );
    }

    #[test]
    fn a_parent_that_no_project_has_is_unknown_parent() {
        let snapshot = loaded(
            &[
                (
                    "app/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"app\"\nparent = \"nowhere\"\n"),
                ),
                (
                    "lib/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"lib\"\nparent = \"nowhere/app\"\n"),
                ),
                (
                    "top/.hive/project.toml",
                    &format!("id = \"{C}\"\nname = \"top\"\n"),
                ),
            ],
            &[repository("app"), repository("lib"), repository("top")],
        );
        assert_eq!(said(&snapshot), [(3, 1, Code::UnknownParent)]);
        assert!(!snapshot.problems()[0].message.contains("nowhere"));
        assert_eq!(placed(&tree(&snapshot)), [(id(C), "top".to_owned(), None)]);
    }

    #[test]
    fn a_cycle_is_found() {
        // A parent is named by its path, which holds the paths above it, so a circle of parents
        // always names a path that no project has: `unknown_parent`, at each file of the circle.
        let snapshot = loaded(
            &[
                (
                    "a/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"a\"\nparent = \"b\"\n"),
                ),
                (
                    "b/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"b\"\nparent = \"a\"\n"),
                ),
            ],
            &[repository("a"), repository("b")],
        );
        assert_eq!(
            said(&snapshot),
            [(3, 1, Code::UnknownParent), (3, 1, Code::UnknownParent)]
        );
        assert_eq!(placed(&tree(&snapshot)), []);
    }

    #[test]
    fn the_tree_holds_the_rules_of_the_core_and_declares_its_folders() {
        let snapshot = loaded(
            &[
                (
                    "home/projects/clients/project.toml",
                    &format!("id = \"{A}\"\n"),
                ),
                (
                    "shop/.hive/project.toml",
                    &format!(
                        "id = \"{B}\"\nname = \"shop\"\nparent = \"clients\"\n[[workspace]]\nnode = \"laptop\"\npath = \"C:/dev/shop\"\n"
                    ),
                ),
            ],
            &[home(), repository("shop")],
        );
        assert_eq!(snapshot.problems(), &[]);
        let tree = tree(&snapshot);
        assert_eq!(hive_core::spine::check_projects(&tree.projects), Ok(()));
        let declared: Vec<(ProjectId, Option<String>, String)> = declarations(&snapshot)
            .into_iter()
            .map(|one| {
                (
                    one.project,
                    one.node.map(|node| node.to_string()),
                    one.folder.as_str().to_owned(),
                )
            })
            .collect();
        assert_eq!(
            declared,
            [
                (id(B), None, "shop".to_owned()),
                (id(B), Some("laptop".to_owned()), "C:/dev/shop".to_owned()),
            ]
        );
        assert_eq!(
            project_of(&snapshot, &Origin::Root(repository("shop"))),
            Some(id(B))
        );
        assert_eq!(
            project_of(
                &snapshot,
                &Origin::Root(Root::Kept {
                    home: PathBuf::from("home"),
                    path: FilePath::new("clients").unwrap_or_else(|| unreachable!()),
                })
            ),
            Some(id(A))
        );
        assert_eq!(project_of(&snapshot, &Origin::Root(home())), None);
        assert_eq!(project_of(&snapshot, &Origin::Shipped), None);
        assert_eq!(
            kept_folder(
                std::path::Path::new("home"),
                &ProjectPath::new("clients/acme").unwrap_or_else(|| panic!("a path"))
            ),
            ["home", "projects", "clients", "acme"]
                .iter()
                .collect::<PathBuf>()
        );
    }
}
