//! The standing rules that the definition files declare, in the words in which the person reads
//! them before they confirm them as a whole (`docs/concepts/needs-you.md`, Standing rules). The
//! command line lays these lines out, and so does the terminal UI, so both say the same.
//!
//! **What is confirmed is what is shown.** [`shown`] writes every member of the canonical form that
//! this build knows into the lines, and gives the command that confirms them, or why none is sent
//! ([`Unsent`]). The command is made by the contract from the same members
//! ([`DeclaredRules::confirmation`]): it is of no version but this build's, and its hash is that of
//! what is shown or there is none. An answer that holds anything else than this build reads, in
//! any member, gives none either, since what a later revision says there the person did not see. The
//! types are taken apart here without a rest, so a member that the contract gains does not compile
//! until it is shown.
//!
//! **The words of a rule are data.** A path, a pattern, a kind and a class may be written by an
//! agent, and so may the name of a rule or of a node: a rule may be called `nothing`. Each stands in
//! a line of its own, [`Line::Words`], which a surface marks as no word of Hive's. A sign that a screen does not show, or that turns the direction of what follows, is
//! written as its escape, as is a blank that looks like none or like another one, and a text that
//! itself reads as such an escape is told from one ([`visible`]). The
//! rule, the project or the file that holds one says so. The server says it of what is declared, and
//! what was confirmed before is looked through here, as the contract asks. A letter that only looks
//! like another one is not found.
//!
//! **Where a rule answers is said of each project** ([`places`]), before the yes at the rule and at the
//! project, and after it in the last lines, which say what the yes changes ([`yes`]).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use hive_api::contract::inbox::{
    ConfirmRulesRequest, DeclaredProject, DeclaredRule, DeclaredRules, GoneProject,
    RuleConsequence, RuleDoes, RuleFolder, RuleLapse, RuleOther, RuleProject, RuleReach,
    RuleRepository, RulesConfirmation, RulesRefused, SpelledRule, SpelledRules,
};
use hive_core::event::tool::ToolClass;
use hive_core::id::ProjectId;
use hive_core::time::Duration;
use serde_json::Value;

use crate::draw::layout::first_of;
use crate::page::needs::plain;
use places::{Places, gained};

mod places;
mod yes;

pub mod panel;

/// A line of what the person reads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Line {
    /// A line that parts one thing from the next.
    Gap,
    /// Hive's own words. They hold no text of a file, not even the name of a rule.
    Says(String),
    /// A text of a file, or the name of a rule or of a node, each sign of it in sight ([`visible`]).
    Words(String),
}

/// Why nothing is sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unsent {
    /// No file declares a rule, and none was confirmed that a yes would take out.
    Nothing,
    /// The daemon says why nobody can confirm them ([`RulesRefused`]), which the lines say.
    Refused,
    /// The form is of this version, which this build does not make.
    Version(u32),
    /// The answer holds something that this build does not know, or lacks something that it has to show.
    Unknown,
    /// The hash that the daemon gives is not that of what is shown.
    Hash,
}

impl Unsent {
    /// The sentence that says it.
    pub fn sentence(self) -> String {
        match self {
            Self::Nothing => "No file declares a standing rule, so there is nothing to confirm.".into(),
            Self::Refused => "The rules cannot be confirmed as they stand: what is shown says why.".into(),
            Self::Version(version) => format!(
                "These rules are written in version {version} of their form, and this build knows version {}: it is too old for them, so nothing can be confirmed here.",
                SpelledRules::VERSION
            ),
            Self::Unknown => "The daemon says something of these rules that this build does not know, or leaves out something that this build has to show, so nothing can be confirmed here: use the hive of the daemon's version.".into(),
            Self::Hash => "The hash that the daemon gives is not that of the rules shown here, so nothing can be confirmed here: use the hive of the daemon's version.".into(),
        }
    }
}

/// The declared rules as a person reads them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shown {
    /// The lines, in their order: what differs and what a yes does stand last.
    pub lines: Vec<Line>,
    /// What stands with the question as well: of how many folders it ends what was confirmed. It is
    /// `None` for none.
    pub falls: Option<String>,
    /// The command that confirms what the lines show, or why there is none.
    pub command: Result<ConfirmRulesRequest, Unsent>,
}

