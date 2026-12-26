//! The list in force, made from the build and the installation's file of rules.
//!
//! The registry reads `rules.toml` of the installation through its kind `rules`
//! (`crates/hive-registry/src/kinds/rules/`), and gives one definition for the file: the
//! settings of the built-in rules and the `[[rule]]` tables in the order of the file, which
//! [`super::file`] makes into [`Definitions`].
//!
//! The daemon makes the list at its start and after each scan of the registry that changed the
//! file ([`put_in_force`]). A list that is refused leaves the list before it in force, and the
//! refusal is said with the name of the rule: by `hive rules`, and in the problems of the daemon.
//! At the start there is no list before it, and the list in force fails closed instead: what the
//! rules of the refused file would decide is held and asked of the person, until a file makes a
//! list (`super::start`).
//! With no file, the list holds the sanitizer's rules of the build and the rules built into Hive
//! that no line of the file switches on (`super::order`), and every point fails open but where one of the
//! sanitizer's closes it.
//!
//! A list is also refused where one of its rules closes a point at which a profile of Hive's
//! setups still holds one of Hive's hooks of the type `http` ([`Profiles`], T41). Setup writes a
//! point that a rule can close as a command in every form, but a profile set up before that rule
//! may still hold such a hook, and a hook of that type whose daemon is down lets the call go on,
//! so the rule would not close the point. The refusal names the rule, the point and the profile,
//! and `hive setup claude` writes the profile again.
//!
//! What the guard cannot read refuses the list as well, where one of its rules closes a point that
//! setup writes as a command (`HookPoint::closable`), since whether such a hook stands there is
//! not known: a settings file that the system does not give or that is not JSON, a record of
//! setup, or the folder of the records. Only a profile whose settings file is not there holds no
//! hook. A record that does not read hides no other, since each is then read on its own.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::http_closable;
use hive_core::name::RuleName;
use hive_rules::contract::{ListError, Point, Rule, SanitizerRules};
use hive_rules::list::Ordered;
use hive_rules::list::asker::Asker;
use hive_rules::list::defined::{Defined, DefinedError, Definition};

use super::order::{self, Handles, Settings};
use super::table::{self, Table};
use crate::setup::claude::files::{Files, OsFiles};
use crate::setup::claude::{record, settings};

/// What the registry gives of the installation's file of rules. No file gives the default: no
/// settings and no rule.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Definitions {
    /// The settings of the rules built into Hive.
    pub settings: Settings,
    /// The rules of the file, in its order.
    pub rules: Vec<Definition>,
}

/// Why a list was not made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// A definition makes no rule.
    Definition(DefinedError),
    /// The list refused a rule.
    List(ListError),
    /// A rule closes a point at which a profile still holds one of Hive's hooks of the type
    /// `http`.
    Http {
        /// The first rule that closes the point.
        rule: RuleName,
        /// The point.
        point: Point,
        /// The folder of the profile.
        profile: PathBuf,
    },
    /// A rule closes a point at which a profile may hold one of Hive's hooks of the type `http`,
    /// but what would say so does not read.
    Unread {
        /// The first rule that closes the point.
        rule: RuleName,
        /// The point.
        point: Point,
        /// What does not read.
        unread: Unread,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Definition(DefinedError::EmptyPattern(rule)) => write!(
                formatter,
                "the rule {} names an empty pattern of a tool: a pattern holds one character at least",
                rule.as_str()
            ),
            Self::Definition(DefinedError::EmptyText(rule)) => write!(
                formatter,
                "the rule {} names an empty text of the input: a text holds one character at least",
                rule.as_str()
            ),
            Self::Definition(DefinedError::TemplateAsCode(rule)) => write!(
                formatter,
                "the rule {} runs a template as code: a template runs a script or an agent",
                rule.as_str()
            ),
            Self::List(error) => write!(formatter, "{error}"),
            Self::Http {
                rule,
                point,
                profile,
            } => write!(
                formatter,
                "the rule {} closes {}, but the profile {} still holds one of Hive's hooks of the type http there, which lets the call go on while the daemon is down: hive setup claude writes the profile again, with a command at that point",
                rule.as_str(),
                hive_rules::points::name(*point),
                profile.display()
            ),
            Self::Unread {
                rule,
                point,
                unread,
            } => write!(
                formatter,
                "the rule {} closes {}, but {unread} does not read, so whether one of Hive's hooks of the type http stands there, which lets the call go on while the daemon is down, is not known: the list is refused until it reads, so mend it, and where a profile then still holds such a hook, hive setup claude writes it again",
                rule.as_str(),
                hive_rules::points::name(*point)
            ),
        }
    }
}

