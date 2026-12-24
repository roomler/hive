//! What holds for a project, and which file each value comes from: what `hive project show` prints.
//!
//! - A **default** is replaced by the nearest project that names it: the swarm and the harness each by
//!   itself, the tier of each role by itself, and each list whole. No default crosses a seal, so none
//!   is taken from above the nearest project that any of its files seals. None is taken from a project
//!   above that the home does not keep, nor from past it: whoever writes a repository could else switch
//!   on a connector for a project of the person. An empty list reads as no list, so what a project above
//!   puts on offer is not switched off by one.
//! - A **list** of `[limits]` tightens. Each one of handles and of landscapes up to the nearest seal of
//!   the home holds, by the rule of [`super::seal`]. A project that the home does not keep is given no
//!   handle and no landscape, which is an empty list at its `id`, whatever list it writes.
//! - A list of **accounts** holds up to the nearest project that each of its loaded files seals, by the
//!   rule of the router (`hive_router::enforce::files`), which is the one that is enforced. The command
//!   line sees both crates, and a test there holds the lists shown here against the router's.
//! - A **budget** tightens too, and crosses every seal. Each one of the line holds, and the least
//!   binds. `budget_per_day_usd` of a project above is spent by everything below it together, so the
//!   least of them is the most that a day of this project can cost, and not what is left for it.
//!
//! Of a project with several files, the defaults are those of the file that the home keeps, and then
//! those of the checkout that is asked about, or else of the first in the order of the snapshot. Its
//! limits are those of every loaded file, as [`super::line`](mod@super::line) says.
//!
//! The lists are those of the line, whatever folder the work runs in. [`super::seal::grants`] may refuse
//! the work besides, for its folder or for a file of the home that did not load, so whoever shows the
//! lists shows that answer beside them.

use hive_core::cost::Money;
use hive_core::id::ProjectId;
use hive_core::name::{
    HarnessName, LandscapeName, RoleName, SwarmName, TemplateName, WorkflowName,
};
use hive_core::placement::Tier;
use hive_core::plan::ConnectorName;

use super::line::{Level, NotKnown, is_kept, line};
use crate::kind::Loaded;
use crate::kinds::project::{
    AccountSelector, DefaultsDefinition, HandlePattern, LimitsDefinition, ProjectDefinition,
    ProjectPath,
};
use crate::place::Places;
use crate::registry::{Origin, Snapshot};
use crate::value::PlainName;

/// Where a value is written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Source {
    /// The path of the project whose file it is.
    pub project: ProjectPath,
    /// The file, as a problem names it.
    pub file: String,
    /// The line of the value.
    pub line: u32,
}

/// A value and where it is written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sourced<T> {
    /// The value.
    pub value: T,
    /// Where it is written.
    pub source: Source,
}

/// What holds for one project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    /// The project.
    pub project: ProjectId,
    /// Its path in the tree.
    pub path: ProjectPath,
    /// The nearest project at or above it past which no default, no handle, no landscape and no content
    /// is handed down, where one stands.
    pub edge: Option<Edge>,
    /// What it replaces or takes from above.
    pub defaults: Defaults,
    /// What holds it.
    pub limits: Limits,
}

/// A project past which nothing is handed down.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Edge {
    /// A file seals it, at this place.
    Sealed(Source),
    /// The home does not keep it, and this file declares it.
    NotKept(Source),
}

/// The defaults that hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Defaults {
    /// The swarm to use.
    pub swarm: Option<Sourced<SwarmName>>,
    /// The harness to use where no rule names one.
    pub harness: Option<Sourced<HarnessName>>,
    /// The tier of each role, by the name of the role.
    pub tiers: Vec<(RoleName, Sourced<Tier>)>,
    /// The roles on offer.
    pub roles: Option<Sourced<Vec<RoleName>>>,
    /// The workflows on offer.
    pub workflows: Option<Sourced<Vec<WorkflowName>>>,
    /// The templates on offer.
    pub templates: Option<Sourced<Vec<TemplateName>>>,
    /// The connectors switched on.
    pub connectors: Option<Sourced<Vec<ConnectorName>>>,
    /// The skills on offer.
    pub skills: Option<Sourced<Vec<PlainName>>>,
}