/// Reads `item`, the member `item` of the answer of `inbox.rules.declared`, as the lines that show it
/// and the command that confirms it.
///
/// # Errors
///
/// Where it is no such answer.
pub fn shown(item: &Value) -> Result<Shown, serde_json::Error> {
    let declared: DeclaredRules = serde_json::from_value(item.clone())?;
    // What a later revision added is not in what this build writes again, and a kind that this build
    // does not know is written as another word.
    let known = serde_json::to_value(&declared)? == *item;
    let command = if declared.refused.is_some() {
        Err(Unsent::Refused)
    } else if declared.version != SpelledRules::VERSION {
        Err(Unsent::Version(declared.version))
    } else if !known {
        Err(Unsent::Unknown)
    } else if declared.rules.is_empty() && declared.gone.is_empty() {
        Err(Unsent::Nothing)
    } else {
        declared.confirmation().ok_or(Unsent::Hash)
    };
    Ok(Shown {
        lines: lines(&declared),
        falls: yes::count_of_falls(Places::of(&declared).count_of_falls(&declared)),
        command,
    })
}

/// Reads the whole answer of the route, as [`shown`] reads its member `item`, or `None` where it is no such
/// answer. A member beside that one which this build does not know may say something of the rules as
/// well, so nothing is confirmed there either.
pub fn answered(answer: &Value) -> Option<Shown> {
    let members = answer.as_object()?;
    let mut read = shown(members.get("item")?).ok()?;
    let known = |name: &String| ["cursor", "at", "item"].contains(&name.as_str());
    if read.command.is_ok() && !members.keys().all(known) {
        read.command = Err(Unsent::Unknown);
    }
    Some(read)
}

/// `text` with each sign in sight: what a screen would act on, not show or show in another place
/// stands as its escape, as `\u{202e}`, and so do a character for which Unicode has no form, as one of
/// private use, and a blank that is no plain space, that stands at an end or that follows another one. A backslash with which a text itself would write such an escape
/// is written as its own, `\u{5c}`, so two texts never look the same for it.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let last = text.chars().count().saturating_sub(1);
    let mut before = ' ';
    for (at, (place, character)) in text.char_indices().enumerate() {
        let blank = character.is_whitespace() && (character != ' ' || before == ' ' || at == last);
        if blank || has_no_form(character) || text[place..].starts_with("\\u{") {
            out.push_str(&escape(character));
        } else {
            out.push(character);
        }
        before = character;
    }
    plain(&out)
}

/// Whether Unicode has no form for `character`, so that what is drawn for it depends on the font: one of
/// private use, or one that no version known to this build has given a meaning.
fn has_no_form(character: char) -> bool {
    if character.is_ascii() || character.escape_debug().next() != Some('\\') {
        return false;
    }
    // A mark that joins the letter before it is written as an escape as well, and has a form.
    first_of(&format!("a{character}")).len() == 1
}

/// The escape of `character`.
fn escape(character: char) -> String {
    format!("\\u{{{:x}}}", u32::from(character))
}

/// What stands at a rule or a project that holds a sign which a screen does not show.
pub const SIGNS: &str = "Take care: a text of it holds a sign that a screen does not show, a blank that looks like another one, or letters that read as the escape of one. It is written here as \\u{...}.";

/// The lines as they are written.
#[derive(Default)]
struct Page {
    lines: Vec<Line>,
    /// Whether a text was not shown as it is.
    hidden: bool,
    /// Whether every character past ASCII is written as its escape.
    ascii: bool,
    /// The paths and the files of which the daemon says that they may hold a sign that this build does
    /// not find. They stand in more places than at their own project or rule, and are written so in each.
    told: Rc<BTreeSet<String>>,
}

impl Page {
    fn gap(&mut self) {
        self.lines.push(Line::Gap);
    }

    /// Hive's own words.
    fn says(&mut self, words: impl Into<String>) {
        self.lines.push(Line::Says(words.into()));
    }

