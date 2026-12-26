//! The swarm file: `swarms/<name>.yaml` in a project's folder and in the home.
//!
//! ```yaml
//! # .hive/swarms/feature-delivery.yaml
//! name: feature-delivery
//! coordinator: { role: coordinator }
//! workers:
//!   - { role: researcher, max: 3, hosting: in-session }
//!   - { role: developer, max: 3, hosting: own-session, isolation: worktree }
//! verify:
//!   - { role: reviewer, on: developer.done, harness: other-family }
//! limits: { depth: 2, concurrent: 5, workers: 40, budget_usd: 40, wall_clock: 8h }
//! messages: { waiting: 20, exchanged: 10 }
//! ```
//!
//! # Rules of one file
//!
//! - The file's stem is the name of the swarm. `name` may be left out, and where it is written it equals the
//!   stem, or the file is `name_differs`.
//! - `workers` names each role that may take part, once, with `max`, the most of them at once, which has no
//!   default. `hosting` is that of a role file. `isolation: worktree` gives each worker of the role a
//!   worktree of its own, which only a worker with a session of its own can have.
//! - `verify` names who checks the work of a role when a worker of it says that it is done: `on` is
//!   `<role>.done`, for a role of `workers` with a session of its own. No role checks itself.
//! - A key with nothing behind it is a key left out.
//! - `limits` bound the whole run. What a file leaves out has a default, but for the budget: a run without
//!   any is not started. Whatever a file says, no run goes deeper than [`DEPTH_MOST`], has more than
//!   [`CONCURRENT_MOST`] workers at once or starts more than [`WORKERS_MOST`].
//!
//! # Across files
//!
//! A role that may write, in a session of its own and without `isolation`, works in the folder of the
//! coordinator, beside it and beside its own kind. That is a warning. So is a role without a file, since
//! nothing says what its workers may change, and a `max` above `limits.concurrent`, which is never reached.
//!
//! A swarm of a project replaces the swarm of one name of the installation. Hive ships none.

use std::collections::BTreeMap;

use hive_core::cost::Money;
use hive_core::event::tool::ToolClass;
use hive_core::name::{HarnessName, RoleName, SwarmName};
use hive_core::spine::Hosting;
use hive_core::time::Duration;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::file::{Root, Scope};
use crate::format::Format;
use crate::kind::{FileOf, Kind, Layout, Pattern};
use crate::kinds::role::{HostingWord, RoleDefinition, RoleKind};
use crate::kinds::rules::limit_of;
use crate::place::Places;
use crate::problem::{Code, Problem};
use crate::registry::{Near, Origin, Snapshot};
use crate::value::Amount;

mod shape;

/// The deepest that any run may go, whatever its definition says.
pub const DEPTH_MOST: u32 = 4;

/// The most workers at once of any run.
pub const CONCURRENT_MOST: u32 = 16;

/// The most workers that any run starts over its whole life.
pub const WORKERS_MOST: u32 = 200;

/// The longest that any run may start new workers: thirty days, in milliseconds.
pub const WALL_CLOCK_MOST: u64 = 30 * 24 * 3_600_000;

/// The most that a file may set for a bound of the messages.
pub const MESSAGES_MOST: u32 = 100;

/// What holds where a file writes no `depth`: the coordinator starts workers, and each of them may start
/// some.
const DEPTH: u32 = 2;

/// What holds where a file writes no `concurrent`.
const CONCURRENT: u32 = 3;

/// What holds where a file writes no `workers`.
const WORKERS: u32 = 40;

/// What holds where a file writes no `wall_clock`: eight hours.
const WALL_CLOCK: &str = "8h";

/// The kind of the swarm file.
#[derive(Clone, Copy, Debug, Default)]
pub struct SwarmKind;

