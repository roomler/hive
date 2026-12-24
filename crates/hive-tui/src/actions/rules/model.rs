//! The words of the declared rules against a model of their own: worlds are drawn, each a list that
//! was confirmed and the files as they are now, and from them alone the model says which rule answers
//! and which asks in which project, before the yes and after it. The lines have to say the same.
//!
//! The model knows none of the sentences but the ones of [`words`]. What a yes does is held without
//! them: the section is read as groups, each a line of Hive's with the rules and the projects that it
//! names (in it, or in the lines of files and the lines `Rule <n>` below it). Every rule and project
//! with an effect is named, no other one is, and no group holds rules of which nothing is the same.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::*;

/// The sentences that the model looks for.
mod words {
    /// The heading of the section on the yes, and the start of the line after its last.
    pub const YES: &str = "WHAT A YES DOES";
    pub const TAKEN_BACK: &str = "To take a yes back";
    /// The start of the line that says that nothing changes.
    pub const NOTHING: &str = "It changes nothing";
    /// The start of the line that says that what is asked, or the order, lets a rule answer more.
    pub const FALLS: &str = "These folders were confirmed with a project";
    /// The starts of the lines over a folder that the server names, in which a rule answers after the yes and in
    /// which none does, and of those over the project that it leaves and the one to which it goes.
    pub const GOES: &str = "It GIVES these folders to another project";
    pub const OUT: &str = "It takes these folders out of what was confirmed";
    pub const STAYS: &str =
        "These folders stand in the list no more, and they stay with the project";
    pub const LEAVES: &str = "They were confirmed with this project";
    pub const JOINS: &str = "The rules of this project answer in them";
    pub const OPENS: &str = "By that, a rule that answers already may answer for you";
    /// What a line holds under which the projects stand that a rule leaves out.
    pub const LEFT_OUT: &str = "but not in these";
    /// The start of the line at a rule that answers in every project of its reach, and at one that
    /// answers nowhere.
    pub const WHOLE: &str = "In force, as it was confirmed";
    pub const NOWHERE: &str = "NOT IN FORCE";
    /// The heading of the projects, and what a project says in which a rule that holds there does not
    /// answer now: one of them.
    pub const PROJECTS: &str = "THE PROJECTS";
    pub const NOT_AT: [&str; 3] = ["no rule answers in it", "answers in it yet", "not yet"];
}

const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";
const PLACES: usize = 5;
const PATHS: [&str; PLACES] = ["p0", "p0/p1", "p0/p1/p2", "p3", "p3/p4"];
const ABOVE: [Option<usize>; PLACES] = [None, Some(0), Some(1), None, Some(3)];

/// Numbers that are drawn (splitmix64).
struct Draw(u64);

impl Draw {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((z ^ (z >> 31)) % most as u64).expect("a small number")
    }

    fn one_in(&mut self, most: usize) -> bool {
        self.below(most) == 0
    }
}

fn id(n: usize) -> String {
    format!("019af463-8f9b-7{n:03}-8203-040506070809")
}

/// The project at a place of the tree.
#[derive(Clone, PartialEq, Debug)]
struct Project {
    id: usize,
    folder: usize,
    stands: bool,
    claimed: bool,
    /// Whether another branch says another project at its place.
    beside: bool,
}

type Tree = [Option<Project>; PLACES];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Does {
    Yes,
    Recommended,
    Ask,
}

/// A rule: its words by a number, and where it holds: everywhere, or at a place and under it.
#[derive(Clone, PartialEq, Debug)]
struct Rule {
    name: usize,
    does: Does,
    says: usize,
    at: Option<usize>,
}

impl Rule {
    fn answers(&self) -> bool {
        self.does != Does::Ask
    }
}

struct World {
    then: Option<(Tree, Vec<Rule>)>,
    tree: Tree,
    rules: Vec<Rule>,
    lapsed: BTreeMap<usize, Value>,
    /// The folders of which the server says to which project they fall: the place of the one that each leaves, and
    /// of the one whose rules answer in it then.
    told: BTreeMap<String, (usize, Option<usize>)>,
}

/// The place and those above it.
fn up(at: usize) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(at), |at| ABOVE[*at])
}

fn draw_rule(draw: &mut Draw, name: usize) -> Rule {
    let does = [Does::Yes, Does::Recommended, Does::Ask][draw.below(3)];
    let at = (!draw.one_in(2)).then(|| draw.below(PLACES));
    Rule {
        name,
        does,
        says: draw.below(3),
        at,
    }
}

fn close(tree: &mut Tree) {
    for at in 0..PLACES {
        if ABOVE[at].is_some_and(|above| tree[above].is_none()) {
            tree[at] = None;
        }
    }
}