    /// A text of a file.
    fn words(&mut self, text: &str) {
        let mut shown = visible(text);
        self.hidden |= shown != text;
        if self.ascii || self.told.contains(text) {
            shown = shown.chars().fold(String::new(), |mut out, one| {
                if one.is_ascii() {
                    out.push(one);
                } else {
                    out.push_str(&escape(one));
                }
                out
            });
        }
        self.lines.push(Line::Words(shown));
    }

    /// Hive's own words, and a text of a file under them.
    fn with(&mut self, says: impl Into<String>, text: &str) {
        self.says(says);
        self.words(text);
    }

    /// What `part` writes, under a line that says so where a text of it is not shown as it is. `said`
    /// is what the daemon says of it: where it knows of a sign, every character past ASCII is written as
    /// its escape, so that the sign is in sight also where this build finds none, or another one.
    fn looked_through(&mut self, said: bool, part: impl FnOnce(&mut Self)) {
        let mut own = Self {
            ascii: said,
            told: Rc::clone(&self.told),
            ..Self::default()
        };
        part(&mut own);
        if said || own.hidden {
            self.says(SIGNS);
        }
        self.lines.append(&mut own.lines);
    }
}

/// The paths of projects by their ids.
type Paths = BTreeMap<ProjectId, String>;

/// The lines of the whole answer.
fn lines(declared: &DeclaredRules) -> Vec<Line> {
    // The hash and the version are held against what is shown, and are nothing to read here.
    let DeclaredRules {
        declared: _,
        version: _,
        confirmed,
        refused,
        projects,
        rules,
        gone_projects,
        gone,
        // The last lines say each of them ([`yes`]).
        falls: _,
    } = declared;
    let now: Paths = (projects.iter())
        .map(|one| (one.says.project, one.says.path.clone()))
        .collect();
    let then = confirmed_paths(projects, gone_projects);
    let places = Places::of(declared);
    let mut page = Page {
        told: Rc::new(told(projects, rules)),
        ..Page::default()
    };
    last(&mut page, confirmed.as_ref());
    if let Some(refused) = refused {
        page.gap();
        page.looked_through(false, |page| why_refused(page, refused));
    }
    if !rules.is_empty() {
        page.gap();
        page.says("THE RULES, in the order in which Hive asks them");
    }
    for (at, rule) in rules.iter().enumerate() {
        page.gap();
        declared_rule(&mut page, at + 1, rule, (&now, &then), &places);
    }
    if !gone.is_empty() {
        page.gap();
        page.says("CONFIRMED BEFORE, and among the rules no more");
    }
    for (at, rule) in gone.iter().enumerate() {
        page.gap();
        // It has the next number, by which the last lines name it.
        let number = rules.len() + at + 1;
        page.with(format!("Rule {number}"), &rule.rule.to_string());
        page.says(if rule.does.answers() {
            "It answers nothing any more."
        } else {
            "It still asks you, until a yes takes it out. A rule that answers may then answer for you what this one keeps from it."
        });
        page.looked_through(false, |page| spelled_rule(page, rule, &then));
    }
    if !projects.is_empty() {
        page.gap();
        page.says("THE PROJECTS, in which alone a rule answers");
        page.says(BELOW);
    }
    let falls = places.opened_by_falls(declared);
    for project in projects {
        page.gap();
        declared_project(&mut page, project, rules, &then, &places);
        if places.is_of(project.says.project, &falls) {
            page.says(FALLS_HERE);
        }
    }
    if !gone_projects.is_empty() {
        page.gap();
        page.says("CONFIRMED BEFORE, and among the projects no more");
    }
    for project in gone_projects {
        page.gap();
        gone_project(&mut page, project);
        if places.is_of(project.was.project, &falls) {
            page.says(FALLS_HERE);
        }
    }
    if refused.is_none() && !(rules.is_empty() && gone.is_empty()) {
        page.gap();
        yes::what_a_yes_does(&mut page, declared, &now);
    }
    page.lines
}

/// How far a rule answers in a listed folder, which stands before the first project. A project that a folder
/// holds and that Hive has not read is in no list, so nothing else says that a yes covers it.
const BELOW: &str = "Where a rule answers in a listed folder, it covers everything below it, but not a folder that is listed with another project. It covers a project down there that Hive has not read yet as well: once the project file there goes, the rule answers in it. Hive reads a project when a session first starts in it.";

