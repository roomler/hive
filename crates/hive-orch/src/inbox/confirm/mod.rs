//! The standing rules that a person confirmed, held against those that the definition files declare
//! now: which of both are in force, and what differs between them (`docs/concepts/needs-you.md`,
//! Standing rules).
//!
//! A standing rule answers for the person, and the file that declares it lies where a session can
//! write it. So what makes Hive answer less holds at once, and what makes it answer more waits for
//! the person, who confirms the rules as a whole:
//!
//! - **A rule that answers** is in force only while a file declares it word for word as it was
//!   confirmed, and in the projects in which it was confirmed. A project that came under it since
//!   waits.
//! - **It lapses** where a file declares it no more or with other words, and where a project in which
//!   it was confirmed stands at another place now: with another id, name or path, or under another
//!   project. A rule that holds everywhere was confirmed in every project of the list. From then on it
//!   waits for the next confirmation, also where the old words or the old place come back, since a
//!   session could bring back what the person took out or moved. Every rule that answers lapses where
//!   the installation's own file loses a rule that asks and that nobody confirmed yet, and where a
//!   project in which that one asked left its place: the person had just taken from them what it asks.
//! - **What only went, and what cannot be read, lapses nothing.** While the installation's own file does
//!   not read, no rule answers, and one lapses only for a project that moved meanwhile. Where the file of
//!   a project is gone, or the tree leaves it out as the one above it is gone, nobody said that it is
//!   another one now. Where a folder of a project is gone or does not load, where a file of it does not
//!   read, or where a file from elsewhere claims the project, none answers in it or under it, and
//!   elsewhere they go on ([`place::stops`]). Once all is back exactly as it was confirmed, they answer
//!   there again. So the person takes an answer back by taking out the rule, or by confirming the list
//!   again without the project, and not by taking the folder away. But a project whose own file gives it
//!   another place moved, whatever stops it beside that ([`place::moved`]). Of two checkouts that give two
//!   places the person may have written one, and a session could write it back.
//! - **A rule that asks** is in force as soon as a file declares it. One that was confirmed stays
//!   until the next confirmation, also where it was taken away or says something else now: without
//!   it, a rule that answers would answer more.
//!
//! A rule is known again by its file and its name, and a project by its id, its path, which ends with
//! its name, and the project under which it stands. The rules and the projects together are the
//! [`list`] that a person confirms. [`place`] says whether a rule answers where a session asks, and
//! [`in_force`] asks it before any rule answers. [`falls`] names the folders that the next confirmation takes
//! from a project.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::needs::LapseCause;

use self::in_force::InForce;
use self::list::List;
use self::place::{Given, Stop};
use super::rules::{ProjectAt, Reach, Scope, Spelled, StandingRule};

pub mod falls;
pub mod given;
pub mod in_force;
pub mod list;
pub mod place;

/// What the definition files declare now, and what the daemon saw of them since the confirmation.
#[derive(Clone, Copy, Debug)]
pub struct Declared<'a> {
    /// The list as a person would confirm it now.
    pub list: &'a List,
    /// Every project of the tree, each at its place.
    pub projects: &'a [ProjectAt],
    /// What the look found of the folders that the project files give ([`Given`]).
    pub given: &'a Given,
    /// Whether the installation's own file reads. Where it does not, `list` may hold what it said
    /// before, or nothing of it, and what became of a rule is not known.
    pub reads: bool,
    /// The confirmed projects in which something stops the rules ([`place::stops`]). No rule answers
    /// in one or under it, and none lapses for it, since nobody can tell what became of it.
    pub stopped: &'a BTreeMap<ProjectId, Stop>,
    /// The confirmed projects that left the place that was confirmed for them ([`place::moved`]), also one
    /// that something stops. Each rule that leans on one or on a project under it lapses.
    pub moved: &'a BTreeSet<ProjectId>,
    /// The rules that ask, of the installation's own file, each as it stood there at some time since
    /// the confirmation.
    pub asked: &'a [Asks],
}

/// A rule that asks, with the projects in which it did, each at its place then.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asks {
    /// The rule.
    pub rule: Spelled,
    /// The projects, or none for a rule that holds everywhere.
    pub projects: Vec<ProjectAt>,
}