/// The limits that hold. Of a list, what is used has to be on each one given here, and an empty one
/// lets nothing through: it is that of a file that seals its project and has no list or an empty one, or
/// that of a project that the home does not keep.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Limits {
    /// Each cap of a run, the least first.
    pub budget_per_run: Vec<Sourced<Money>>,
    /// Each cap of a day, the least first.
    pub budget_per_day: Vec<Sourced<Money>>,
    /// Each list of accounts, the nearest first.
    pub accounts: Vec<Sourced<Vec<AccountSelector>>>,
    /// Each list of landscapes, the nearest first.
    pub landscapes: Vec<Sourced<Vec<LandscapeName>>>,
    /// Each list of handles, the nearest first.
    pub handles: Vec<Sourced<Vec<HandlePattern>>>,
}

/// What holds for `project`. `own` is the checkout whose defaults are shown.
///
/// # Errors
///
/// Where the line of the project is not known.
pub fn settings(
    snapshot: &Snapshot,
    project: ProjectId,
    own: Option<&Origin>,
) -> Result<Settings, NotKnown> {
    let of = Line {
        snapshot,
        own,
        levels: line(snapshot, project)?,
    };
    let edge = of.levels.iter().find(|level| level.is_edge());
    let edge = edge.and_then(|level| {
        let mut files = level.files.iter();
        if level.is_kept() {
            let sealed = files.find(|file| file.definition.sealed)?;
            Some(Edge::Sealed(of.source(level, sealed, "sealed")))
        } else {
            let first = files.next()?;
            Some(Edge::NotKept(of.source(level, first, "id")))
        }
    });
    Ok(Settings {
        project,
        path: of.levels[0].path.clone(),
        edge,
        defaults: Defaults {
            swarm: of.nearest("swarm", |defaults| defaults.swarm.clone()),
            harness: of.nearest("harness", |defaults| defaults.harness.clone()),
            tiers: of.tiers(),
            roles: of.nearest("roles", |defaults| listed(&defaults.roles)),
            workflows: of.nearest("workflows", |defaults| listed(&defaults.workflows)),
            templates: of.nearest("templates", |defaults| listed(&defaults.templates)),
            connectors: of.nearest("connectors", |defaults| listed(&defaults.connectors)),
            skills: of.nearest("skills", |defaults| listed(&defaults.skills)),
        },
        limits: Limits {
            budget_per_run: of.caps("budget_per_run_usd", |limits| limits.budget_per_run),
            budget_per_day: of.caps("budget_per_day_usd", |limits| limits.budget_per_day),
            accounts: of.lists("accounts", true, |limits| &limits.accounts),
            landscapes: of.lists("landscapes", false, |limits| &limits.landscapes),
            handles: of.lists("handles", false, |limits| &limits.handles),
        },
    })
}

/// A list, or `None` where it is empty: a file without a list has an empty one.
fn listed<T: Clone>(list: &[T]) -> Option<Vec<T>> {
    (!list.is_empty()).then(|| list.to_vec())
}

/// The line that the values are read from.
struct Line<'a> {
    snapshot: &'a Snapshot,
    own: Option<&'a Origin>,
    /// One at least.
    levels: Vec<Level<'a>>,
}

impl<'a> Line<'a> {
    /// Where a key of a file of a level is written.
    fn source(&self, level: &Level<'_>, file: &Loaded<ProjectDefinition>, key: &str) -> Source {
        let shown = self.snapshot.shown(&file.origin, &file.path);
        Source {
            project: level.path.clone(),
            file: shown.unwrap_or_default().to_owned(),
            line: self.snapshot.place(&file.origin, &file.path, key).line,
        }
    }

    /// Whether a file writes a key of its `[limits]`: a key that it does not write has the place of the
    /// table.
    fn has(&self, file: &Loaded<ProjectDefinition>, key: &str) -> bool {
        let place = |key: &str| self.snapshot.place(&file.origin, &file.path, key);
        place(key) != place("limits")
    }