/// What a project says that was confirmed with one of the folders of [`Places::opened_by_falls`].
const FALLS_HERE: &str = "A folder that was confirmed with it, or beside it, stands in the list no more. From a yes on, a rule that answers in the project to which that folder then belongs may answer there too.";

/// The paths and the files that stand in more places than one, of the projects and the rules of which the
/// daemon says that they hold a sign.
fn told(projects: &[DeclaredProject], rules: &[DeclaredRule]) -> BTreeSet<String> {
    let projects = projects.iter().filter(|one| one.hidden_signs);
    let rules = rules.iter().filter(|one| one.hidden_signs);
    (projects.map(|one| one.says.path.clone()))
        .chain(rules.map(|one| one.says.file.clone()))
        .collect()
}

/// The paths that the projects of the confirmation in force had in it.
fn confirmed_paths(projects: &[DeclaredProject], gone: &[GoneProject]) -> Paths {
    let stand = (projects.iter())
        .filter(|one| !one.new)
        .map(|one| one.was.as_ref().unwrap_or(&one.says));
    let went = gone.iter().map(|one| &one.was);
    stand
        .chain(went)
        .map(|one| (one.project, one.path.clone()))
        .collect()
}

/// When the rules were confirmed last.
fn last(page: &mut Page, confirmed: Option<&RulesConfirmation>) {
    match confirmed {
        // Its hash may be of an earlier version of the form, so it says nothing here.
        Some(RulesConfirmation {
            event,
            at,
            rules: _,
        }) => page.says(format!(
            "The standing rules were confirmed last at {at}, recorded as the event {event}."
        )),
        None => page.says("Nobody has confirmed any standing rules."),
    }
}

/// Why nobody can confirm the rules as they stand.
fn why_refused(page: &mut Page, refused: &RulesRefused) {
    page.says("NOBODY CAN CONFIRM THEM as they stand");
    match refused {
        RulesRefused::TooLong { bytes, file } => page.with(
            format!(
                "They take {bytes} bytes, and at most {} can be shown whole and confirmed, so the daemon gives none of them. The rules of this file take the most:",
                hive_api::contract::inbox::RULES_MOST
            ),
            file,
        ),
        RulesRefused::NotPassed {} => page.says(
            "The daemon's sanitizer does not pass them as they are, as where a pattern holds a secret, so the daemon gives none of them.",
        ),
        RulesRefused::Unread { files } => {
            page.says(
                "These files do not load, and each may declare a rule or a project. Mend them or take them away first:",
            );
            for file in files {
                page.words(file);
            }
        }
        RulesRefused::Other => page.says("The daemon gives a reason that this build does not know."),
    }
}

/// A declared rule, the `number`th of them, among the projects `now` and those confirmed `then`.
fn declared_rule(
    page: &mut Page,
    number: usize,
    rule: &DeclaredRule,
    (now, then): (&Paths, &Paths),
    places: &Places<'_>,
) {
    let DeclaredRule {
        says,
        line,
        in_force: _,
        lapsed: _,
        was,
        new: _,
        moved,
        hidden_signs,
    } = rule;
    page.with(format!("Rule {number}"), &says.rule.to_string());
    standing(page, rule, now, places);
    if *moved {
        page.says(
            "It stands at another place in the order than the one that was confirmed. The order can decide which rule answers, so after a yes one may answer for you what it does not answer now.",
        );
    }
    page.looked_through(*hidden_signs, |page| {
        spelled_rule(page, says, now);
        page.says(match line {
            Some(line) => format!("There it stands at line {line}."),
            None => {
                "At which line is not known: Hive has not read that file since it started.".into()
            }
        });
    });
    if let Some(was) = was {
        page.says("BEFORE, as it was confirmed:");
        page.looked_through(false, |page| spelled_rule(page, was, then));
    }
}