/// One rule that the files declare, and what it is against the confirmed ones.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    /// Whether it is in force: for one that answers, in the projects in which it was confirmed.
    pub in_force: bool,
    /// Why it lapsed, for a rule that answers and that was confirmed.
    pub lapsed: Option<LapseCause>,
    /// The place, among the confirmed rules, of the rule that it was.
    pub was: Option<usize>,
    /// Whether that rule says something else, or holds in other projects.
    pub changed: bool,
    /// Whether it stands at another place among the rules that both lists hold: one of the fewest
    /// that, taken out, leave the others in their order.
    pub moved: bool,
}

/// The confirmed list held against the declared one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Comparison {
    /// The rules in force: the confirmed ones in their order, and then those that ask and that
    /// nobody confirmed yet.
    pub in_force: InForce,
    /// Each rule of the declared list, in its order.
    pub listed: Vec<Listed>,
    /// The places of the confirmed rules that no file declares any more, in their order.
    pub gone: Vec<usize>,
    /// The rules that lapse now and did not before, by their causes, each in the confirmed order.
    /// They are out of force here already, and stay out once this is recorded.
    pub lapse: BTreeMap<LapseCause, Vec<RuleName>>,
}

/// Holds the list `confirmed` against what is declared now. `lapsed` names those of the confirmed
/// rules that lapsed since they were confirmed, and why. A rule that answers stands in the
/// installation's file alone, so its name is enough.
pub fn compare(
    confirmed: &List,
    lapsed: &BTreeMap<RuleName, LapseCause>,
    declared: Declared<'_>,
) -> Comparison {
    let mut said = Comparison::default();
    let mut in_force: Vec<StandingRule> = Vec::new();
    let mut lapsed = lapsed.clone();
    let mut answering: BTreeSet<Named<'_>> = BTreeSet::new();
    let known = Known::new(confirmed, declared);
    for rule in &confirmed.rules {
        if !rule.form.answers() {
            in_force.push(asking(rule));
            continue;
        }
        if lapsed.contains_key(&rule.name) {
            continue;
        }
        if let Some(cause) = known.lapse_of(rule) {
            let rules = said.lapse.entry(cause.clone()).or_default();
            rules.push(rule.name.clone());
            lapsed.insert(rule.name.clone(), cause);
            continue;
        }
        if !declared.reads {
            continue;
        }
        in_force.push(known.answering(rule));
        answering.insert(named(rule));
    }

    let rules = &declared.list.rules;
    for rule in rules {
        let is_confirmed = || known.confirmed(named(rule)).any(|(_, one)| one == rule);
        if !rule.form.answers() && !is_confirmed() {
            in_force.push(asking(rule));
        }
    }
    said.in_force = InForce::new(in_force, confirmed, declared);

    let was = |rule: &Spelled| known.confirmed(named(rule)).next().map(|(at, _)| at);
    let was: Vec<Option<usize>> = rules.iter().map(was).collect();
    let places: Vec<usize> = was.iter().flatten().copied().collect();
    let in_order: BTreeSet<usize> = in_order(&places).into_iter().collect();
    let places: BTreeSet<usize> = places.into_iter().collect();
    said.listed = (rules.iter().zip(was))
        .map(|(rule, was)| {
            let answers = rule.form.answers();
            let lapsed = lapsed.get(&rule.name).filter(|_| answers && was.is_some());
            Listed {
                in_force: !answers || answering.contains(&named(rule)),
                lapsed: lapsed.cloned(),
                was,
                changed: was.is_some_and(|was| confirmed.rules[was] != *rule),
                moved: was.is_some_and(|was| !in_order.contains(&was)),
            }
        })
        .collect();
    // What the installation's own file no longer says is not known while it does not read.
    said.gone = (0..confirmed.rules.len())
        .filter(|at| !places.contains(at))
        .filter(|at| declared.reads || confirmed.rules[*at].project.is_some())
        .collect();
    said
}

/// The rule `rule`, which asks, as the inbox asks it: in its projects and in each that stands under
/// one of them, whatever came there since.
fn asking(rule: &Spelled) -> StandingRule {
    let scope = match &rule.holds_in {
        Reach::Everywhere => Scope::Everywhere,
        Reach::Projects(held) => Scope::Projects(held.clone()),
    };
    standing(rule, scope)
}

fn standing(rule: &Spelled, scope: Scope) -> StandingRule {
    StandingRule {
        name: rule.name.clone(),
        project: rule.project,
        scope,
        form: rule.form.clone(),
    }
}

/// What says which rule one is: its name, its file, and the project whose file that is.
type Named<'a> = (&'a RuleName, &'a str, Option<ProjectId>);

fn named(rule: &Spelled) -> Named<'_> {
    (&rule.name, &rule.file, rule.project)
}