    /// The projects whose defaults reach this one, up to and with the nearest that is sealed or up to the
    /// nearest above that the home does not keep, each with the files that its defaults are read from: the
    /// one that the home keeps, and then the one of a checkout.
    fn defaults(&self) -> impl Iterator<Item = (&Level<'a>, &'a Loaded<ProjectDefinition>)> {
        let edge = self.levels.iter().position(Level::is_edge);
        let reach = edge.map_or(self.levels.len(), |edge| {
            // Of the project itself its own files say it, whoever keeps it.
            let is_given = edge == 0 || self.levels[edge].is_kept();
            edge + usize::from(is_given)
        });
        self.levels[..reach].iter().flat_map(|level| {
            let files = level.files.iter().copied();
            let (kept, checkouts): (Vec<_>, Vec<_>) = files.partition(|file| is_kept(&file.origin));
            let is_own = |file: &&&Loaded<ProjectDefinition>| Some(&file.origin) == self.own;
            let own = checkouts.iter().find(is_own).or(checkouts.first()).copied();
            kept.into_iter().chain(own).map(move |file| (level, file))
        })
    }

    /// The nearest value of a default.
    fn nearest<T>(
        &self,
        key: &str,
        of: impl Fn(&DefaultsDefinition) -> Option<T>,
    ) -> Option<Sourced<T>> {
        self.defaults().find_map(|(level, file)| {
            Some(Sourced {
                value: of(&file.definition.defaults)?,
                source: self.source(level, file, &Places::key("defaults", key)),
            })
        })
    }

    /// The nearest tier of each role.
    fn tiers(&self) -> Vec<(RoleName, Sourced<Tier>)> {
        let above = Places::key("defaults", "tiers");
        let mut tiers: Vec<(RoleName, Sourced<Tier>)> = Vec::new();
        for (level, file) in self.defaults() {
            for (role, tier) in &file.definition.defaults.tiers {
                if !tiers.iter().any(|(named, _)| named == role) {
                    let source = self.source(level, file, &Places::key(&above, role.as_str()));
                    let value = *tier;
                    tiers.push((role.clone(), Sourced { value, source }));
                }
            }
        }
        tiers.sort_by(|(one, _), (other, _)| one.cmp(other));
        tiers
    }

    /// Each cap of the line, the least first, and of two equal ones the nearest.
    fn caps(&self, key: &str, of: fn(&LimitsDefinition) -> Option<Money>) -> Vec<Sourced<Money>> {
        let mut caps = Vec::new();
        for level in &self.levels {
            for file in &level.files {
                if let Some(value) = of(&file.definition.limits) {
                    let source = self.source(level, file, &Places::key("limits", key));
                    caps.push(Sourced { value, source });
                }
            }
        }
        caps.sort_by_key(|cap| cap.value);
        caps
    }

    /// Each list that reaches the project: of accounts by the rule of the router, and of the others by
    /// that of [`super::seal`].
    fn lists<T: Clone>(
        &self,
        key: &str,
        of_accounts: bool,
        of: fn(&LimitsDefinition) -> &Vec<T>,
    ) -> Vec<Sourced<Vec<T>>> {
        let seals = match of_accounts {
            true => Level::is_sealed_by_every_file,
            false => Level::is_sealed_by_the_home,
        };
        let edge = self.levels.iter().position(seals);
        let reach = edge.map_or(self.levels.len(), |edge| edge + 1);
        let mut lists = Vec::new();
        let is_kept_past = |level: &&Level<'_>| of_accounts || level.is_kept();
        let past = self.levels[reach..]
            .iter()
            .find(|level| !is_kept_past(level));
        for level in self.levels[..reach].iter().chain(past) {
            for file in &level.files {
                let mut value = of(&file.definition.limits).clone();
                let listed = Places::key("limits", key);
                let key = if !of_accounts && !level.is_kept() {
                    value.clear();
                    "id".to_owned()
                } else if !value.is_empty() || file.definition.sealed && self.has(file, &listed) {
                    listed
                } else if file.definition.sealed {
                    "sealed".to_owned()
                } else {
                    continue;
                };
                let source = self.source(level, file, &key);
                lists.push(Sourced { value, source });
            }
        }
        lists
    }
}

#[cfg(test)]
mod tests;