/// Whether a declared rule is in force, and why it is not.
fn standing(page: &mut Page, rule: &DeclaredRule, now: &Paths, places: &Places<'_>) {
    if !rule.says.does.answers() {
        let was_asked = rule.was.as_ref().map(|was| !was.does.answers());
        page.says(match (rule.in_force, rule.new, was_asked) {
            (false, ..) => "It asks, and is not in force yet.",
            (true, true, _) => {
                "In force: a rule that asks needs no yes. It is not among what was confirmed."
            }
            (true, _, Some(true)) => {
                "In force: a rule that asks needs no yes. It changed, and until a yes it also asks as it was confirmed. A rule that answers may then answer for you what only those words keep from it."
            }
            (true, _, Some(false)) => {
                "In force: a rule that asks needs no yes. As it was confirmed it answered for you, and that counts no more."
            }
            (true, ..) => "In force, as it was confirmed.",
        });
        return;
    }
    if let Some(lapse) = &rule.lapsed {
        page.says("NOT IN FORCE: it was confirmed, and that yes counts no more.");
        page.looked_through(false, |page| why_lapsed(page, lapse));
    } else if rule.new {
        page.says("NOT IN FORCE: it is new, and nobody has confirmed it.");
    } else if rule.was.is_some() && !rule.in_force {
        page.says("NOT IN FORCE: it says something else than what was confirmed.");
    } else {
        where_it_answers(page, rule, now, places);
    }
}

/// In which of its projects `rule` answers, which was confirmed as one that does: in each of them, or in
/// which not.
fn where_it_answers(page: &mut Page, rule: &DeclaredRule, now: &Paths, places: &Places<'_>) {
    let before = places.rule_before(rule);
    let after = places.rule_after(rule);
    let more = gained(&before, &after);
    // One in which nothing can be asked, and that stands as it was confirmed, is told at the project.
    let mut held = places.reach_now(&rule.says);
    held.retain(|id| !places.is_empty(*id));
    let answers = |id: &&ProjectId| before.contains_key(*id);
    let whole: Vec<&ProjectId> = (held.iter().filter(answers))
        .filter(|id| !more.contains(*id))
        .collect();
    let part: Vec<&ProjectId> = (held.iter().filter(answers))
        .filter(|id| more.contains(*id))
        .collect();
    let (waits, never): (Vec<&ProjectId>, Vec<&ProjectId>) = (held.iter())
        .filter(|id| !answers(id))
        .partition(|id| after.contains_key(*id));
    if held.is_empty() {
        page.says("NOT IN FORCE, though it was confirmed: no project in which it holds has a folder here that stands.");
        return;
    }
    if whole.len() == held.len() {
        page.says(if rule.was.is_some() {
            "In force, as it was confirmed. What differs since stands below."
        } else {
            "In force, as it was confirmed."
        });
        return;
    }
    page.says(if before.is_empty() {
        "NOT IN FORCE, though it was confirmed: it answers in no project now."
    } else {
        "In force, but NOT IN EVERY PROJECT in which it holds."
    });
    // One that holds everywhere names those in which it does not, so that its lines stay few.
    let everywhere = matches!(rule.says.holds_in, RuleReach::Everywhere {}) && !whole.is_empty();
    if everywhere {
        page.says("It answers in every project of the list below of which a folder stands here, but for those that follow.");
    }
    let whole = if everywhere { Vec::new() } else { whole };
    for (says, projects) in [
        ("It answers in these projects:", whole),
        (
            "It answers in these only in the folders that were confirmed, as the project says below:",
            part,
        ),
        ("It answers nothing in these BEFORE A YES:", waits),
        (
            "It answers nothing in these, also after a yes, as the project says below:",
            never,
        ),
    ] {
        if !projects.is_empty() {
            page.says(says);
            projects.iter().for_each(|id| path_of(page, **id, now));
        }
    }
}

/// Why the yes to a rule counts no more.
fn why_lapsed(page: &mut Page, lapse: &RuleLapse) {
    match lapse {
        RuleLapse::TakenOut => page.says("Its file did not declare it for a while."),
        RuleLapse::Changed => page.says("Its file declared it with other words for a while, or does so now."),
        RuleLapse::ProjectLeft { project, path } => page.with(
            format!(
                "This project, in which it was confirmed, was gone from the projects or stood at another place among them. Its id is {project}:"
            ),
            path,
        ),
        RuleLapse::AskingRuleWent { rule } => page.with(
            "This rule, which asks you and which nobody had confirmed yet, was taken out or changed. It had kept from this one what it asks about:",
            &rule.to_string(),
        ),
        RuleLapse::Other => page.says("The daemon gives a cause that this build does not know."),
    }
}