/// The rules of a list by what names them, each with its place there.
fn by_name(rules: &[Spelled]) -> BTreeMap<Named<'_>, Vec<usize>> {
    let mut by_name: BTreeMap<Named<'_>, Vec<usize>> = BTreeMap::new();
    for (at, rule) in rules.iter().enumerate() {
        by_name.entry(named(rule)).or_default().push(at);
    }
    by_name
}

/// The two lists of a comparison, found by what names a rule and a project. A session may write thousands of
/// rules and of projects, so none of them is held against each other one.
struct Known<'a> {
    confirmed: &'a List,
    declared: Declared<'a>,
    confirmed_by_name: BTreeMap<Named<'a>, Vec<usize>>,
    declared_by_name: BTreeMap<Named<'a>, Vec<usize>>,
    /// The projects of the tree now.
    projects: BTreeMap<ProjectId, &'a ProjectAt>,
    /// Each project of the confirmed list, with its place there and the ids at and above it.
    upwards: BTreeMap<ProjectId, (&'a ProjectAt, Vec<ProjectId>)>,
    /// The rule that asked and whose loss lets every rule lapse that answers, once it was looked for.
    went: OnceCell<Option<&'a Asks>>,
}

impl<'a> Known<'a> {
    fn new(confirmed: &'a List, declared: Declared<'a>) -> Self {
        let mut upwards = BTreeMap::new();
        for one in &confirmed.projects {
            let above = confirmed.upwards(one.at.project).unwrap_or_default();
            let above: Vec<ProjectId> = above.iter().map(|one| one.at.project).collect();
            upwards.entry(one.at.project).or_insert((&one.at, above));
        }
        Self {
            confirmed,
            declared,
            confirmed_by_name: by_name(&confirmed.rules),
            declared_by_name: by_name(&declared.list.rules),
            projects: (declared.projects.iter())
                .map(|at| (at.project, at))
                .collect(),
            upwards,
            went: OnceCell::new(),
        }
    }

