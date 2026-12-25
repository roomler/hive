//! What a yes does, in the last lines that the person reads before they confirm: for each rule and each
//! project, what is so before the yes and is not after it, and the other way round.
//!
//! It is derived whole, from the two states and from no list of cases that are told: every rule that the
//! confirmation does not hold as it stands now gets a line, and so does each project. Where nothing of
//! all that differs, and there alone, the section says so.
//!
//! Where a rule answers is not all that a yes can open. What an asking rule asks about is kept from those that
//! answer, and the order can decide which rule answers. So where an asking rule goes or says something else,
//! and where a rule gets another place, those that answer already may answer more in the same folders. The
//! projects of these are worked out once ([`Places::opened`]) and named.
//!
//! The same holds of a folder that the confirmation names and the list does not: until the yes it is held
//! against what was confirmed, and from then on a rule of the project to which it then belongs may answer in it
//! ([`Places::falls`]). The daemon alone reads to which one that is, so each folder that it names stands with the
//! project that it leaves and the one whose rules answer in it then, and of any other one the lines say that it is
//! not known.
//!
//! A rule stands here by its number in the list above, and its name in a line of its own as every other
//! text of a file, since a name may read as a word of Hive's: a rule may be called `nothing`.

use std::collections::BTreeSet;

use hive_api::contract::inbox::{
    DeclaredProject, DeclaredRule, DeclaredRules, FallingFolder, PlacedProject, RuleReach,
    SpelledRule,
};
use hive_core::id::ProjectId;

use super::places::{Places, gained, lost};
use super::{Page, Paths};

/// What stands where a yes changes nothing.
pub(super) const NOTHING: &str = "It changes nothing: all of this was confirmed already.";

/// What stands over the projects of [`Places::opened`].
pub(super) const OPENS: &str = "By that, a rule that answers already may answer for you what was kept from it until now, in these projects:";

/// What stands over the folders of [`Places::falls_unsaid`].
pub(super) const FALLS: &str = "These folders were confirmed with a project, or beside one, and stand in the list no more. From a yes on, a rule that answers in the project to which one then belongs may answer in it too. Which project that is, the daemon does not say:";

/// What stands over the folders that the daemon names, in which the rules of another project answer after a yes.
pub(super) const GOES: &str = "It GIVES these folders to another project, whose rules answer in them from then on, also in one that is gone now once it is made again:";

/// What stands over those in which no rule answers after a yes. A claim of a file from elsewhere may be why, and it
/// may go without another yes, so this promises nothing for later.
pub(super) const ENDS: &str = "It takes these folders out of what was confirmed, and as things stand now no rule answers in them after that:";

/// What stands over those that the list names no more and that stay with their project all the same, as where that
/// one has a folder around them, or the same place in another checkout.
pub(super) const STAYS: &str = "These folders stand in the list no more, and they stay with the project with which they were confirmed:";

/// What stands over the project that such folders leave, and over the one to which they go.
pub(super) const LEAVES: &str = "They were confirmed with this project, which they leave:";
pub(super) const JOINS: &str = "The rules of this project answer in them from then on:";

/// What the question says of the `count` folders of [`Places::count_of_falls`], in the words of the web page.
pub(super) fn count_of_falls(count: usize) -> Option<String> {
    let (folders, there) = match count {
        0 => return None,
        1 => ("one folder".to_owned(), "There"),
        _ => (format!("{count} folders"), "In at least one of them"),
    };
    Some(format!(
        "By a yes what you confirmed of {folders} ends, as you read. {there} a rule may then answer for you what was kept from it until now."
    ))
}