/// The patterns of the swarm file.
const PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "swarms/*.yaml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "swarms/*.yaml",
    },
];

/// The swarm file as it is written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwarmFile {
    /// The name of the swarm, which equals the file's stem.
    #[serde(default, deserialize_with = "shape::name")]
    pub name: Option<SwarmName>,
    /// One line on what it is for.
    #[serde(default, deserialize_with = "shape::description")]
    pub description: Option<String>,
    /// The agent that plans, hands out the work and brings it together.
    #[serde(deserialize_with = "shape::coordinator")]
    pub coordinator: CoordinatorEntry,
    /// The roles that may take part, each once.
    #[serde(deserialize_with = "shape::workers")]
    #[schemars(length(min = 1))]
    pub workers: Vec<WorkerEntry>,
    /// Who checks whose work.
    #[serde(default, deserialize_with = "shape::verify")]
    #[schemars(with = "Option<Vec<VerifyEntry>>")]
    pub verify: Vec<VerifyEntry>,
    /// The limits of the whole run.
    #[serde(default, deserialize_with = "shape::limits")]
    #[schemars(with = "Option<LimitsEntry>")]
    pub limits: LimitsEntry,
    /// The bounds of the messages between its agents.
    #[serde(default, deserialize_with = "shape::messages")]
    #[schemars(with = "Option<MessagesEntry>")]
    pub messages: MessagesEntry,
}

/// The coordinator as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoordinatorEntry {
    /// Its role.
    #[serde(deserialize_with = "shape::role")]
    pub role: RoleName,
}

/// A role of the workers as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerEntry {
    /// The role.
    #[serde(deserialize_with = "shape::role")]
    pub role: RoleName,
    /// The most workers of the role at once.
    #[serde(deserialize_with = "shape::max")]
    #[schemars(range(min = 1, max = CONCURRENT_MOST))]
    pub max: u32,
    /// How they are hosted. Left out, the role says it, and a session of their own where it does not.
    pub hosting: Option<HostingWord>,
    /// `worktree` gives each of them a worktree of its own.
    pub isolation: Option<Isolation>,
}

/// What keeps the files of a worker apart from those of the others.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Isolation {
    /// A git worktree of its own, on a branch of its own.
    Worktree,
}

/// A check as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyEntry {
    /// The role that checks.
    #[serde(deserialize_with = "shape::role")]
    pub role: RoleName,
    /// When it checks: `<role>.done`, when a worker of that role says that it is done.
    #[serde(deserialize_with = "shape::on")]
    #[schemars(regex(pattern = r"^[a-z0-9][a-z0-9_-]{0,63}\.done$"))]
    pub on: String,
    /// The harness that the router is asked for: the name of one, or `other-family` as in a rule of the
    /// router.
    #[serde(default, deserialize_with = "shape::harness")]
    pub harness: Option<HarnessName>,
}

/// The limits as they are written.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitsEntry {
    /// How many agents may stand below one another under the coordinator. 2 where it is left out.
    #[serde(default, deserialize_with = "shape::depth")]
    #[schemars(range(min = 1, max = DEPTH_MOST))]
    pub depth: Option<u32>,
    /// The most workers at once. 3 where it is left out.
    #[serde(default, deserialize_with = "shape::concurrent")]
    #[schemars(range(min = 1, max = CONCURRENT_MOST))]
    pub concurrent: Option<u32>,
    /// The most workers over the whole run, those that ended among them. 40 where it is left out.
    #[serde(default, deserialize_with = "shape::most_workers")]
    #[schemars(range(min = 1, max = WORKERS_MOST))]
    pub workers: Option<u32>,
    /// The most that the run may cost, in US dollars. Without it here, whoever starts the run names it.
    pub budget_usd: Option<Amount>,
    /// How long the run starts new workers: a whole number above 0 and `s`, `m` or `h`. 8h where it is
    /// left out.
    #[schemars(regex(pattern = r"^[0-9]*[1-9][0-9]*[smh]$"))]
    pub wall_clock: Option<String>,
}

/// The bounds of the messages as they are written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessagesEntry {
    /// How many messages may wait for one agent.
    #[serde(default, deserialize_with = "shape::waiting")]
    #[schemars(range(min = 1, max = MESSAGES_MOST))]
    pub waiting: Option<u32>,
    /// How many messages may go between two agents before something else has to come of them.
    #[serde(default, deserialize_with = "shape::exchanged")]
    #[schemars(range(min = 1, max = MESSAGES_MOST))]
    pub exchanged: Option<u32>,
}

/// A swarm as the registry loaded it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SwarmDefinition {
    /// Its name.
    pub name: SwarmName,
    /// One line on what it is for.
    pub description: Option<String>,
    /// The role of its coordinator.
    pub coordinator: RoleName,
    /// The roles of its workers, each once, one at least.
    pub workers: Vec<Worker>,
    /// Who checks whose work.
    pub verify: Vec<Verify>,
    /// The limits of a run of it.
    pub limits: Limits,
    /// The bounds of the messages between its agents.
    pub messages: Messages,
}

/// A role of the workers of a swarm.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Worker {
    /// The role.
    pub role: RoleName,
    /// The most of them at once.
    pub max: u32,
    /// How they are hosted, where the file says it ([`SwarmDefinition::hosting`]).
    pub hosting: Option<Hosting>,
    /// Whether each gets a worktree of its own.
    pub worktree: bool,
}

/// A check of the work of a role.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Verify {
    /// The role that checks.
    pub by: RoleName,
    /// The role whose work it checks.
    pub on: RoleName,
    /// The harness that the router is asked for.
    pub harness: Option<HarnessName>,
}

/// The limits of a run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    /// How deep it goes.
    pub depth: u32,
    /// The most workers at once.
    pub concurrent: u32,
    /// The most workers over the whole run.
    pub workers: u32,
    /// The most that it may cost, where the file says it.
    pub budget: Option<Money>,
    /// How long it starts new workers.
    pub wall_clock: Duration,
}

/// The bounds of the messages, where the file says them. The messages know their defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Messages {
    /// How many may wait for one agent.
    pub waiting: Option<u32>,
    /// How many may go between two agents before something else has to come of them.
    pub exchanged: Option<u32>,
}

impl SwarmDefinition {
    /// How the workers of a role are hosted: as this file says it. Where it does not, in a session of their
    /// own if they get a worktree or if their work is checked, and as their role says it otherwise. Where
    /// neither says it they have a session of their own.
    pub fn hosting(&self, worker: &Worker, role: Option<&RoleDefinition>) -> Hosting {
        let checked = || self.verify.iter().any(|verify| verify.on == worker.role);
        match worker.hosting {
            Some(hosting) => hosting,
            None if worker.worktree || checked() => Hosting::OwnSession,
            None => role
                .and_then(|role| role.hosting)
                .unwrap_or(Hosting::OwnSession),
        }
    }
}

/// The role that a file of `origin` means by a name: that of its own root, then that of the home, then one
/// that Hive ships.
pub fn role_of<'a>(
    snapshot: &'a Snapshot,
    origin: &Origin,
    name: &RoleName,
) -> Option<&'a RoleDefinition> {
    let named = (snapshot.all::<RoleKind>().into_iter())
        .filter(|role| role.definition.name == *name)
        .map(|role| (&role.origin, &role.definition));
    nearest(origin, &named.collect::<Vec<_>>())
}

/// The one of these that a file of `origin` means.
fn nearest<'a, T>(origin: &Origin, named: &[(&Origin, &'a T)]) -> Option<&'a T> {
    let of = |is: &dyn Fn(&Origin) -> bool| named.iter().find(|(from, _)| is(from));
    of(&|from| from == origin)
        .or_else(|| of(&|from| matches!(from, Origin::Root(Root::Home(_)))))
        .or_else(|| of(&|from| *from == Origin::Shipped))
        .map(|(_, one)| *one)
}

impl Kind for SwarmKind {
    type Fields = SwarmFile;
    type Definition = SwarmDefinition;
    const NAME: &'static str = "swarm";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Yaml,
            patterns: PATTERNS,
        }
    }

    fn make(&self, fields: SwarmFile, file: &FileOf<'_>) -> Result<SwarmDefinition, Vec<Problem>> {
        let mut making = Making {
            file,
            problems: Vec::new(),
        };
        let name = making.name(fields.name.as_ref());
        let workers = making.workers(&fields.workers);
        let verify = making.verify(&fields.verify, &workers);
        let limits = making.limits(&fields.limits);
        for (key, number) in [
            ("waiting", fields.messages.waiting),
            ("exchanged", fields.messages.exchanged),
        ] {
            making.number(&Places::key("messages", key), number, MESSAGES_MOST);
        }
        match (name, limits) {
            (Some(name), Some(limits)) if making.problems.is_empty() => Ok(SwarmDefinition {
                name,
                description: fields.description,
                coordinator: fields.coordinator.role,
                workers,
                verify,
                limits,
                messages: Messages {
                    waiting: fields.messages.waiting,
                    exchanged: fields.messages.exchanged,
                },
            }),
            _ => Err(making.problems),
        }
    }

    /// A swarm means the roles of its own root, of the home and those that ship, as [`role_of`] finds them,
    /// so its check sees those alone.
    fn check_near(&self, near: &Near<'_>, problems: &mut Vec<Problem>) {
        let mut swarms = near.own::<Self>().peekable();
        if swarms.peek().is_none() {
            return;
        }
        // Each name is looked for once for each worker of each swarm.
        let mut roles: BTreeMap<&RoleName, &RoleDefinition> = BTreeMap::new();
        for role in near.outward::<RoleKind>() {
            let role = &role.definition;
            roles.entry(&role.name).or_insert(role);
        }
        for one in swarms {
            let swarm = &one.definition;
            let mut warn = |at: &str, message: &str| {
                problems.push(near.warning(&one.path, at, Code::WrongValue, message));
            };
            for (index, worker) in swarm.workers.iter().enumerate() {
                let at = Places::item("workers", index);
                if worker.max > swarm.limits.concurrent {
                    warn(&Places::key(&at, "max"), ABOVE_CONCURRENT);
                }
                let role = roles.get(&worker.role).copied();
                if worker.worktree || swarm.hosting(worker, role) == Hosting::InSession {
                    continue;
                }
                match role {
                    Some(role) if may_write(role) => warn(&at, SHARES_A_FOLDER),
                    Some(_) => {}
                    None => warn(&at, NO_ROLE_FILE),
                }
            }
        }
    }
}

/// The warning of a `max` that no run reaches.
const ABOVE_CONCURRENT: &str = "`max` is above `limits.concurrent`, the most workers of the whole run at once, which is 3 where the file does not say it: raise that, or lower `max`";

/// The warning of a role that writes beside others.
const SHARES_A_FOLDER: &str = "the role may write files, and its workers share one folder with the coordinator: give each its own with `isolation: worktree`, or take `write` out of the `tools` of the role";

/// The warning of a role of which nothing is known.
const NO_ROLE_FILE: &str = "no role file has this name, so nothing says what its workers may change, and they share one folder with the coordinator: write the role's file with its `tools`, or give each worker a folder of its own with `isolation: worktree`";

/// Whether a role may change files: it has the class of tool that does, or names none, which narrows nothing.
/// A role that runs commands and writes nothing, as one that tests, is meant to work on what is there.
fn may_write(role: &RoleDefinition) -> bool {
    let tools = role.tools.as_ref();
    tools.is_none_or(|tools| tools.contains(&ToolClass::Write))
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

    /// The name of the swarm: the stem of the file.
    fn name(&mut self, written: Option<&SwarmName>) -> Option<SwarmName> {
        let path = self.file.path.as_str();
        let stem = path.rsplit('/').next().unwrap_or_default();
        let stem = stem.strip_suffix(".yaml").unwrap_or(stem);
        let Ok(name) = stem.parse::<SwarmName>() else {
            self.wrong(
                "",
                Code::WrongValue,
                "the name of the file without `.yaml` is the swarm's name, and it is no name: 1 to 64 of a to z, 0 to 9, `-` and `_`, a letter or a digit first",
            );
            return None;
        };
        if written.is_some_and(|written| *written != name) {
            self.wrong(
                "name",
                Code::NameDiffers,
                "`name` differs from the name of the file, which is the swarm's name: write that name, or leave `name` out",
            );
        }
        Some(name)
    }

    /// Holds a number that is written against the most that it may be.
    fn number(&mut self, at: &str, number: Option<u32>, most: u32) {
        if number.is_some_and(|number| number == 0 || number > most) {
            self.wrong(
                at,
                Code::WrongValue,
                format!("expected a whole number from 1 to {most}"),
            );
        }
    }

    /// The roles of the workers.
    fn workers(&mut self, entries: &[WorkerEntry]) -> Vec<Worker> {
        if entries.is_empty() {
            self.wrong(
                "workers",
                Code::WrongValue,
                "a swarm has one role of its workers at least",
            );
        }
        for (index, entry) in entries.iter().enumerate() {
            let at = Places::item("workers", index);
            if entries[..index].iter().any(|one| one.role == entry.role) {
                self.wrong(
                    &Places::key(&at, "role"),
                    Code::DuplicateName,
                    "each role of `workers` stands once: `max` says how many of it work at once",
                );
            }
            self.number(&Places::key(&at, "max"), Some(entry.max), CONCURRENT_MOST);
            if entry.isolation.is_some() && entry.hosting == Some(HostingWord::InSession) {
                self.wrong(
                    &Places::key(&at, "isolation"),
                    Code::WrongValue,
                    "a worker in the session of its parent shares its folder, so it has no worktree: write `hosting: own-session`, or leave `isolation` out",
                );
            }
        }
        let made = entries.iter().map(|entry| Worker {
            role: entry.role.clone(),
            max: entry.max,
            hosting: entry.hosting.map(Hosting::from),
            worktree: entry.isolation == Some(Isolation::Worktree),
        });
        made.collect()
    }

    /// Who checks whose work. An entry that does not read is left out, with its problem.
    fn verify(&mut self, entries: &[VerifyEntry], workers: &[Worker]) -> Vec<Verify> {
        let mut made: Vec<Verify> = Vec::with_capacity(entries.len());
        for (index, entry) in entries.iter().enumerate() {
            let at = Places::item("verify", index);
            let on = entry.on.strip_suffix(".done");
            let Some(on) = on.and_then(|role| role.parse::<RoleName>().ok()) else {
                self.wrong(
                    &Places::key(&at, "on"),
                    Code::WrongValue,
                    "expected `<role>.done`, with a role of `workers`",
                );
                continue;
            };
            match workers.iter().find(|worker| worker.role == on) {
                None => self.wrong(
                    &Places::key(&at, "on"),
                    Code::WrongValue,
                    "`on` names a role that does not stand under `workers`",
                ),
                Some(worker) if worker.hosting == Some(Hosting::InSession) => self.wrong(
                    &Places::key(&at, "on"),
                    Code::WrongValue,
                    "a worker in the session of its parent ends with its answer, and cannot go on with what a check found: only the work of a role with `hosting: own-session` is checked",
                ),
                Some(_) => {}
            }
            if entry.role == on {
                self.wrong(
                    &Places::key(&at, "role"),
                    Code::WrongValue,
                    "no role checks its own work: name another one",
                );
            }
            if made.iter().any(|one| one.by == entry.role && one.on == on) {
                self.wrong(
                    &at,
                    Code::DuplicateName,
                    "a role checks the work of another once: this check stands above already",
                );
            }
            made.push(Verify {
                by: entry.role.clone(),
                on,
                harness: entry.harness.clone(),
            });
        }
        made
    }

    /// The limits, or `None` with the problem of the wall clock.
    fn limits(&mut self, entry: &LimitsEntry) -> Option<Limits> {
        for (key, number, most) in [
            ("depth", entry.depth, DEPTH_MOST),
            ("concurrent", entry.concurrent, CONCURRENT_MOST),
            ("workers", entry.workers, WORKERS_MOST),
        ] {
            self.number(&Places::key("limits", key), number, most);
        }
        let budget = entry
            .budget_usd
            .as_ref()
            .and_then(|amount| amount.money().ok());
        if budget == Some(Money::ZERO) {
            self.wrong(
                &Places::key("limits", "budget_usd"),
                Code::WrongValue,
                "a budget is above 0: agents cost money",
            );
        }
        let wall_clock = limit_of(entry.wall_clock.as_deref().unwrap_or(WALL_CLOCK))
            .filter(|length| length.as_millis() <= WALL_CLOCK_MOST);
        if wall_clock.is_none() {
            self.wrong(
                &Places::key("limits", "wall_clock"),
                Code::WrongValue,
                "expected a whole number above 0 and `s`, `m` or `h`, as `90m` or `8h`, and thirty days at the most",
            );
        }
        Some(Limits {
            depth: entry.depth.unwrap_or(DEPTH),
            concurrent: entry.concurrent.unwrap_or(CONCURRENT),
            workers: entry.workers.unwrap_or(WORKERS),
            budget,
            wall_clock: wall_clock?,
        })
    }
}

#[cfg(test)]
mod tests;