fn draw_world(draw: &mut Draw) -> World {
    let new = |id| Project {
        id,
        folder: 0,
        stands: true,
        claimed: false,
        beside: false,
    };
    let mut tree: Tree = std::array::from_fn(|at| (!draw.one_in(4)).then(|| new(at)));
    close(&mut tree);
    let mut rules: Vec<Rule> = (0..=draw.below(4))
        .map(|name| draw_rule(draw, name))
        .collect();
    let then = (!draw.one_in(8)).then(|| (tree.clone(), rules.clone()));
    // Most days change little, so that each single change stands alone in some world.
    let mut changes = draw.below(4);
    while changes > 0 {
        changes -= 1;
        let at = draw.below(PLACES);
        match draw.below(12) {
            0 => tree[at] = None,
            1 => tree[at] = Some(new(at + 10)),
            2 if tree[at].is_none() => tree[at] = Some(new(at)),
            2 | 3 => {
                let to = 1 + draw.below(2);
                tree[at].iter_mut().for_each(|one| one.folder = to)
            }
            4 => tree[at].iter_mut().for_each(|one| one.stands = false),
            5 => tree[at].iter_mut().for_each(|one| one.claimed = true),
            11 => tree[at].iter_mut().for_each(|one| one.beside = !one.beside),
            6 if !rules.is_empty() => {
                let gone = draw.below(rules.len());
                rules.remove(gone);
            }
            7 if !rules.is_empty() => {
                let one = draw.below(rules.len());
                rules[one] = draw_rule(draw, rules[one].name);
            }
            8 if !rules.iter().any(|one| one.name == 7) => rules.push(draw_rule(draw, 7)),
            9 if !rules.is_empty() => {
                let from = draw.below(rules.len());
                let one = rules.remove(from);
                let to = draw.below(rules.len() + 1);
                rules.insert(to, one);
            }
            _ => {}
        }
        close(&mut tree);
    }
    let mut world = World {
        then,
        tree,
        rules,
        lapsed: BTreeMap::new(),
        told: BTreeMap::new(),
    };
    for rule in world.rules.clone() {
        if rule.answers() && world.old(rule.name).is_some_and(Rule::answers) && draw.one_in(6) {
            let why = [
                json!({"kind": "taken_out"}),
                json!({"kind": "changed"}),
                json!({"kind": "project_left", "project": id(99), "path": "elsewhere"}),
                json!({"kind": "asking_rule_went", "rule": "careful"}),
            ];
            world.lapsed.insert(rule.name, why[draw.below(4)].clone());
        }
    }
    // Drawn apart, so that the worlds are those of a server that says nothing of it.
    let mut apart = Draw(draw.0 ^ 0x1267);
    let answered: BTreeSet<usize> = (world.rules.iter())
        .flat_map(|rule| world.after(rule))
        .collect();
    let answered: Vec<usize> = answered.into_iter().collect();
    for (folder, from) in world.left() {
        let to = match apart.below(4) {
            0 => continue,
            1 => None,
            _ if answered.is_empty() => None,
            _ => Some(answered[apart.below(answered.len())]),
        };
        world.told.insert(folder, (from, to));
    }
    world
}

/// What a yes does to one rule or project. The first five are of a rule, the others of a project.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Effect {
    /// It answers nowhere now, and somewhere after the yes.
    BeginsToAnswer,
    /// It answers now, and in more projects after the yes.
    AnswersInMore,
    /// What was confirmed asks now, and does not after the yes: the rule went or says something else.
    EndsToAsk,
    /// It is confirmed with other words, or for the first time, or no more, and none of the above.
    Confirmed,
    /// It takes another place in the order.
    Order,
    /// A rule answers in it before the yes and after it, and may answer more by what is asked no more there, or
    /// by the order.
    Opens,
    /// It is a folder that the confirmation names and the list does not, so a rule of the project to which it then
    /// belongs may answer in it after the yes.
    Falls,
    /// It is such a folder, and the server says that no rule answers in it after the yes.
    FallsToNone,
    /// A rule begins to answer in it.
    BeginsToBeAnswered,
    /// It is confirmed anew or as something else, and no rule begins to answer in it.
    Place,
    /// It goes out of what is confirmed.
    PlaceGoes,
    /// Another file claims it, so no rule answers in it after the yes either. That is no change.
    StaysStopped,
}

impl World {
    fn old(&self, name: usize) -> Option<&Rule> {
        let (_, rules) = self.then.as_ref()?;
        rules.iter().find(|one| one.name == name)
    }

    /// What the rule of this name says in the form that was confirmed.
    fn spelled_before(&self, name: usize) -> Option<Value> {
        let (then, _) = self.then.as_ref()?;
        Some(Self::says_rule(then, self.old(name)?))
    }

    fn id_at(tree: &Tree, at: usize) -> String {
        id(tree[at].as_ref().expect("a project").id)
    }

    fn reach(tree: &Tree, rule: &Rule) -> Vec<usize> {
        (0..PLACES)
            .filter(|at| {
                tree[*at].is_some() && rule.at.is_none_or(|root| up(*at).any(|one| one == root))
            })
            .collect()
    }