/// The list in force of `definitions`, or why there is none.
pub fn make(
    sanitizer: SanitizerRules,
    definitions: &Definitions,
    handles: &Handles,
) -> Result<Ordered, Refused> {
    let built_in = order::built_in(&definitions.settings, handles);
    let mut file: Vec<Arc<dyn Rule>> = Vec::with_capacity(definitions.rules.len());
    let mut read_starts_on = Vec::new();
    for definition in &definitions.rules {
        let rule = Arc::new(Defined::new(definition.clone()).map_err(Refused::Definition)?);
        if rule.reads_starts_on() {
            read_starts_on.push(Arc::clone(&rule));
        }
        file.push(rule);
    }
    let last = order::at_the_end(&[&built_in, &file], handles);
    let list = Ordered::ending(sanitizer, built_in, file, last).map_err(Refused::List)?;
    let list = list.reading_starts_on(read_starts_on);
    guard(&list, handles.profiles.as_ref())?;
    Ok(list)
}

/// The refusal of `list` where one of its rules closes a point at which a profile still holds one
/// of Hive's hooks of the type `http`, or where what is not read may hold one (the module doc). A
/// rule closes a point where it fails closed when the node is lost, which counts the rules answered
/// at the home as well. The rules of the sanitizer close none of these: they act in a session that Hive
/// launched alone, whose hooks are commands ([`Ordered::closed_beside_the_sanitizer`]).
fn guard(list: &Ordered, profiles: &dyn Profiles) -> Result<(), Refused> {
    let closed = |point| list.closed_beside_the_sanitizer(point);
    for holding in profiles.http_points() {
        match holding {
            Holding::Http(profile, points) => {
                for point in points {
                    if let Some(rule) = closed(point) {
                        return Err(Refused::Http {
                            rule: rule.clone(),
                            point,
                            profile,
                        });
                    }
                }
            }
            Holding::Unread(unread) => {
                for point in HookPoint::READ
                    .iter()
                    .filter(|point| point.closable())
                    .filter_map(|point| point.rule_point())
                {
                    if let Some(rule) = closed(point) {
                        return Err(Refused::Unread {
                            rule: rule.clone(),
                            point,
                            unread,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// What the making of a list reads of a profile of Hive's setups.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Holding {
    /// The settings file of the profile in this folder holds one of Hive's hooks of the type
    /// `http` at these points of a rule.
    Http(PathBuf, Vec<Point>),
    /// What does not read, so that whether a profile holds such a hook at a point that a rule can
    /// close is not known.
    Unread(Unread),
}

/// What the making of a list could not read of Hive's setups.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// The folder of the records of setup, which does not list.
    Records(PathBuf),
    /// The record of setup in this folder.
    Record(PathBuf),
    /// The settings file of the profile in this folder, which the system does not give or which
    /// is not JSON.
    Settings(PathBuf),
}

impl fmt::Display for Unread {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Records(folder) => {
                write!(
                    formatter,
                    "the folder of setup's records {}",
                    folder.display()
                )
            }
            Self::Record(folder) => write!(formatter, "the record of setup {}", folder.display()),
            Self::Settings(profile) => write!(
                formatter,
                "the settings file of the profile {}",
                profile.display()
            ),
        }
    }
}

/// The profiles of Hive's setups, as the making of a list reads them (the module doc).
pub trait Profiles: Send + Sync {
    /// Each profile whose settings file holds one of Hive's hooks of the type `http` at a point
    /// of a rule, with those points, and each that does not read.
    fn http_points(&self) -> Vec<Holding>;
}

/// No profile: where Hive has set none up in the form `http`, or in a test.
pub struct NoProfiles;

impl Profiles for NoProfiles {
    fn http_points(&self) -> Vec<Holding> {
        Vec::new()
    }
}

/// The profiles of the setups in the form `http` that Hive's home records, each read from its
/// settings file at each making of a list.
pub struct HomeProfiles(pub PathBuf);

impl Profiles for HomeProfiles {
    fn http_points(&self) -> Vec<Holding> {
        let files = OsFiles;
        let profiles = match record::in_http(&files, &self.0) {
            Ok(recorded) => recorded
                .into_iter()
                .map(|(_, http)| Ok(http.profile))
                .collect(),
            Err(_) => one_by_one(&files, &self.0),
        };
        profiles
            .into_iter()
            .filter_map(|profile| match profile {
                Ok(profile) => holding(&files, profile),
                Err(unread) => Some(Holding::Unread(unread)),
            })
            .collect()
    }
}

/// The profiles of the records in the form `http` in Hive's home, each record read on its own,
/// where [`record::in_http`] gives up at one that does not read: that record is said, and the
/// others are read still.
fn one_by_one(files: &dyn Files, home: &Path) -> Vec<Result<PathBuf, Unread>> {
    let records = home.join("setup").join("claude");
    let Ok(names) = files.folders(&records) else {
        return vec![Err(Unread::Records(records))];
    };
    names
        .into_iter()
        .filter_map(|name| {
            let folder = records.join(name);
            if matches!(record::read(files, &folder), Ok(None)) {
                return None;
            }
            match record::read_http(files, &folder) {
                Ok(Some(http)) => Some(Ok(http.profile)),
                Ok(None) => None,
                Err(_) => Some(Err(Unread::Record(folder))),
            }
        })
        .collect()
}

/// What the settings file of `profile` holds: `None` where it holds no hook of the type `http` of
/// Hive's at a point that a rule can close, or where there is no file.
fn holding(files: &dyn Files, profile: PathBuf) -> Option<Holding> {
    let text = match files.read(&settings(&profile)) {
        Ok(Some(text)) => text,
        Ok(None) => return None,
        Err(_) => return Some(Holding::Unread(Unread::Settings(profile))),
    };
    let Some(closable) = http_closable(&text) else {
        return Some(Holding::Unread(Unread::Settings(profile)));
    };
    let points: Vec<Point> = closable
        .into_iter()
        .filter_map(HookPoint::rule_point)
        .collect();
    (!points.is_empty()).then_some(Holding::Http(profile, points))
}

/// What [`put_in_force`] did with a list that it made.
#[derive(Debug)]
pub struct InForce {
    /// The table of the list now in force.
    pub table: Table,
    /// Whether its table was published in the home ([`table::publish`]). An error is a problem
    /// of the daemon to report: the file is then gone, and every point fails open for the shim,
    /// or it could not be removed either, and the shim goes by the table before this one.
    pub published: std::io::Result<()>,
}

/// Makes the list of `definitions` and puts it in force in `asker`, then publishes its table in
/// `home`. A list that is refused changes nothing: the list before it stays in force, and so does
/// its table.
pub fn put_in_force(
    asker: &Asker,
    home: &Path,
    sanitizer: SanitizerRules,
    definitions: &Definitions,
    handles: &Handles,
) -> Result<InForce, Refused> {
    let list = make(sanitizer, definitions, handles)?;
    let table = Table::of(&list, definitions);
    asker.replace(list);
    let published = table::publish(home, &table);
    Ok(InForce { table, published })
}

#[cfg(test)]
pub(in crate::rules) mod tests;