/// What a rule says, among the projects `paths`: each member of the canonical form but its name, which
/// stands above.
fn spelled_rule(page: &mut Page, rule: &SpelledRule, paths: &Paths) {
    let SpelledRule {
        rule: _,
        file,
        project,
        names,
        holds_in,
        does,
    } = rule;
    what_it_does(page, does);
    match holds_in {
        RuleReach::Everywhere {} if does.answers() => {
            page.says("It holds in every project of the list below, and answers nowhere else.");
        }
        RuleReach::Everywhere {} => page.says("It holds everywhere."),
        RuleReach::Projects { projects } if projects.is_empty() => {
            page.says("It holds in no project now.");
        }
        RuleReach::Projects { projects } => {
            page.says("It holds in these projects alone:");
            for project in projects {
                path_of(page, *project, paths);
            }
        }
        RuleReach::Other => page.says("It holds somewhere that this build does not know."),
    }
    let known: BTreeSet<&str> = paths.values().map(String::as_str).collect();
    let (stand, lost): (Vec<&String>, Vec<&String>) =
        (names.iter()).partition(|name| known.contains(name.as_str()));
    if !stand.is_empty() {
        page.says("Its file names these, and so those under them:");
        stand.into_iter().for_each(|name| page.words(name));
    }
    if !lost.is_empty() {
        page.says(
            "Its file names these too, at which no project stands, so it holds in none there:",
        );
        lost.into_iter().for_each(|name| page.words(name));
    }
    match project {
        Some(project) => {
            page.says("It is declared in the file of this project:");
            path_of(page, *project, paths);
            page.with("That file is", file);
        }
        None => page.with("It is declared in the installation's own file:", file),
    }
}

/// The path of `project`, or its id where the list does not hold it.
fn path_of(page: &mut Page, project: ProjectId, paths: &Paths) {
    match paths.get(&project) {
        Some(path) => page.words(path),
        None => page.says(format!(
            "a project that is not in the list, of the id {project}"
        )),
    }
}

/// What a rule does.
fn what_it_does(page: &mut Page, does: &RuleDoes) {
    match does {
        RuleDoes::Yes {
            classes,
            patterns,
            also,
        } => {
            page.says("It SAYS YES for you to a call of a tool of these classes:");
            the_classes(page, classes);
            if patterns.is_empty() {
                page.says("It does so for every call of them, whatever it asks.");
            } else {
                page.says("It does so where all that the call asks fits one of these patterns, in which * stands for anything:");
                patterns.iter().for_each(|pattern| page.words(pattern));
            }
            if also.is_empty() {
                page.says("A call that publishes, merges or deletes it leaves to you.");
            } else {
                page.says(format!("It ALSO says yes to a call that {}.", any_of(also)));
            }
        }
        RuleDoes::Recommended { kinds, after } => {
            page.says(format!(
                "It TAKES THE RECOMMENDED ANSWER for you, {} after the question was raised, of an item of these kinds:",
                span(*after)
            ));
            if kinds.is_empty() {
                page.says("none");
            }
            kinds.iter().for_each(|kind| page.words(kind));
        }
        RuleDoes::Ask {
            classes,
            patterns,
            consequences,
        } => {
            page.says("It ALWAYS ASKS you, whatever another rule says.");
            let whole = patterns.is_empty() && consequences.is_empty();
            if classes.is_empty() && whole {
                page.says("It does so about every item, so where it holds no rule answers any.");
                return;
            }
            if classes.is_empty() {
                page.says("It does so about a call of any tool.");
            } else {
                page.says("It does so about a call of a tool of these classes:");
                the_classes(page, classes);
            }
            if whole {
                page.says("Every such call is asked about.");
            }
            if !consequences.is_empty() {
                page.says(format!(
                    "Such a call is asked about where it {}.",
                    any_of(consequences)
                ));
            }
            if !patterns.is_empty() {
                page.says(if consequences.is_empty() {
                    "Such a call is asked about where a part of it fits one of these patterns, in which * stands for anything:"
                } else {
                    "It is asked about as well where a part of it fits one of these patterns, in which * stands for anything:"
                });
                patterns.iter().for_each(|pattern| page.words(pattern));
            }
        }
        RuleDoes::Other => page.says("It does SOMETHING THAT THIS BUILD DOES NOT KNOW."),
    }
}