    fn folders(one: &Project) -> &'static [usize] {
        [&[0][..], &[1], &[0, 1]][one.folder]
    }

    /// Whether a folder of the project at `at` that was confirmed does not load now.
    fn went(&self, at: usize) -> bool {
        let Some((then, _)) = &self.then else {
            return false;
        };
        let (Some(was), Some(now)) = (&then[at], &self.tree[at]) else {
            return false;
        };
        was.id == now.id
            && was.stands
            && Self::folders(was)
                .iter()
                .any(|one| !now.stands || !Self::folders(now).contains(one))
    }

    /// Where `rule` answers now, each place with its folder: where the project and each above it are the
    /// confirmed ones, no confirmed folder of any of them went, and no file claims one.
    fn spots_before(&self, rule: &Rule) -> BTreeSet<(usize, usize)> {
        let Some((then, old)) = &self.then else {
            return BTreeSet::new();
        };
        if !rule.answers() || self.lapsed.contains_key(&rule.name) || !old.contains(rule) {
            return BTreeSet::new();
        }
        let same = |at: usize| {
            up(at).all(|at| match (&then[at], &self.tree[at]) {
                (Some(was), Some(now)) => was.id == now.id && !now.claimed && !self.went(at),
                _ => false,
            })
        };
        let reach = Self::reach(&self.tree, rule)
            .into_iter()
            .filter(|at| same(*at));
        reach
            .flat_map(|at| {
                Self::folders(then[at].as_ref().expect("a project"))
                    .iter()
                    .map(move |one| (at, *one))
            })
            .collect()
    }

    fn before(&self, rule: &Rule) -> BTreeSet<usize> {
        self.spots_before(rule)
            .into_iter()
            .map(|one| one.0)
            .collect()
    }

    fn after(&self, rule: &Rule) -> BTreeSet<usize> {
        self.spots_after(rule)
            .into_iter()
            .map(|one| one.0)
            .collect()
    }

    /// The places in which `rule` answers in a folder after the yes and not before.
    fn more(&self, rule: &Rule) -> BTreeSet<usize> {
        self.spots_after(rule)
            .difference(&self.spots_before(rule))
            .map(|one| one.0)
            .collect()
    }

    /// Where `rule` answers after the yes: at each place of its reach with a folder that stands, where
    /// no file from elsewhere claims it or a project above it.
    fn spots_after(&self, rule: &Rule) -> BTreeSet<(usize, usize)> {
        let open = |at: usize| {
            self.tree[at].as_ref().is_some_and(|one| one.stands)
                && up(at).all(|at| self.tree[at].as_ref().is_some_and(|one| !one.claimed))
        };
        let reach = Self::reach(&self.tree, rule).into_iter();
        reach
            .filter(|at| rule.answers() && open(*at))
            .flat_map(|at| {
                Self::folders(self.tree[at].as_ref().expect("a project"))
                    .iter()
                    .map(move |one| (at, *one))
            })
            .collect()
    }

    /// The rules that stand at another place: the fewest that leave the others in their order.
    fn moved(&self) -> BTreeSet<usize> {
        let Some((_, old)) = &self.then else {
            return BTreeSet::new();
        };
        let both: Vec<(usize, usize)> = (self.rules.iter())
            .filter_map(|one| Some((one.name, old.iter().position(|was| was.name == one.name)?)))
            .collect();
        let mut sets: Vec<u32> = (0..1 << both.len()).collect();
        sets.sort_by_key(|set| set.count_ones());
        let fits = |set: &&u32| {
            let stay: Vec<usize> = (both.iter().enumerate())
                .filter(|(n, _)| *set & (1 << n) == 0)
                .map(|(_, one)| one.1)
                .collect();
            stay.windows(2).all(|two| two[0] < two[1])
        };
        let set = sets.iter().find(fits).expect("all of them leave none");
        let out = both.iter().enumerate().filter(|(n, _)| set & (1 << n) != 0);
        out.map(|(_, one)| one.0).collect()
    }

    /// What a yes does: each rule and each project with an effect, by its name or its path.
    fn effects(&self) -> BTreeMap<String, BTreeSet<Effect>> {
        let mut all: BTreeMap<String, BTreeSet<Effect>> = BTreeMap::new();
        let mut has = |what: String, effect| {
            all.entry(what).or_default().insert(effect);
        };
        let mut begins: BTreeSet<usize> = BTreeSet::new();
        for rule in &self.rules {
            let name = format!("n{}", rule.name);
            let (before, after) = (self.before(rule), self.after(rule));
            begins.extend(self.more(rule));
            let old = self.old(rule.name);
            if before.is_empty() && !after.is_empty() {
                has(name.clone(), Effect::BeginsToAnswer);
            } else if !self.more(rule).is_empty() {
                has(name.clone(), Effect::AnswersInMore);
            } else if self.spelled_before(rule.name) != Some(Self::says_rule(&self.tree, rule))
                || self.lapsed.contains_key(&rule.name)
            {
                has(name.clone(), Effect::Confirmed);
            }
            // One that asks the same in other projects may be said as either: its words stay.
            if old.is_some_and(|old| !old.answers())
                && self.spelled_before(rule.name) != Some(Self::says_rule(&self.tree, rule))
            {
                has(name.clone(), Effect::EndsToAsk);
            }
        }
        for at in self.opens() {
            has(PATHS[at].into(), Effect::Opens);
        }
        for folder in self.unsaid() {
            has(folder, Effect::Falls);
        }
        for (folder, (_, to)) in &self.told {
            has(
                folder.clone(),
                if to.is_some() {
                    Effect::Falls
                } else {
                    Effect::FallsToNone
                },
            );
        }
        for name in self.moved() {
            has(format!("n{name}"), Effect::Order);
        }
        for at in (0..PLACES).filter(|at| self.tree[*at].as_ref().is_some_and(|one| one.claimed)) {
            has(PATHS[at].into(), Effect::StaysStopped);
        }
        let Some((then, old)) = &self.then else {
            for at in (0..PLACES).filter(|at| self.tree[*at].is_some()) {
                let answered = begins.contains(&at);
                has(
                    PATHS[at].into(),
                    if answered {
                        Effect::BeginsToBeAnswered
                    } else {
                        Effect::Place
                    },
                );
            }
            return all;
        };
        for old in old
            .iter()
            .filter(|old| !self.rules.iter().any(|one| one.name == old.name))
        {
            has(
                format!("n{}", old.name),
                if old.answers() {
                    Effect::Confirmed
                } else {
                    Effect::EndsToAsk
                },
            );
        }
        for at in 0..PLACES {
            let place = |tree: &Tree| {
                tree[at].as_ref().map(|one| {
                    (
                        one.id,
                        one.folder,
                        one.stands,
                        one.beside,
                        ABOVE[at].map(|above| Self::id_at(tree, above)),
                    )
                })
            };
            let (was, now) = (place(then), place(&self.tree));
            if now.is_some() && now != was {
                has(
                    PATHS[at].into(),
                    if begins.contains(&at) {
                        Effect::BeginsToBeAnswered
                    } else {
                        Effect::Place
                    },
                );
            }
            // One whose id stands no more; the ids of a place stay at it here.
            if was.is_some() && was.as_ref().map(|one| one.0) != now.as_ref().map(|one| one.0) {
                has(PATHS[at].into(), Effect::PlaceGoes);
            }
        }
        all
    }

    fn says_project(tree: &Tree, at: usize) -> Value {
        let one = tree[at].as_ref().expect("a project");
        let other = json!({"folder": format!("/srv/next/{at}"), "repository": null,
            "project": id(98), "path": "next"});
        json!({"project": id(one.id), "path": PATHS[at],
            "others": one.beside.then_some(other).into_iter().collect::<Vec<_>>(),
            "parent": ABOVE[at].map(|above| Self::id_at(tree, above)),
            "folders": Self::folders(one).iter().map(|folder| json!({"node": null, "folder": format!("/srv/{at}/{folder}"),
                "stands": one.stands, "repository": null})).collect::<Vec<_>>()})
    }

    fn says_rule(tree: &Tree, rule: &Rule) -> Value {
        let within: Vec<String> = Self::reach(tree, rule)
            .iter()
            .map(|at| Self::id_at(tree, *at))
            .collect();
        let holds = rule.at.map_or_else(
            || json!({"kind": "everywhere"}),
            |_| json!({"kind": "projects", "projects": within}),
        );
        let does = match rule.does {
            Does::Yes => {
                json!({"kind": "yes", "classes": ["execute"], "patterns": [format!("make {}*", rule.says)], "also": []})
            }
            Does::Recommended => {
                json!({"kind": "recommended", "kinds": ["question"], "after": 60_000 * (rule.says + 1)})
            }
            Does::Ask => {
                json!({"kind": "ask", "classes": [], "patterns": [format!("rm {}*", rule.says)], "consequences": []})
            }
        };
        json!({"rule": format!("n{}", rule.name), "file": "/srv/hive/inbox.toml", "project": null,
            "names": rule.at.map(|at| PATHS[at]).into_iter().collect::<Vec<_>>(), "holds_in": holds, "does": does})
    }

    /// The answer of the daemon in this world, as the contract has it.
    fn answer(&self) -> Value {
        let empty: (Tree, Vec<Rule>) = Default::default();
        let (then, old) = self.then.as_ref().unwrap_or(&empty);
        let place_of = |tree: &Tree, id: usize| {
            (0..PLACES).find(|at| tree[*at].as_ref().is_some_and(|one| one.id == id))
        };
        let mut projects = Vec::new();
        for at in 0..PLACES {
            let Some(one) = &self.tree[at] else { continue };
            let says = Self::says_project(&self.tree, at);
            let was = place_of(then, one.id).map(|at| Self::says_project(then, at));
            let went = self.went(at);
            projects.push(
                json!({"new": was.is_none(), "was": was.filter(|was| *was != says), "says": says,
                "claimed_by": one.claimed.then_some("/srv/other/.hive/project.toml"),
                "not_loaded": went.then(|| format!("/srv/{at}/0")), "hidden_signs": false}),
            );
        }
        let moved = self.moved();
        let mut rules = Vec::new();
        for rule in &self.rules {
            let says = Self::says_rule(&self.tree, rule);
            let was = self.old(rule.name).map(|old| Self::says_rule(then, old));
            rules.push(json!({"new": was.is_none(), "was": was.filter(|was| *was != says), "says": says, "line": 3,
                "in_force": !rule.answers() || !self.before(rule).is_empty(),
                "lapsed": self.lapsed.get(&rule.name), "moved": moved.contains(&rule.name), "hidden_signs": false}));
        }
        let gone: Vec<Value> = (old.iter())
            .filter(|old| !self.rules.iter().any(|one| one.name == old.name))
            .map(|old| Self::says_rule(then, old))
            .collect();
        let gone_projects: Vec<Value> = (0..PLACES)
            .filter(|at| then[*at].as_ref().is_some_and(|one| place_of(&self.tree, one.id).is_none()))
            .map(|at| json!({"was": Self::says_project(then, at), "claimed_by": null, "not_loaded": null}))
            .collect();
        let confirmed = self.then.as_ref().map(|_| {
            json!({"event": EVENT, "at": "2030-01-07T08:00:00.000Z", "rules": format!("sha256:{}", "0".repeat(64))})
        });
        let placed =
            |tree: &Tree, at: usize| json!({"project": Self::id_at(tree, at), "path": PATHS[at]});
        let falls: Vec<Value> = (self.told.iter())
            .map(|(folder, (from, to))| {
                json!({"folder": folder, "from": placed(then, *from),
                "to": to.map(|to| placed(&self.tree, to))})
            })
            .collect();
        let mut item = json!({"declared": null, "version": SpelledRules::VERSION, "confirmed": confirmed, "refused": null,
            "projects": projects, "rules": rules, "gone_projects": gone_projects, "gone": gone, "falls": falls});
        let read: DeclaredRules = serde_json::from_value(item.clone()).expect("an answer");
        item["declared"] = json!(read.spelled().reference());
        super::tests::written(item, &read)
    }
}