/// The section, over the projects of the paths `now`.
pub(super) fn what_a_yes_does(page: &mut Page, declared: &DeclaredRules, now: &Paths) {
    page.says("WHAT A YES DOES");
    let before = page.lines.len();
    if declared.confirmed.is_none() {
        page.says("It is the first yes to standing rules here.");
    }
    let of = Yes {
        places: &Places::of(declared),
        now,
        twice: twice(declared),
    };
    for (at, rule) in declared.rules.iter().enumerate() {
        of.rule(page, at + 1, rule);
    }
    for (at, rule) in declared.gone.iter().enumerate() {
        let number = declared.rules.len() + at + 1;
        let says = if rule.does.answers() {
            format!(
                "It takes out rule {number}, which is among the rules no more and answers nothing already:"
            )
        } else {
            format!("It ENDS rule {number}, which is among the rules no more and still asks you:")
        };
        of.named(page, says, rule);
    }
    let opened = of.places.opened(declared);
    if !opened.is_empty() {
        of.projects(page, OPENS, &opened);
    }
    let begins = |one: &&DeclaredProject| {
        let answers = |rule: &DeclaredRule| {
            let (before, after) = (of.places.rule_before(rule), of.places.rule_after(rule));
            gained(&before, &after).contains(&one.says.project)
        };
        declared.rules.iter().any(answers)
    };
    let differs = |one: &&DeclaredProject| one.new || one.was.is_some();
    let (answered, others): (Vec<&DeclaredProject>, Vec<&DeclaredProject>) =
        (declared.projects.iter().filter(differs)).partition(begins);
    let (more, others): (Vec<&DeclaredProject>, Vec<&DeclaredProject>) =
        (others.into_iter()).partition(|one| opened.contains(&one.says.project));
    for (says, projects) in [
        (
            "It confirms these projects as they are shown above, and a rule begins to answer in each:",
            answered,
        ),
        (
            "It confirms these projects as they are shown above, in which a rule may answer more by what stands before this:",
            more,
        ),
        (
            "It confirms these projects as they are shown above, and no rule begins to answer in a folder that is listed with one now:",
            others,
        ),
    ] {
        if !projects.is_empty() {
            page.says(says);
            projects.iter().for_each(|one| page.words(&one.says.path));
        }
    }
    if !declared.gone_projects.is_empty() {
        page.says(
            "It takes these projects out of what was confirmed. No rule answers in them now either:",
        );
        let gone = declared.gone_projects.iter();
        gone.for_each(|one| page.words(&one.was.path));
    }
    falling(page, &declared.falls);
    let falls = of.places.falls_unsaid(declared);
    if !falls.is_empty() {
        page.says(FALLS);
        falls.iter().for_each(|folder| page.words(folder));
    }
    if page.lines.len() == before {
        page.says(NOTHING);
    }
    let claimed = declared
        .projects
        .iter()
        .filter(|one| one.claimed_by.is_some());
    let claimed: Vec<&DeclaredProject> = claimed.collect();
    if !claimed.is_empty() {
        page.says("After a yes, too, no rule answers in these projects or under them, since another file claims them:");
        claimed.iter().for_each(|one| page.words(&one.says.path));
    }
    page.says(
        "To take a yes back, take the rule out of its file: it then answers nothing at once, and it waits for a new yes if it is written again. For one project alone, confirm the rules again once the project does not stand in their list.",
    );
}

/// The folders that the daemon names: those that leave one project for one other stand in one block, with both of
/// them. Two projects at one path are told apart by their ids.
fn falling(page: &mut Page, falls: &[FallingFolder]) {
    let mut blocks: Vec<(&PlacedProject, Option<&PlacedProject>, Vec<&str>)> = Vec::new();
    for FallingFolder { folder, from, to } in falls {
        let to = to.as_ref();
        match (blocks.iter_mut()).find(|(leaves, joins, _)| *leaves == from && *joins == to) {
            Some((.., folders)) => folders.push(folder),
            None => blocks.push((from, to, vec![folder])),
        }
    }
    for (from, to, folders) in blocks {
        let stays = to.is_some_and(|to| to.project == from.project);
        page.says(match to {
            Some(_) if stays => STAYS,
            Some(_) => GOES,
            None => ENDS,
        });
        page.looked_through(false, |page| {
            folders.iter().for_each(|folder| page.words(folder));
            if !stays {
                page.with(LEAVES, &from.path);
            }
            let Some(to) = to else { return };
            page.with(JOINS, &to.path);
            if !stays && to.path == from.path {
                page.says(format!(
                    "Both stand at one path, and they are two projects: the folders leave the one of the id {}, and go to the one of the id {}.",
                    from.project, to.project
                ));
            }
        });
    }
}