/// The classes of tools, each in a line of its own.
fn the_classes(page: &mut Page, classes: &[ToolClass]) {
    if classes.is_empty() {
        page.says("none");
    }
    for class in classes {
        page.words(&class.to_string());
    }
}

/// `publishes`, or `publishes, merges or deletes`.
fn any_of(consequences: &[RuleConsequence]) -> String {
    let words: Vec<&str> = (consequences.iter())
        .map(|one| match one {
            RuleConsequence::Publishes => "publishes",
            RuleConsequence::Merges => "merges",
            RuleConsequence::Deletes => "deletes",
            RuleConsequence::Other => "does something that this build does not know",
        })
        .collect();
    match words.split_last() {
        Some((last, before)) if !before.is_empty() => format!("{} or {last}", before.join(", ")),
        _ => words.concat(),
    }
}

/// A wait to its last millisecond, as `1h 30m`.
fn span(wait: Duration) -> String {
    let mut left = wait.as_millis();
    let mut parts = Vec::new();
    for (unit, name) in [
        (86_400_000, "d"),
        (3_600_000, "h"),
        (60_000, "m"),
        (1_000, "s"),
        (1, "ms"),
    ] {
        if left >= unit {
            parts.push(format!("{}{name}", left / unit));
            left %= unit;
        }
    }
    if parts.is_empty() {
        return "at once".into();
    }
    parts.join(" ")
}

/// A project of the list, against what was confirmed: the paths `then`.
fn declared_project(
    page: &mut Page,
    project: &DeclaredProject,
    rules: &[DeclaredRule],
    then: &Paths,
    places: &Places<'_>,
) {
    let DeclaredProject {
        says,
        was,
        new,
        claimed_by,
        not_loaded,
        hidden_signs,
    } = project;
    page.says(match (new, was) {
        (true, _) => "Project, NEW since what was confirmed:",
        (false, Some(_)) => "Project, CHANGED since it was confirmed:",
        (false, None) => "Project, as it was confirmed:",
    });
    page.looked_through(*hidden_signs, |page| spelled_project(page, says));
    let mut holds = (rules.iter())
        .filter(|rule| places.reach_now(&rule.says).contains(&says.project))
        .peekable();
    if holds.peek().is_none() {
        page.says("No rule holds in it. It is confirmed so that its place is known.");
    }
    if holds.any(|rule| rule.says.does.answers()) {
        what_answers(page, says.project, places);
    }
    if let Some(other) = another_stood(says, then) {
        page.says(format!(
            "ANOTHER PROJECT stood at this path when the rules were confirmed, of the id {other}. What was confirmed for that one is not confirmed for this one."
        ));
    }
    stopped(
        page,
        claimed_by.as_deref(),
        not_loaded.as_deref(),
        "as they stand in this list",
    );
    if let Some(was) = was {
        page.says("BEFORE, as it was confirmed:");
        page.looked_through(false, |page| spelled_project(page, was));
    }
}

/// Whether a rule that holds in `project` answers in it now, where that is not so in all of it.
fn what_answers(page: &mut Page, project: ProjectId, places: &Places<'_>) {
    let (before, after) = (places.before(project), places.after(project));
    if before.is_empty() && !after.is_empty() {
        page.says("NOT YET: no rule answers in it before a yes.");
    } else if after.iter().any(|folder| !before.contains(folder)) {
        page.says(
            "Before a yes a rule answers in it ONLY IN THESE FOLDERS, as they were confirmed:",
        );
        let folders = before.iter();
        folders.for_each(|folder| page.words(&folder.folder));
    } else if after.is_empty() && places.is_claimed(project) {
        page.says("No rule answers in it, also after a yes, while a file from elsewhere claims it or a project above it.");
    }
}

