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
//!   a name there is `account_by_name`.
//! - `handles` under `[limits]` are handles, `vault:` and names joined by `/`, where the last name
//!   may be `*` for every handle below. Any other text there is `not_a_handle`, and the problem
//!   does not repeat it.
//! - A file without `accounts`, `landscapes` or `handles` under `[limits]` restricts none of them, and an
//!   empty list would read the same, though whoever writes one most likely means that the project may
//!   use none. So an empty list of each is refused in a file that does not seal the project. One that
//!   seals it and lists none allows none, with the key or without it.
//! - A money amount is a whole number, a decimal or a decimal text of US dollars, as
//!   `Money::from_dollars` reads it.
//!
//! # Rules across files
//!
//! - Project files of one id that give one path, so the same name and the same parent, are the files
//!   of one project: those of its checkouts, as a main checkout, its worktrees and other clones, and
//!   the one that the home keeps, where the person keeps the project of a repository there. The tree
//!   holds the project once, at that path, sealed where any of them says so. Each checkout declares
//!   it, and so does each `[[workspace]]` of each, an equal one once. What a run reads of the files of its project is what its own checkout holds, since a
//!   file belongs to its root.
//! - Any other two project files of one id disagree, and so do two of one path and two ids: one of
//!   them stands, or neither does (Files that disagree). Two folders of the home always give two paths,
//!   so a project is kept in one of them at the most.
//! - A parent path that no project has is `unknown_parent`, also where a file gives it that does not
//!   stand. Such a project is left out of the tree, and so is everything below it: it is never placed at the top, where it would inherit
//!   across a seal it should be inside.
//! - A budget, a landscape or a handle that is wider than a project above allows is `wider_limit`, at its
//!   place ([`mod@crate::tree::wider`] says what is wider). The message names the nearest file
//!   above that allows less, and no value. The file loads all the same: the limits of the whole line hold, so nothing widens by it.
//! - A `[[workspace]]` on the node of the home whose folder lies on another machine than the file is
//!   `elsewhere`, a warning at its `path`. The daemon asks nothing of that folder, and compares it by
//!   its spelling. The rest of the file stands.
//! - A circle of parents cannot be written. A parent is named by its whole path, which is shorter
//!   than its child's, so the files of a circle name paths that no project has, and each is
//!   `unknown_parent`. The code `cycle` is left for a later way of naming a parent.
//!
//! # Files that disagree
//!
//! A branch that renames its project disagrees with every other checkout of it, and a session can
//! write any id and any name into the file of its own checkout. That is no reason to lose the project
//! everywhere. Of two files that disagree, one goes before the other by the first of these that tells
//! the two apart:
//!
//! 1. the file that the home keeps;
//! 2. the file of a main checkout, before those of its own worktrees. A worktree is known by the file
//!    `.git` at or above it (`crate::file`, `Lies`), and a worktree that was known stays one for as long
//!    as the registry runs (`crate::registry`, A worktree);
//! 3. the file of a folder that the person listed, before one of a folder that was only found, as the
//!    folder in which a session started. The person lists a folder with a `[[workspace]]` that names no
//!    node, in a project file that the home keeps. That counts for the project of that file and those
//!    below it: a file that gives a project elsewhere is one of a folder that was only found. A folder is
//!    listed by its own path, since nobody asks here where a link leads. A `[[workspace]]` in a file of
//!    a repository counts for nothing here, since a session could list its own folder.
//!
//! The same listing files the runs of that folder: under the project of the home's file, whatever the
//! file in the folder says, since the home is the word of the person ([`declarations`]). Where that is
//! another project than the one of the file in the folder, the file has a `name_differs` warning that
//! says so.
//!
//! A file stands where no other goes before it, and makes the project what it says. The other one is a
//! problem and nothing else: it gives the tree no project, no seal and no `[[workspace]]`, and its own
//! folder declares the project of the file that stands at the end of those that go before it. So a run
//! there is filed under that project. The problem is `duplicate_id`, or `duplicate_name` where the two
//! give one path two ids. It names the file that goes before this one, says why that one does, and says
//! whether this one gives another name, another parent or another id, without the value. It says as well
//! under which file's project a run is filed, but where a listing of the home files it elsewhere.
//!
//! The file of a main checkout goes before those of its worktrees also where it does not stand itself,
//! since another file goes before it or nothing decides about it. A worktree never has the say about a
//! project of its main checkout. So it is a problem also where it says the same as the file that stands,
//! and where no file stands, its folder declares nothing.
//!
//! Where nothing decides, as between two clones, no file stands and every project between which it is
//! open is left out of the tree. The problem is at the later file in the order of the snapshot, names
//! the first one, and has the same codes. The files of one id are chosen between first. Then the
//! projects that stand are, where two have one path.
//!
//! A file that does not stand still says otherwise. [`Tree::agreed`] gives the projects with which no
//! file that loads disagrees, nor with a project above them. What needs the word of every file, as an
//! answer in the name of the person does, has to ask for these and not for [`Tree::projects`].
//!
//! The tree's defaults, limits and seals are B27's (`crate::tree`). This module gives B27 the
//! projects with their parents found, and gives the daemon the records of `hive-core` and the
//! folders that declare each project.