/// Whether `line` names `what`, a rule or a path, as a word of its own.
fn names(line: &str, what: &str) -> bool {
    let part = |one: char| one.is_ascii_alphanumeric() || matches!(one, '/' | '-' | '_');
    line.match_indices(what).any(|(at, _)| {
        !line[..at].chars().next_back().is_some_and(part)
            && !line[at + what.len()..].chars().next().is_some_and(part)
    })
}

fn text(line: &Line) -> &str {
    match line {
        Line::Gap => "",
        Line::Says(words) | Line::Words(words) => words,
    }
}

/// The lines from the first one that `starts` to the next gap.
fn block(lines: &[Line], starts: impl Fn(&Line) -> bool) -> &[Line] {
    let Some(from) = lines.iter().position(starts) else {
        return &[];
    };
    let rest = &lines[from..];
    &rest[..rest
        .iter()
        .position(|line| *line == Line::Gap)
        .unwrap_or(rest.len())]
}

/// The groups of the section on the yes: the line of Hive's without the names in it, and what it names.
fn groups(section: &[Line], all: &BTreeSet<String>) -> Vec<(String, BTreeSet<String>)> {
    let mut groups: Vec<(String, BTreeSet<String>)> = Vec::new();
    for line in section {
        let named: BTreeSet<String> = all
            .iter()
            .filter(|one| names(text(line), one))
            .cloned()
            .collect();
        let below = matches!(line, Line::Words(_)) || text(line).starts_with("Rule ");
        match groups.last_mut() {
            Some((_, group)) if below => group.extend(named),
            _ => {
                let lead = named
                    .iter()
                    .filter_map(|one| text(line).find(one.as_str()))
                    .min();
                groups.push((
                    text(line)[..lead.unwrap_or(text(line).len())].to_owned(),
                    named,
                ));
            }
        }
    }
    groups
}