/// The names that more than one rule of the lists has.
fn twice(declared: &DeclaredRules) -> BTreeSet<String> {
    let mut met = BTreeSet::new();
    let rules = declared.rules.iter().map(|rule| &rule.says);
    (rules.chain(&declared.gone))
        .map(|rule| rule.rule.to_string())
        .filter(|name| !met.insert(name.clone()))
        .collect()
}

/// What the lines of a rule are made of.
struct Yes<'a> {
    places: &'a Places<'a>,
    now: &'a Paths,
    /// The names that need their file beside them.
    twice: BTreeSet<String>,
}

impl Yes<'_> {
    /// Hive's own words, and under them the name of `rule`, with its file where another rule of the
    /// lists has that name.
    fn named(&self, page: &mut Page, says: String, rule: &SpelledRule) {
        let name = rule.rule.to_string();
        page.with(says, &name);
        if self.twice.contains(&name) {
            page.with("That is the one of this file:", &rule.file);
        }
    }

    /// The projects `ids`, under `says`.
    fn projects(&self, page: &mut Page, says: &str, ids: &[ProjectId]) {
        page.says(says);
        (self.places.in_order(ids).into_iter()).for_each(|id| super::path_of(page, id, self.now));
    }

    /// What a yes does to `rule`, the `number`th that is declared.
    fn rule(&self, page: &mut Page, number: usize, rule: &DeclaredRule) {
        let says = &rule.says;
        let was_asked = rule.was.as_ref().map(|was| !was.does.answers());
        if says.does.answers() {
            self.answering(page, number, rule);
        } else if !rule.in_force {
            let brings = format!("It brings rule {number} into force, which asks you:");
            self.named(page, brings, says);
        } else if rule.new || rule.was.is_some() {
            self.named(
                page,
                format!("It confirms rule {number}, which asks you already. From then on it asks until a later yes, also where its file loses it:"),
                says,
            );
        }
        if was_asked == Some(true) {
            self.named(
                page,
                format!("It ENDS what rule {number} asked as it was confirmed, and leaves what it says now:"),
                says,
            );
        }
        if was_asked == Some(false) && !says.does.answers() {
            self.named(
                page,
                format!("It takes out what was confirmed of rule {number}, which answered for you then and asks you now:"),
                says,
            );
        }
        if rule.moved {
            let moves = format!("It gives rule {number} its new place in the order:");
            self.named(page, moves, says);
        }
    }

    /// What a yes does to `rule`, which answers.
    fn answering(&self, page: &mut Page, number: usize, rule: &DeclaredRule) {
        let says = &rule.says;
        let before = self.places.rule_before(rule);
        let after = self.places.rule_after(rule);
        let (more, less) = (gained(&before, &after), lost(&before, &after));
        let differs = rule.new || rule.was.is_some() || rule.lapsed.is_some();
        if !more.is_empty() {
            let begins = if before.is_empty() {
                format!("It lets rule {number} ANSWER FOR YOU, which answers nothing now:")
            } else {
                format!("It lets rule {number} answer for you in MORE PLACES than now:")
            };
            self.named(page, begins, says);
            if before.is_empty() && self.places.is_everywhere(says, &after) {
                page.says("It does so in every project in which it holds.");
            } else if before.is_empty() && matches!(says.holds_in, RuleReach::Everywhere {}) {
                let left = self.places.left_out(says, &after);
                self.projects(page, "It does so in every project of the list that has a folder here, but not in these, as each says above:", &left);
            } else if before.is_empty() {
                self.projects(page, "It does so in these projects:", &more);
            } else {
                self.projects(page, "They are these projects, or folders of them:", &more);
            }
        }
        if !less.is_empty() {
            let ends = format!("It ENDS a part of what rule {number} answers for you now:");
            self.named(page, ends, says);
            self.projects(page, "It is these projects, or folders of them:", &less);
        }
        if more.is_empty() && less.is_empty() && differs {
            let confirms = if after.is_empty() {
                format!("It confirms rule {number}, which has no place to answer in now:")
            } else {
                format!("It confirms what rule {number} says now, in place of what it said:")
            };
            self.named(page, confirms, says);
        }
    }
}