mod stands;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use hive_core::account::{AccountName, Tag};
use hive_core::cost::Money;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::name::{
    HarnessName, LandscapeName, ProjectName, RoleName, SwarmName, TemplateName, WorkflowName,
};
use hive_core::place::{Spelling, System};
use hive_core::placement::Tier;
use hive_core::plan::ConnectorName;
use hive_core::spine::{Project, ProjectFields};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use self::stands::{Claim, Claims, Stands};

use crate::file::{FilePath, Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::kinds::router::{TIERS, tier_of};
use crate::place::Places;
use crate::problem::{Code, MOST_PROBLEMS, Problem, Severity};
use crate::registry::{Origin, Snapshot};
use crate::tree::wider::wider;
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
        let mut known: BTreeSet<Tag> = BTreeSet::new();
        for (index, tag) in fields.tags.into_iter().enumerate() {
            if !known.insert(tag.clone()) {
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

    /// It goes by the project files, by the roots and by which file or folder does not read
    /// ([`crate::tree::line`]), so it is kept while they are the same.
    fn check_kept(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let (tree, _, listed) = tree_of(snapshot);
        problems.extend(tree.problems);
        problems.extend(listed);
        problems.extend(wider_limits(snapshot));
        problems.extend(elsewhere(snapshot, System::here()));
    }
}

/// An error for each value of a project file that is wider than a project above allows. It holds nothing
/// back, and whoever wrote it learns that it does not count.
///
/// Of one file only the first [`MOST_PROBLEMS`] have their words, since no more are said of it
/// (`crate::problem::bounded`). A file may write thousands, and each of the others is counted alone.
fn wider_limits(snapshot: &Snapshot) -> impl Iterator<Item = Problem> {
    let mut of_file = (None, 0);
    wider(snapshot).into_iter().map(move |one| {
        // The findings of one file come one after the other.
        let is_next = of_file.0.is_some_and(|last| std::ptr::eq(last, one.file));
        of_file = (Some(one.file), if is_next { of_file.1 + 1 } else { 1 });
        if of_file.1 > MOST_PROBLEMS {
            let shown = snapshot.shown(&one.file.origin, &one.file.path);
            return Problem::error(shown.unwrap_or_default(), 1, 1, Code::WiderLimit, "");
        }
        let above = snapshot.shown(&one.above.origin, &one.above.path);
        let above = above.unwrap_or_default();
        let key = one.key;
        let message = match one.item {
            None => format!(
                "`{key}` is higher than a project above allows, in {above}, and the lowest budget of the line holds: write one that is no higher, or leave the key out"
            ),
            Some(_) => format!(
                "this entry of `{key}` goes beyond the list of a project above, in {above}, and what that list does not allow is not given here: write what it allows, or add the entry to that list"
            ),
        };
        let (file, path) = (&one.file.origin, &one.file.path);
        snapshot.problem(file, path, &one.at(), Code::WiderLimit, message)
    })
}

/// A warning for each `[[workspace]]` of a project file on the node of the home whose folder lies on
/// another machine than the file, or at a device, as far as its text tells on a node of the system
/// `system` (`hive_core::place::reach`): nobody asks for that folder, so it is known by its spelling
/// alone. A link on its way is not read here. The file loads, with everything that it says.
fn elsewhere(snapshot: &Snapshot, system: System) -> Vec<Problem> {
    let mut problems = Vec::new();
    for one in snapshot.all::<ProjectKind>() {
        let Origin::Root(root) = &one.origin else {
            continue;
        };
        let Ok(folder) = Folder::new(root.folder().display().to_string()) else {
            continue;
        };
        let file = Spelling::of(system, &folder);
        for (index, workspace) in one.definition.workspaces.iter().enumerate() {
            if workspace.node.is_some()
                || !Spelling::of(system, &workspace.path).is_elsewhere(&file)
            {
                continue;
            }
            let key = Places::key(&Places::item("workspace", index), "path");
            let at = snapshot.place(&one.origin, &one.path, &key);
            problems.push(Problem::warning(
                snapshot.shown(&one.origin, &one.path).unwrap_or_default(),
                at.line,
                at.column,
                Code::Elsewhere,
                "`path` names a folder on another machine than this file, a device, or a name that Windows reads in two ways, as one that ends in a blank: Hive asks nothing of it, and knows a session there by the spelling of its folder alone",
            ));
        }
    }
    problems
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
    /// The landscapes allowed. An empty list is refused in a project that is not sealed.
    pub landscapes: Option<Vec<LandscapeName>>,
    /// The handles allowed: handles, the last name of each may be `*`. An empty list is refused in a
    /// project that is not sealed.
    pub handles: Option<Vec<String>>,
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
    // Whether each list is written and has no entry, and what to write where it shall allow some.
    let lists = [
        (
            "accounts",
            limits.accounts.as_ref().is_some_and(Vec::is_empty),
            "name the tags of the accounts allowed",
        ),
        (
            "landscapes",
            limits.landscapes.as_ref().is_some_and(Vec::is_empty),
            "name the landscapes allowed",
        ),
        (
            "handles",
            limits.handles.as_ref().is_some_and(Vec::is_empty),
            "name the handles allowed",
        ),
    ];
    for (key, is_empty, some) in lists {
        if is_empty && !sealed {
            problems.push(file.problem(
                &Places::key("limits", key),
                Code::WrongValue,
                format!("an empty list of `{key}` restricts nothing, as no list does: leave the key out, {some}, or seal the project (`sealed = true` at the top of the file) to allow none"),
            ));
        }
    }
    let accounts_at = Places::key("limits", "accounts");
    let mut accounts = Vec::new();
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
    for (index, text) in limits.handles.iter().flatten().enumerate() {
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
        landscapes: limits.landscapes.unwrap_or_default(),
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
    /// The landscapes allowed, or none, as of the accounts.
    pub landscapes: Vec<LandscapeName>,
    /// The handles allowed, or none, as of the accounts.
    pub handles: Vec<HandlePattern>,
}

/// The projects of a snapshot with their parents found.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Tree {
    /// The records of `hive-core`, which `check_projects` holds: what the daemon gives the server
    /// of the API (B14's `World::projects`), and what a run is filed under. A file may disagree with
    /// one of them ([`Tree::agreed`]).
    pub projects: Vec<Project>,
    /// The problems of the tree: `duplicate_id`, `duplicate_name` and `unknown_parent`. The warning at a
    /// file whose folder the home lists for another project is no problem of the tree, and the check of
    /// the kind alone says it.
    pub problems: Vec<Problem>,
    /// The projects of the tree with which a file disagrees, and those below them.
    disputed: BTreeSet<ProjectId>,
}

impl Tree {
    /// The projects of the tree with which no file that loads disagrees, nor with one above them (the
    /// module doc, Files that disagree). What needs the word of every file has to ask for these:
    /// [`Tree::projects`] holds the others as well.
    pub fn agreed(&self) -> impl Iterator<Item = &Project> {
        let is_agreed = |project: &&Project| !self.disputed.contains(&project.id);
        self.projects.iter().filter(is_agreed)
    }
}

/// The tree of a snapshot's projects, by the rules across files of the module doc.
pub fn tree(snapshot: &Snapshot) -> Tree {
    tree_of(snapshot).0
}

/// The tree of a snapshot's projects, with what came of each of its project files, and a warning at each
/// file whose folder the home lists for another project than its own.
fn tree_of(snapshot: &Snapshot) -> (Tree, Stands, Vec<Problem>) {
    let loaded = snapshot.all::<ProjectKind>();
    let claims = Claims::of(snapshot);
    let stands = stands::of(&claims);
    let mut tree = Tree::default();
    let mut problems: Vec<(usize, Problem)> = Vec::new();
    // A parent is placed before its children, since its path is shorter.
    let mut order: Vec<&Vec<usize>> = stands.projects.iter().collect();
    order.sort_by_key(|files| claims.files[files[0]].path.names().len());
    let mut placed: BTreeMap<&ProjectPath, ProjectId> = BTreeMap::new();
    let mut projects: Vec<(usize, Project)> = Vec::new();
    for files in order {
        let own = &claims.files[files[0]];
        let above = own.path.parent();
        let parent = above.as_ref().and_then(|above| placed.get(above).copied());
        if let (Some(above), None) = (&above, parent) {
            // A parent in error leaves its children out, and its problem is said already.
            let is_said = |file: &usize| stands.under[*file].is_none();
            if !claims.at_path(above).iter().any(is_said) {
                problems.extend(files.iter().map(|file| {
                    let one = loaded[*file];
                    let problem = snapshot.problem(
                        &one.origin,
                        &one.path,
                        "parent",
                        Code::UnknownParent,
                        "no project file that loads and stands declares the parent of this project, so it is left out of the tree with everything below it",
                    );
                    (*file, problem)
                }));
            }
            continue;
        }
        let record = Project::new(ProjectFields {
            id: own.id,
            name: own.path.name().clone(),
            parent,
            sealed: files.iter().any(|file| loaded[*file].definition.sealed),
        });
        let Ok(record) = record else {
            continue;
        };
        placed.insert(own.path, own.id);
        projects.push((files[0], record));
        if parent.is_some_and(|parent| tree.disputed.contains(&parent))
            || claims.is_disputed(files[0])
        {
            tree.disputed.insert(own.id);
        }
    }
    let shown = |file: usize| {
        let one = loaded[file];
        snapshot.shown(&one.origin, &one.path).unwrap_or_default()
    };
    let is_placed = |file: &usize| {
        let file = &claims.files[*file];
        placed.get(file.path) == Some(&file.id)
    };
    // The file of the home whose listing says where a run in the folder of a file is filed: the first,
    // as in [`declarations`].
    let listed_by = |file: usize| claims.listings(file).iter().copied().find(is_placed);
    let mut listed: Vec<Problem> = Vec::new();
    for (file, one) in loaded.iter().enumerate() {
        let own = &claims.files[file];
        let by = listed_by(file);
        if let Some(by) = by.filter(|by| claims.files[*by].id != own.id) {
            let message = format!(
                "the home lists this folder for another project, in {}, so a run in this folder is filed under that one and not under the project of this file",
                shown(by)
            );
            let problem =
                snapshot.problem(&one.origin, &one.path, "name", Code::NameDiffers, message);
            listed.push(Problem {
                severity: Severity::Warning,
                ..problem
            });
        }
        let (other, message) = match (stands.under[file], stands.beside[file]) {
            (Some(over), _) => {
                let end = stands.over(file).filter(is_placed);
                let id = |file: usize| claims.files[file].id;
                let filed = match (end, by) {
                    // The warning at this file says where the listing of the home files a run.
                    (end, Some(by)) if end.map(id) != Some(id(by)) => String::new(),
                    (Some(end), _) if end == over => {
                        ": a run in this folder is filed under the project of that file".to_owned()
                    }
                    (Some(end), _) => format!(
                        ": that file gives way too, and a run in this folder is filed under the project of {}",
                        shown(end)
                    ),
                    (None, _) => {
                        ": that file makes no project of the tree either, so a run in this folder is filed under neither"
                            .to_owned()
                    }
                };
                let gives_way = gives_way(own, &claims.files[over], shown(over));
                (over, format!("{gives_way}{filed}"))
            }
            (None, Some(first)) => (first, undecided(own, &claims.files[first], shown(first))),
            (None, None) => continue,
        };
        let (at, code) = if own.id == claims.files[other].id {
            ("id", Code::DuplicateId)
        } else {
            ("name", Code::DuplicateName)
        };
        problems.push((
            file,
            snapshot.problem(&one.origin, &one.path, at, code, message),
        ));
    }
    projects.sort_by_key(|(file, _)| *file);
    problems.sort_by_key(|(file, _)| *file);
    tree.projects = projects.into_iter().map(|(_, project)| project).collect();
    tree.problems = problems.into_iter().map(|(_, problem)| problem).collect();
    (tree, stands, listed)
}

/// What is said at a file before which another goes, which is shown as `shown`.
fn gives_way(own: &Claim<'_>, over: &Claim<'_>, shown: &str) -> String {
    let why = if over.kept {
        "is kept in the home"
    } else if own.gives_way_to(over) {
        "is one of the main checkout of this worktree"
    } else {
        "lies in a folder that the home lists for this project or one above it"
    };
    let name = own.path.name() != over.path.name();
    let parent = own.path.parent() != over.path.parent();
    let otherwise = match (own.id == over.id, name, parent) {
        (false, _, _) => "gives the path of that project another id",
        (true, true, true) => "gives the project another name and another parent",
        (true, true, false) => "gives the project another name",
        // Two files that say the same do not disagree.
        (true, false, _) => "gives the project another parent",
    };
    format!("the project file {shown} {why} and goes before this one, which {otherwise}")
}

/// What is said at a file that disagrees with an earlier one, which is shown as `shown`, where nothing
/// decides between the two.
fn undecided(own: &Claim<'_>, first: &Claim<'_>, shown: &str) -> String {
    let why = if own.id != first.id {
        "declares a project of this path too, and a path names one project"
    } else if own.kept && first.kept {
        "declares this id too, and the home keeps a project in one folder"
    } else {
        "declares this id with another name or parent, and the checkouts of one project agree on its name and its parent"
    };
    format!("the project file {shown} {why}")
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

/// Every folder that declares a project of the tree, each equal one once: first each `[[workspace]]` of
/// the files that the home keeps, and then each checkout of a repository with each `[[workspace]]` of
/// its file, both in the order of the snapshot. So the first that names a folder is the word of the
/// person where the home lists it, whatever the file in it says and wherever the home lies. A file that
/// does not stand declares its own folder alone, for the project of the file that stands at the end of
/// those that go before it (the module doc, Files that disagree). The daemon resolves and spells each
/// with the node's rules (B09's `place`) and compares the keys.
pub fn declarations(snapshot: &Snapshot) -> Vec<Declaration> {
    let (tree, stands, _) = tree_of(snapshot);
    let placed: BTreeSet<ProjectId> = tree.projects.iter().map(|project| project.id).collect();
    let loaded = snapshot.all::<ProjectKind>();
    let mut declarations: Vec<Declaration> = Vec::new();
    let mut declare = |declaration: Declaration| {
        if !declarations.contains(&declaration) {
            declarations.push(declaration);
        }
    };
    let (home, rest): (Vec<_>, Vec<_>) = (loaded.iter().enumerate())
        .partition(|(_, one)| matches!(one.origin, Origin::Root(Root::Kept { .. })));
    for (file, one) in home.into_iter().chain(rest) {
        let project = stands.over(file).map(|over| loaded[over].definition.id);
        let Some(project) = project.filter(|project| placed.contains(project)) else {
            continue;
        };
        if let Origin::Root(Root::Repository(checkout)) = &one.origin
            && let Ok(folder) = Folder::new(checkout.display().to_string())
        {
            declare(Declaration {
                project,
                node: None,
                folder,
            });
        }
        if stands.under[file].is_some() {
            continue;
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
/// root declares, where it loaded, also where that file does not stand and names a project that the
/// tree does not hold. A file of the home or a shipped file has none. The router (B19)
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
    fn an_empty_list_of_the_limits_is_refused_unless_the_project_is_sealed() {
        const KEYS: [(&str, &str); 3] = [
            ("accounts", "tag:work"),
            ("landscapes", "lab"),
            ("handles", "vault:shop/*"),
        ];
        for (key, entry) in KEYS {
            let limits = format!("[limits]\n{key} = []\n");
            for (rest, problems) in [
                (limits.clone(), vec![(4, 1, Code::WrongValue)]),
                (
                    format!("sealed = false\n{limits}"),
                    vec![(5, 1, Code::WrongValue)],
                ),
                (
                    format!("limits = {{ {key} = [] }}\n"),
                    vec![(3, 12, Code::WrongValue)],
                ),
                // A sealed project that lists none may use none, so the two say the same.
                (format!("sealed = true\n{limits}"), vec![]),
                ("sealed = true\n".to_owned(), vec![]),
                ("[limits]\n".to_owned(), vec![]),
                (format!("[limits]\n{key} = [\"{entry}\"]\n"), vec![]),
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
                    for problem in snapshot.problems() {
                        let named =
                            KEYS.map(|(key, _)| problem.message.contains(&format!("`{key}`")));
                        assert_eq!(named, KEYS.map(|(one, _)| one == key), "{problem}");
                        // What to write instead.
                        for way in ["leave the key out", " allowed, ", "`sealed = true`"] {
                            assert!(problem.message.contains(way), "{problem}: {way}");
                        }
                    }
                }
            }
        }
        // Each is said, so that a person mends them in one go.
        let all = format!(
            "id = \"{A}\"\nname = \"app\"\n[limits]\nhandles = []\nlandscapes = []\naccounts = []\n"
        );
        let snapshot = loaded(&[("app/.hive/project.toml", &all)], &[repository("app")]);
        let mut lines: Vec<u32> = said(&snapshot)
            .into_iter()
            .map(|(line, _, _)| line)
            .collect();
        lines.sort_unstable();
        assert_eq!(lines, [4, 5, 6]);
    }

    /// The home keeps `top` with these limits, and a repository declares `top/shop` with a text of its own.
    fn below_the_top(shop: &str) -> Snapshot {
        const TOP: &str = "[limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = 80\nlandscapes = [\"lab\"]\nhandles = [\"vault:own/*\"]\naccounts = [\"tag:own\"]\n";
        loaded(
            &[
                (
                    "home/projects/top/project.toml",
                    &format!("id = \"{A}\"\n{TOP}"),
                ),
                (
                    "shop/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"shop\"\nparent = \"top\"\n{shop}"),
                ),
            ],
            &[home(), repository("shop")],
        )
    }

    #[test]
    fn a_limit_that_is_wider_than_one_above_is_an_error_at_its_value_and_the_file_loads() {
        let snapshot = below_the_top(
            "[limits]\nbudget_per_run_usd = 41\nbudget_per_day_usd = 97\nlandscapes = [\"lab\", \"client\"]\nhandles = [\"vault:own/a\", \"vault:else/*\"]\naccounts = [\"tag:other\"]\n",
        );
        assert_eq!(
            said(&snapshot),
            [
                (5, 1, Code::WiderLimit),
                (6, 1, Code::WiderLimit),
                (7, 22, Code::WiderLimit),
                (8, 27, Code::WiderLimit),
            ]
        );
        let folders = ["home", "projects", "top", "project.toml"];
        let above = folders.iter().collect::<PathBuf>().display().to_string();
        // What counts in its place, and what the person can write.
        let budget = ["the lowest budget of the line holds", "leave the key out"];
        let entry = ["is not given here", "add the entry to that list"];
        let said = [
            ("budget_per_run_usd", budget),
            ("budget_per_day_usd", budget),
            ("landscapes", entry),
            ("handles", entry),
        ];
        for (problem, (key, words)) in snapshot.problems().iter().zip(said) {
            for words in words {
                assert!(problem.message.contains(words), "{problem}");
            }
            assert!(problem.file.starts_with("shop"), "{problem}");
            assert_eq!(problem.severity, Severity::Error);
            assert!(problem.message.contains(&format!("`{key}`")), "{problem}");
            assert!(problem.message.contains(&above), "{problem}");
            // No value of either file.
            for value in ["41", "97", "40", "80", "client", "else", "own"] {
                assert!(!problem.message.contains(value), "{problem}");
            }
        }
        // The file loads with all that it says, and nothing is left out of the tree.
        let shop = project(&snapshot, repository("shop"));
        assert_eq!(shop.limits.budget_per_run, Money::from_dollars("41").ok());
        assert_eq!(shop.limits.handles.len(), 2);
        assert_eq!(tree(&snapshot).agreed().count(), 2);
    }

    #[test]
    fn a_limit_as_tight_as_those_above_is_no_error_and_a_budget_crosses_a_seal() {
        let tight = "[limits]\nbudget_per_run_usd = 40\nbudget_per_day_usd = 1\nlandscapes = [\"lab\"]\nhandles = [\"vault:own/a\"]\n";
        for text in ["", tight] {
            assert_eq!(below_the_top(text).problems(), &[], "{text}");
        }
        // A project that the home seals may list what it needs, and may not raise a budget.
        let snapshot = loaded(
            &[
                (
                    "home/projects/top/project.toml",
                    &format!(
                        "id = \"{A}\"\n[limits]\nbudget_per_day_usd = 80\nhandles = [\"vault:own/*\"]\nlandscapes = [\"lab\"]\n"
                    ),
                ),
                (
                    "home/projects/top/shut/project.toml",
                    &format!(
                        "id = \"{B}\"\nsealed = true\n[limits]\nhandles = [\"vault:shut/*\"]\nlandscapes = [\"client\"]\nbudget_per_day_usd = 81\n"
                    ),
                ),
            ],
            &[home()],
        );
        assert_eq!(said(&snapshot), [(6, 1, Code::WiderLimit)]);
    }

    /// A file that has more of them than are said takes the words of no other file.
    #[test]
    fn each_file_has_the_words_of_its_own_limits_that_are_wider() {
        let many: Vec<String> = (0..150).map(|n| format!("\"vault:else/n{n}\"")).collect();
        let shop = |id: &str, handles: &str| {
            format!(
                "id = \"{id}\"\nname = \"shop\"\nparent = \"top\"\n[limits]\nhandles = [{handles}]\n"
            )
        };
        let top = format!("id = \"{A}\"\n[limits]\nhandles = [\"vault:own/*\"]\n");
        let snapshot = loaded(
            &[
                ("home/projects/top/project.toml", &top),
                ("shop/.hive/project.toml", &shop(B, &many.join(", "))),
                (
                    "tree/.hive/project.toml",
                    &shop(B, "\"vault:else/a\", \"vault:else/b\""),
                ),
            ],
            &[home(), repository("shop"), repository("tree")],
        );
        let of = |folder: &str| {
            let problems = snapshot.problems().iter();
            let of_file = problems.filter(|one| one.file.starts_with(folder));
            let words = of_file.map(|one| one.message.contains("add the entry to that list"));
            words.collect::<Vec<_>>()
        };
        assert_eq!(of("tree"), [true, true]);
        let shop = of("shop");
        assert_eq!(
            (shop.len(), shop.iter().filter(|has| **has).count()),
            (101, 100)
        );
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
    fn the_file_of_the_home_stands_over_one_of_a_repository_with_its_id() {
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
        assert!(problem.message.contains("is kept in the home"), "{problem}");
        assert!(
            problem.message.contains("gives the project another parent"),
            "what it says otherwise: {problem}"
        );
        assert_eq!(
            placed(&tree(&snapshot)),
            [
                (id(A), "tools".to_owned(), None),
                (id(B), "web".to_owned(), Some(id(A)))
            ]
        );
        assert_eq!(declared(&snapshot), [(id(B), None, "web".to_owned())]);
        // One that says the same is a file of the project too, and seals it where the home does not.
        let snapshot = loaded(
            &[
                ("home/projects/web/project.toml", &format!("id = \"{B}\"\n")),
                (
                    "web/.hive/project.toml",
                    &format!("id = \"{B}\"\nname = \"web\"\nsealed = true\n"),
                ),
            ],
            &[home(), repository("web")],
        );
        assert_eq!(said(&snapshot), []);
        let of_both = tree(&snapshot);
        assert_eq!(placed(&of_both), [(id(B), "web".to_owned(), None)]);
        assert_eq!(
            of_both.agreed().map(|one| one.sealed).collect::<Vec<_>>(),
            [true]
        );
        assert_eq!(declared(&snapshot), [(id(B), None, "web".to_owned())]);
        // Two folders of the home with one id: neither stands, and no more does a file that says what one
        // of them does. It is said once, at the second of the two.
        let snapshot = loaded(
            &[
                ("home/projects/app/project.toml", &format!("id = \"{A}\"\n")),
                ("home/projects/web/project.toml", &format!("id = \"{A}\"\n")),
                (
                    "web/.hive/project.toml",
                    &format!("id = \"{A}\"\nname = \"app\"\n"),
                ),
            ],
            &[home(), repository("web")],
        );
        assert_eq!(said(&snapshot), [(1, 1, Code::DuplicateId)]);
        let problem = &snapshot.problems()[0];
        assert!(problem.file.starts_with("home"), "{problem}");
        let words = &problem.message;
        assert!(
            words.contains("the home keeps a project in one folder"),
            "{words}"
        );
        assert_eq!(placed(&tree(&snapshot)), []);
        assert_eq!(declared(&snapshot), []);
    }

    #[test]
    fn the_file_of_the_home_stands_over_one_of_a_repository_with_its_path() {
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
        assert_eq!(placed(&tree(&snapshot)), [(id(A), "web".to_owned(), None)]);
        assert_eq!(declared(&snapshot), [(id(A), None, "web".to_owned())]);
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

    /// A workspace on another machine than its project file is said at its `path`, as a warning that
    /// repeats nothing of the file, and the file loads whole.
    #[test]
    fn a_workspace_on_another_machine_than_its_file_is_said_at_its_path() {
        let text = |paths: &[&str]| {
            let named = paths
                .iter()
                .map(|path| format!("[[workspace]]\npath = '{path}'\n"));
            let named: String = named.collect();
            format!(
                "id = \"{A}\"\nname = \"shop\"\n{named}[[workspace]]\nnode = \"laptop\"\npath = '{}'\n",
                paths[0]
            )
        };
        for (system, checkout, paths, found) in [
            (
                System::Windows,
                r"C:\work\shop",
                [
                    r"\\cedar\work\shop",
                    r"D:\shop",
                    "//cedar/work/shop",
                    r"\\?\UNC\cedar\work",
                    "shop",
                    r"D:\shop ",
                ],
                &[4, 8, 10, 14][..],
            ),
            (
                System::Windows,
                r"\\cedar\work\main",
                [
                    r"\\cedar\work\shop",
                    r"D:\shop",
                    r"\\cedar\home\shop",
                    r"\\wsl$\one\srv",
                    r"C:\NUL",
                    r"D:\shop.",
                ],
                &[8, 12],
            ),
            (
                System::Linux,
                "/work/main",
                [
                    "/net/cedar/shop",
                    "/work/shop",
                    r"\\cedar\work\shop",
                    "/srv/../net/cedar",
                    "/net",
                    "/srv/shop ",
                ],
                &[4, 10],
            ),
        ] {
            let files = Memory::new();
            let file = PathBuf::from(checkout).join(".hive").join(PROJECT_FILE);
            files.write(&file, text(&paths).as_bytes());
            let root = repository(checkout);
            let snapshot = load(
                &Kinds::new().with(ProjectKind),
                std::slice::from_ref(&root),
                &files,
            );
            let said = elsewhere(&snapshot, system);
            let lines: Vec<u32> = said.iter().map(|problem| problem.line).collect();
            assert_eq!(lines, found, "{checkout}: {said:?}");
            for problem in &said {
                assert_eq!(problem.severity, crate::problem::Severity::Warning);
                assert_eq!(problem.code, Code::Elsewhere);
                let repeats = ["cedar", "work", "NUL"]
                    .iter()
                    .any(|text| problem.message.contains(text));
                assert!(!repeats, "{problem:?} repeats the file");
            }
            assert_eq!(project(&snapshot, root).workspaces.len(), paths.len() + 1);
            if system == System::here() {
                let checked: Vec<Problem> = snapshot.problems().to_vec();
                assert_eq!(checked, said, "the check of the kind says them");
            }
        }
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