impl World {
    /// The places in which a rule answers before the yes and after it, and in which a confirmed asking rule
    /// goes or says something else, or in which a rule holds that takes another place in the order.
    fn opens(&self) -> BTreeSet<usize> {
        let Some((then, old)) = &self.then else {
            return BTreeSet::new();
        };
        let says = |name: usize| {
            let now = self.rules.iter().find(|one| one.name == name);
            now.map(|now| Self::says_rule(&self.tree, now))
        };
        let ends = (old.iter())
            .filter(|old| !old.answers() && Some(Self::says_rule(then, old)) != says(old.name))
            .flat_map(|old| Self::reach(then, old));
        let moved = self.moved();
        let moves = (self.rules.iter())
            .filter(|rule| moved.contains(&rule.name))
            .flat_map(|rule| Self::reach(&self.tree, rule));
        let touched: BTreeSet<usize> = ends.chain(moves).collect();
        let answered: BTreeSet<usize> = (self.rules.iter())
            .flat_map(|rule| {
                let after = self.after(rule);
                let before = self.before(rule).into_iter();
                before.filter(move |at| after.contains(at))
            })
            .collect();
        touched.intersection(&answered).copied().collect()
    }
}

impl World {
    /// The folders that a tree names, each with its place: those of each project, and the one beside it.
    fn named(tree: &Tree) -> BTreeMap<String, usize> {
        let mut named = BTreeMap::new();
        for (at, one) in tree.iter().enumerate() {
            let Some(one) = one else { continue };
            let own = Self::folders(one).iter();
            named.extend(own.map(|folder| (format!("/srv/{at}/{folder}"), at)));
            named.extend(one.beside.then(|| (format!("/srv/next/{at}"), at)));
        }
        named
    }