/// The project that stood at the path of `project` in what was confirmed, where it is another one.
fn another_stood(project: &RuleProject, then: &Paths) -> Option<ProjectId> {
    then.iter()
        .find(|(id, path)| **id != project.project && **path == project.path)
        .map(|(id, _)| *id)
}

/// A project of what was confirmed that the list does not hold any more.
fn gone_project(page: &mut Page, project: &GoneProject) {
    let GoneProject {
        was,
        claimed_by,
        not_loaded,
    } = project;
    page.says("Project, as it was confirmed:");
    page.looked_through(false, |page| spelled_project(page, was));
    page.says("No declared rule brings it into the list now, or Hive does not know it any more. No rule answers in it.");
    stopped(
        page,
        claimed_by.as_deref(),
        not_loaded.as_deref(),
        "which takes this project out",
    );
}

/// What keeps every rule from answering in a project. `how` says what a yes confirms where a folder is gone.
fn stopped(page: &mut Page, claimed_by: Option<&str>, not_loaded: Option<&str>, how: &str) {
    page.looked_through(false, |page| {
        if let Some(file) = claimed_by {
            page.with(
                "STOPPED: a file from elsewhere claims this project, its path or a folder of it, so no rule answers in it or under it, also after a yes, until you take the claim out of this file:",
                file,
            );
        }
        if let Some(place) = not_loaded {
            page.with(
                format!(
                    "STOPPED: this folder or file of it does not load, so no rule answers in it or under it. Mend a file that does not read. Bring back a folder that is gone, or confirm the rules again, {how}:"
                ),
                place,
            );
        }
    });
}

/// What a project is: each member of the canonical form.
fn spelled_project(page: &mut Page, project: &RuleProject) {
    let RuleProject {
        project: id,
        path,
        parent,
        folders,
        others,
    } = project;
    page.words(path);
    page.says(match parent {
        Some(parent) => format!("Its id is {id}, under the project of the id {parent}."),
        None => format!("Its id is {id}, at the top."),
    });
    if folders.is_empty() {
        page.says("It has no folder here, so no rule answers in it.");
    }
    for folder in folders {
        spelled_folder(page, folder);
    }
    for other in others {
        spelled_other(page, other);
    }
}

/// A folder that stands at the place of a project in another checkout, and that says another one.
fn spelled_other(page: &mut Page, other: &RuleOther) {
    let RuleOther {
        folder,
        repository,
        project,
        path,
    } = other;
    page.with(
        "ANOTHER PROJECT stands at its place in another checkout of its repository. This folder is not one of this project:",
        folder,
    );
    page.with(
        format!("The file in it says the project of the id {project}, at this path:"),
        path,
    );
    if let Some(RuleRepository { common, checkout }) = repository {
        page.with(
            "That folder lies in this checkout of a git repository:",
            checkout,
        );
        page.with("Git keeps the repository in:", common);
    }
    page.says("A yes confirms that it stands there so. Where its file says something else later, that counts as a move.");
}

/// A folder of a project.
fn spelled_folder(page: &mut Page, folder: &RuleFolder) {
    let RuleFolder {
        node,
        folder,
        stands,
        repository,
    } = folder;
    let says = match (stands, node) {
        (true, None) => "Its folder:",
        (false, None) => {
            "Its folder, which does NOT STAND now, so that no rule answers in it, also once it stands, until you confirm again:"
        }
        (_, Some(node)) => {
            page.with(
                "It has a folder on another node, of this name:",
                &node.to_string(),
            );
            if *stands {
                "The folder there, in which no rule answers from here:"
            } else {
                "The folder there, of which Hive cannot tell here whether it stands, so that no rule answers in it:"
            }
        }
    };
    page.with(says, folder);
    if let Some(RuleRepository { common, checkout }) = repository {
        page.with("It lies in this checkout of a git repository:", checkout);
        page.with(
            "The same place in each other worktree of that repository counts with it. Git keeps the repository in:",
            common,
        );
    }
}

#[cfg(test)]
mod model;
#[cfg(test)]
mod tests;