    /// The confirmed rules of this name, each with its place.
    fn confirmed<'s>(&'s self, name: Named<'s>) -> impl Iterator<Item = (usize, &'a Spelled)> + 's {
        let rules = &self.confirmed.rules;
        let of_it = self.confirmed_by_name.get(&name).into_iter().flatten();
        of_it
            .map(|at| (*at, &rules[*at]))
            .inspect(|_| list::compared())
    }

    /// The declared rules of this name.
    fn declared<'s>(&'s self, name: Named<'s>) -> impl Iterator<Item = &'a Spelled> + 's {
        let rules = &self.declared.list.rules;
        let of_it = self.declared_by_name.get(&name).into_iter().flatten();
        of_it.map(|at| &rules[*at]).inspect(|_| list::compared())
    }

    /// The confirmed project `id` and those above it to the top. None where the list does not hold one of
    /// them.
    fn upwards(&self, id: ProjectId) -> &[ProjectId] {
        self.upwards.get(&id).map_or(&[], |(_, above)| above)
    }

    fn is_stopped(&self, id: ProjectId) -> bool {
        let mut above = self.upwards(id).iter();
        above.any(|one| self.declared.stopped.contains_key(one))
    }

    /// Whether the confirmed project `id`, or one above it, left the place that was confirmed for it.
    fn left(&self, id: ProjectId) -> bool {
        let mut above = self.upwards(id).iter();
        above.any(|one| self.declared.moved.contains(one))
    }

    /// The rule `rule` of the confirmed list, which answers, as the inbox asks it: in the projects that
    /// were confirmed with it and in no other, but for those in which something stops it.
    fn answering(&self, rule: &Spelled) -> StandingRule {
        let runs = |id: &ProjectId| !self.upwards(*id).is_empty() && !self.is_stopped(*id);
        let held: Vec<ProjectId> = match &rule.holds_in {
            Reach::Everywhere => (self.confirmed.projects.iter())
                .map(|one| one.at.project)
                .collect(),
            Reach::Projects(held) => held.clone(),
        };
        standing(rule, Scope::Only(held.into_iter().filter(runs).collect()))
    }

    /// Why the confirmed `rule`, which answers, lapses by what is declared now, or `None` where it does
    /// not. A project that left its place is named by the first in the order of the paths.
    ///
    /// A rule leans on each project in which it was confirmed and on each above one of these: whatever moves
    /// above a project moves it. One that names no project was confirmed in every project of the list, so it
    /// lapses as one that names the project does. Where the person puts a project under one that asks, a
    /// session could put the old file back, and the rule would answer there again.
    fn lapse_of(&self, rule: &Spelled) -> Option<LapseCause> {
        match self.declared(named(rule)).next() {
            _ if !self.declared.reads => {}
            None => return Some(LapseCause::TakenOut {}),
            Some(now) if !says(now, rule) => return Some(LapseCause::Changed {}),
            Some(_) => {}
        }
        let leans_on: Option<BTreeSet<ProjectId>> = match &rule.holds_in {
            Reach::Everywhere => None,
            Reach::Projects(held) => {
                let above = held.iter().flat_map(|id| self.upwards(*id));
                Some(above.copied().collect())
            }
        };
        let mut all = self.confirmed.projects.iter().map(|one| one.at.project);
        let left = all.find(|project| {
            let leans_on = leans_on.as_ref();
            self.declared.moved.contains(project)
                && leans_on.is_none_or(|leans_on| leans_on.contains(project))
        });
        if let Some(project) = left {
            return Some(LapseCause::ProjectLeft { project });
        }
        if !self.declared.reads {
            return None;
        }
        let went = (*self.went.get_or_init(|| self.asked_and_went()))?;
        Some(LapseCause::AskingRuleWent {
            rule: went.rule.name.clone(),
            project: went.rule.project,
        })
    }

    /// The first rule that asked beyond the confirmed ones and that asks no more what it asked. It is the
    /// same for every rule that answers.
    fn asked_and_went(&self) -> Option<&'a Asks> {
        // A project that it asked in and that left its place takes from the person what the rule asked
        // there, as its file does where it loses the rule. In one of the list that only went nothing answers,
        // and the rule asks there again once it is back. The folder of one that the list does not hold falls to
        // the project around it once its file goes, so there the rule lost what it asked.
        let still_asks = |asks: &Asks| {
            let there = |at: &ProjectAt| {
                let is_there = |was: &ProjectAt| {
                    if was == at {
                        !self.left(at.project)
                    } else {
                        self.is_stopped(at.project)
                    }
                };
                list::compared();
                self.projects.get(&at.project) == Some(&at)
                    || (self.upwards.get(&at.project)).is_some_and(|(was, _)| is_there(was))
            };
            (self.declared(named(&asks.rule))).any(|now| says(now, &asks.rule))
                && asks.projects.iter().all(there)
        };
        // One that asks no more than a confirmed one goes on asking as that.
        let was_confirmed = |asks: &Asks| {
            let as_much = |one: &Spelled| {
                let wide = match &one.holds_in {
                    Reach::Everywhere => true,
                    Reach::Projects(held) => {
                        let held: BTreeSet<&ProjectId> = held.iter().collect();
                        let of = |at: &ProjectAt| {
                            let was = self.upwards.get(&at.project);
                            held.contains(&at.project) && was.is_some_and(|(was, _)| *was == at)
                        };
                        asks.rule.holds_in != Reach::Everywhere && asks.projects.iter().all(of)
                    }
                };
                one.form == asks.rule.form && wide
            };
            (self.confirmed(named(&asks.rule))).any(|(_, one)| as_much(one))
        };
        let mut asked = self.declared.asked.iter();
        asked.find(|asks| {
            list::compared();
            !was_confirmed(asks) && !still_asks(asks)
        })
    }
}

/// Whether both say the same: with one form, and for the projects of the same paths, whether a
/// project stands there or not.
fn says(one: &Spelled, other: &Spelled) -> bool {
    one.name == other.name
        && one.project == other.project
        && one.form == other.form
        && one.names == other.names
}

/// The most of `places`, each of which stands there once, that stand in their order: the first such
/// set where there are several.
fn in_order(places: &[usize]) -> Vec<usize> {
    // The longest run up to each place, with the one before it.
    let mut runs: Vec<(usize, Option<usize>)> = Vec::new();
    for (at, place) in places.iter().enumerate() {
        let before = (0..at)
            .filter(|before| places[*before] < *place)
            .max_by_key(|before| (runs[*before].0, std::cmp::Reverse(*before)));
        runs.push((before.map_or(1, |before| runs[before].0 + 1), before));
    }
    let mut next = (0..runs.len()).max_by_key(|at| (runs[*at].0, std::cmp::Reverse(*at)));
    let mut held = Vec::new();
    while let Some(at) = next {
        held.push(places[at]);
        next = runs[at].1;
    }
    held.reverse();
    held
}

#[cfg(test)]
mod tests;