    /// The folders that were confirmed and that the tree of now does not name, each with its place then.
    fn left(&self) -> BTreeMap<String, usize> {
        let Some((then, _)) = &self.then else {
            return BTreeMap::new();
        };
        let now = Self::named(&self.tree);
        let mut left = Self::named(then);
        left.retain(|folder, _| !now.contains_key(folder));
        left
    }

    /// Those of which the server says nothing, where a rule answers after the yes.
    fn unsaid(&self) -> BTreeSet<String> {
        if self.rules.iter().all(|rule| self.after(rule).is_empty()) {
            return BTreeSet::new();
        }
        let left = self.left().into_keys();
        left.filter(|folder| !self.told.contains_key(folder))
            .collect()
    }
}

#[test]
fn what_a_yes_does_is_what_the_model_says() {
    let mut draw = Draw(1212);
    let mut wrong: BTreeMap<String, (usize, String)> = BTreeMap::new();
    // The effects that all that a group ever names has in common.
    let mut common: BTreeMap<String, BTreeSet<Effect>> = BTreeMap::new();
    let mut held = 0;
    let (mut checked, mut partly, mut opened, mut fell, mut goes) = (0, 0, 0, 0, 0);
    for _ in 0..40_000 {
        let world = draw_world(&mut draw);
        let item = world.answer();
        let read = shown(&item).expect("an answer of the route");
        if read.command.is_err() {
            assert_eq!(read.command, Err(Unsent::Nothing));
            continue;
        }
        held += 1;
        let lines = &read.lines;
        let page = || {
            let line = |line: &Line| match line {
                Line::Words(words) => format!("| {words}"),
                other => text(other).to_owned(),
            };
            lines.iter().map(line).collect::<Vec<_>>().join("\n")
        };
        let mut fails = |what: String| {
            let page = page();
            let one = wrong.entry(what).or_insert_with(|| (0, page.clone()));
            one.0 += 1;
            if page.len() < one.1.len() {
                one.1 = page;
            }
        };
        let effects = world.effects();
        let mut all: BTreeSet<String> = world
            .rules
            .iter()
            .map(|one| format!("n{}", one.name))
            .collect();
        all.extend(PATHS.map(str::to_owned));
        all.extend(effects.keys().cloned());

        let section = block(lines, |line| text(line) == words::YES);
        let section: Vec<Line> = section
            .iter()
            .skip(1)
            .take_while(|line| !text(line).starts_with(words::TAKEN_BACK))
            .cloned()
            .collect();
        let nothing = section
            .iter()
            .any(|line| text(line).starts_with(words::NOTHING));
        let changes = effects
            .values()
            .flatten()
            .any(|one| *one != Effect::StaysStopped);
        if nothing == changes {
            fails(format!(
                "YES says {} that nothing changes, and the effects are {:?}",
                if nothing { "" } else { "nowhere" },
                effects.values().flatten().collect::<BTreeSet<_>>()
            ));
        }
        let under = |start: &str| -> BTreeSet<&str> {
            let mut rest = section
                .iter()
                .skip_while(|line| !text(line).starts_with(start));
            rest.next();
            rest.take_while(|line| matches!(line, Line::Words(_)))
                .map(text)
                .collect()
        };
        let falls = world.unsaid();
        fell += usize::from(!falls.is_empty());
        for (folder, (from, to)) in &world.told {
            goes += usize::from(to.is_some());
            // The block in which the folder stands, perhaps among others of the same two projects.
            let at = (section.iter()).position(|line| *line == Line::Words(folder.clone()));
            let over = at.and_then(|at| {
                (section[..at].iter()).rposition(|line| matches!(line, Line::Says(_)))
            });
            let said = over.map_or(&[][..], |over| &section[over..]);
            let mut under = (said.iter().skip(1)).skip_while(|line| matches!(line, Line::Words(_)));
            let mut is = |says: &str, path: usize| {
                under
                    .next()
                    .is_some_and(|line| text(line).starts_with(says))
                    && under.next() == Some(&Line::Words(PATHS[path].to_owned()))
            };
            // One project may have two folders, of which the list names one no more.
            let stays = to.is_some_and(|to| {
                let then = &world.then.as_ref().expect("a confirmation").0;
                World::id_at(then, *from) == World::id_at(&world.tree, to)
            });
            let head = if stays {
                words::STAYS
            } else if to.is_some() {
                words::GOES
            } else {
                words::OUT
            };
            let right = said
                .first()
                .is_some_and(|line| text(line).starts_with(head))
                && (stays || is(words::LEAVES, *from))
                && to.is_none_or(|to| is(words::JOINS, to));
            if !right {
                fails(
                    "YES does not say which project a folder leaves, and to which it goes".into(),
                );
            }
        }
        if under(words::FALLS) != falls.iter().map(String::as_str).collect() {
            fails("YES does not say which folders it takes out of what was confirmed".into());
        }
        let opens: BTreeSet<&str> = world.opens().into_iter().map(|at| PATHS[at]).collect();
        opened += usize::from(!opens.is_empty());
        if under(words::OPENS) != opens {
            fails("YES does not say in which projects a rule may answer more by what is asked no more".into());
        }
        if section.is_empty() {
            fails("YES says nothing at all of what it does".into());
        }
        let mut groups = groups(&section, &all);
        // What a rule that holds everywhere leaves out is held below, and a yes does nothing to it.
        // What stands with a folder that falls is held above.
        groups.retain(|(lead, _)| {
            !lead.contains(words::LEFT_OUT)
                && !lead.starts_with(words::LEAVES)
                && !lead.starts_with(words::JOINS)
        });
        let named: BTreeSet<&String> = groups.iter().flat_map(|(_, named)| named).collect();
        for (what, effects) in &effects {
            if !named.contains(what) {
                fails(format!("YES does not name one with {effects:?}"));
            }
        }
        let begun: BTreeSet<usize> = world
            .rules
            .iter()
            .flat_map(|rule| world.more(rule))
            .collect();
        let begins = |what: &str| {
            PATHS
                .iter()
                .position(|path| *path == what)
                .is_some_and(|at| begun.contains(&at))
        };
        for (n, rule) in world
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.answers())
        {
            let (before, after) = (world.before(rule), world.after(rule));
            let more: BTreeSet<&str> = world.more(rule).into_iter().map(|at| PATHS[at]).collect();
            let head = format!("rule {} ", n + 1);
            let from = section.iter().position(|line| matches!(line, Line::Says(says) if says.contains(&head) && (says.contains("ANSWER FOR YOU") || says.contains("MORE PLACES"))));
            let Some(from) = from else {
                if !more.is_empty() {
                    fails("REACH a rule answers in more after the yes, and no line says so".into());
                }
                continue;
            };
            let mut rest = section[from + 1..]
                .iter()
                .skip_while(|line| matches!(line, Line::Words(_)));
            let says = rest.next().map(text).unwrap_or_default().to_owned();
            let told: BTreeSet<&str> = rest
                .take_while(|line| matches!(line, Line::Words(_)))
                .map(text)
                .collect();
            let right = if says.contains("in every project in which it holds") {
                told.is_empty()
                    && before.is_empty()
                    && after
                        == World::reach(&world.tree, rule)
                            .into_iter()
                            .collect::<BTreeSet<usize>>()
            } else if says.contains(words::LEFT_OUT) {
                let left = World::reach(&world.tree, rule).into_iter();
                let left = left.filter(|at| !after.contains(at)).map(|at| PATHS[at]);
                rule.at.is_none() && before.is_empty() && told == left.collect::<BTreeSet<&str>>()
            } else {
                told == more
            };
            checked += 1;
            if !right {
                fails(format!(
                    "REACH the projects in which a rule begins to answer are others than said, under {says:?}"
                ));
            }
        }
        for what in &named {
            if !effects.contains_key(*what) && !begins(what) {
                fails(format!(
                    "YES names one on which it has no effect: {}",
                    if what.starts_with('n') {
                        "a rule"
                    } else {
                        "a project"
                    }
                ));
            }
        }
        for (lead, named) in groups {
            for what in named {
                let mut mine = effects.get(&what).cloned().unwrap_or_default();
                if begins(&what) {
                    mine.insert(Effect::BeginsToBeAnswered);
                }
                let held = common.entry(lead.clone()).or_insert_with(|| mine.clone());
                *held = held.intersection(&mine).copied().collect();
            }
        }

        for (n, rule) in world
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.answers())
        {
            let said = block(lines, |line| text(line) == format!("Rule {}", n + 1));
            assert!(!said.is_empty(), "the rule is not in the lines");
            let whole = said.iter().any(|line| text(line).starts_with(words::WHOLE));
            let nowhere = said
                .iter()
                .any(|line| text(line).starts_with(words::NOWHERE));
            let reach: BTreeSet<usize> = World::reach(&world.tree, rule).into_iter().collect();
            let before = world.before(rule);
            for at in world.more(rule).intersection(&before) {
                partly += 1;
                let here = lines.split(|line| *line == Line::Gap).find(|here| {
                    here.contains(&Line::Words(PATHS[*at].to_owned()))
                        && text(&here[0]).starts_with("Project")
                });
                if whole
                    || !here.is_some_and(|here| {
                        here.iter()
                            .any(|line| text(line).contains("answers in it ONLY IN THESE FOLDERS"))
                    })
                {
                    fails("PARTLY a rule answers in some folders of a project alone, and that is not said".into());
                }
            }
            if whole && before != reach {
                fails(format!(
                    "RULE in force is said, and it answers {}",
                    if before.is_empty() {
                        "nowhere"
                    } else {
                        "in some of its projects alone"
                    }
                ));
            }
            if nowhere != before.is_empty() {
                fails(format!(
                    "RULE {} is said, and it answers {}",
                    if nowhere {
                        "NOT IN FORCE"
                    } else {
                        "no such thing"
                    },
                    if before.is_empty() {
                        "nowhere"
                    } else {
                        "somewhere"
                    }
                ));
            }
            let places = lines
                .iter()
                .position(|line| text(line).starts_with(words::PROJECTS))
                .unwrap_or(lines.len());
            for at in reach.difference(&before) {
                let told = up(*at).any(|at| {
                    let here = lines[places..]
                        .split(|line| *line == Line::Gap)
                        .find(|here| {
                            here.contains(&Line::Words(PATHS[at].to_owned()))
                                && text(&here[0]).starts_with("Project")
                        });
                    here.is_some_and(|here| {
                        here.iter()
                            .any(|line| words::NOT_AT.iter().any(|one| text(line).contains(one)))
                    })
                });
                if !told && !before.is_empty() {
                    fails("PROJECT does not say that a rule that is in force does not answer in it yet".into());
                }
            }
        }
        for (n, rule) in world
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| !rule.answers())
        {
            let said = block(lines, |line| text(line) == format!("Rule {}", n + 1));
            assert!(!said.is_empty(), "the rule is not in the lines");
            if world.old(rule.name).is_some_and(Rule::answers)
                && said
                    .iter()
                    .any(|line| text(line).contains("also asks as it was confirmed"))
            {
                fails("RULE is said to ask as it was confirmed, and it answered then".into());
            }
        }
    }
    println!(
        "MODEL {held} answers were held against it, {checked} rules that begin to answer or answer in more, {partly} times in some folders of a project alone; in {opened} of them a rule may answer more by what is asked no more, in {fell} a folder is taken out of what was confirmed, and {goes} folders go to a project that the server names"
    );
    for (lead, common) in &common {
        println!("MODEL group {lead:?}: all that it names has {common:?}");
    }
    let mixed: Vec<&String> = common
        .iter()
        .filter(|(_, one)| one.is_empty())
        .map(|(lead, _)| lead)
        .collect();
    for (what, (count, page)) in &wrong {
        println!("MODEL {count} times: {what}\n----\n{page}\n----");
    }
    let count: usize = wrong.values().map(|one| one.0).sum();
    println!(
        "MODEL {count} wrong in {} kinds, {} groups of no common effect: {mixed:?}",
        wrong.len(),
        mixed.len()
    );
    assert!(
        wrong.is_empty() && mixed.is_empty(),
        "the lines and the model differ"
    );
}

/// Drawn answers for the test of the web UI, each with its name and with what a yes does by this model:
/// how many rules begin to answer, how many answer in more places, of how many what they ask ends or
/// changes, whether the order does, whether a rule that answers already may answer more by these two,
/// how many folders a yes takes out of what was confirmed, and whether anything changes. Between them they
/// hold every effect, every two that meet in one of the worlds, and each kind of yes: by the first of these
/// figures that is not none, and one that changes nothing.
pub(super) fn shared() -> Vec<(String, Value, Value)> {
    let mut draw = Draw(1223);
    let mut met: BTreeSet<(Effect, Effect)> = BTreeSet::new();
    let mut kinds: BTreeSet<Option<Effect>> = BTreeSet::new();
    let mut shared = Vec::new();
    for n in 0..4_000 {
        let world = draw_world(&mut draw);
        let (item, effects) = (world.answer(), world.effects());
        let all: BTreeSet<Effect> = effects.values().flatten().copied().collect();
        let pairs = all
            .iter()
            .flat_map(|one| all.iter().map(move |other| (*one, *other)));
        let new: BTreeSet<(Effect, Effect)> = pairs.filter(|pair| !met.contains(pair)).collect();
        let changes = all.iter().any(|one| *one != Effect::StaysStopped);
        // The first ones are small, so that a person can read them.
        let small = world.rules.len() <= if n < 1_000 { 2 } else { 5 };
        let first = [
            Effect::BeginsToAnswer,
            Effect::AnswersInMore,
            Effect::Opens,
            Effect::Falls,
        ];
        let first = first.into_iter().find(|one| all.contains(one));
        // One that changes something and does none of these is of a kind of its own.
        let kind = first.or(changes.then_some(Effect::Place));
        let is_new = !new.is_empty() || !kinds.contains(&kind);
        if !is_new || !small || shown(&item).is_ok_and(|read| read.command.is_err()) {
            continue;
        }
        met.extend(new);
        kinds.insert(kind);
        let of = |effect| effects.values().filter(|all| all.contains(&effect)).count();
        // All of them are counted where a rule may answer in one.
        let falls = match of(Effect::Falls) {
            0 => 0,
            some => some + of(Effect::FallsToNone),
        };
        let yes = json!({"begins": of(Effect::BeginsToAnswer), "more": of(Effect::AnswersInMore),
            "asks": of(Effect::EndsToAsk), "order": all.contains(&Effect::Order),
            "opens": all.contains(&Effect::Opens), "falls": falls,
            "changes": changes});
        shared.push((format!("world {n}"), item, yes));
    }
    shared
}
