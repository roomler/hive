//! What a yes does and where a rule answers, against a model over drawn answers. The model knows nothing
//! of how the lines are made: it goes through every rule, project and folder of the answer as JSON, by
//! the words of the contract, and the lines are read back into the same facts.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;

use super::*;

/// The projects of a drawn answer. Each stands under one of those before it, or at the top.
const IDS: [&str; 4] = [CLIENTS, ACME, SHOP, OTHER];
/// The names of the rules, two of which read as words of Hive's, each in one of two files.
const NAMES: [&str; 3] = ["nothing", "none", "tests"];
const FILES: [&str; 2] = ["/srv/hive/inbox.toml", "/srv/work/shop/.hive/inbox.toml"];

/// What was drawn, taken one after the other.
struct Draws(std::vec::IntoIter<u8>);

impl Draws {
    fn below(&mut self, most: u8) -> usize {
        usize::from(self.0.next().unwrap_or(0) % most)
    }

    /// One time in `most`.
    fn once_in(&mut self, most: u8) -> bool {
        self.below(most) == 1
    }

    fn folders(&mut self, project: usize) -> Value {
        let mut folders = Vec::new();
        for one in 0..2 {
            if self.once_in(3) {
                continue;
            }
            let repository = self.once_in(4).then(
                || json!({"common": "/srv/git/one.git", "checkout": format!("/srv/one/{project}")}),
            );
            folders.push(
                json!({"node": null, "folder": format!("/srv/{project}/{one}"),
                "stands": !self.once_in(4), "repository": repository}),
            );
        }
        if self.once_in(4) {
            folders.push(
                json!({"node": "laptop", "folder": format!("/srv/{project}/0"),
                "stands": self.once_in(2), "repository": null}),
            );
        }
        json!(folders)
    }

    /// What another branch says at the place of the project `at`: now and then another project.
    fn others(&mut self, at: usize) -> Value {
        let other = json!({"folder": format!("/srv/next/{at}"), "repository": null,
            "project": "019af463-8f9b-7fff-8203-040506070809", "path": "next"});
        json!(
            self.once_in(4)
                .then_some(other)
                .into_iter()
                .collect::<Vec<_>>()
        )
    }

    /// The project of the place `at` under one of `tree`, or at the top. Its path ends with its place.
    fn project(&mut self, at: usize, tree: &[Value]) -> Value {
        let above = self.below(u8::try_from(tree.len() + 1).expect("a few projects"));
        let folders = self.folders(at);
        let mut project = placed(at, tree.get(above), &folders);
        project["others"] = self.others(at);
        project
    }

    /// A rule that holds everywhere or in some of the projects `list`: those of its own list, as the
    /// contract has it.
    fn rule(&mut self, name: &str, file: &str, list: &[&str]) -> Value {
        let holds_in = if self.once_in(3) {
            json!({"kind": "everywhere"})
        } else {
            let held: Vec<&str> = (list.iter().copied())
                .filter(|_| !self.once_in(2))
                .collect();
            json!({"kind": "projects", "projects": held})
        };
        let does = match self.below(3) {
            0 => json!({"kind": "ask", "classes": [], "patterns": [], "consequences": ["merges"]}),
            1 => json!({"kind": "recommended", "kinds": ["question"], "after": 60_000}),
            _ => json!({"kind": "yes", "classes": ["execute"], "patterns": [], "also": []}),
        };
        json!({"rule": name, "file": file, "project": null, "names": [], "holds_in": holds_in, "does": does})
    }
}

/// The project of the place `at` with `folders`, under `above`.
fn placed(at: usize, above: Option<&Value>, folders: &Value) -> Value {
    let path = above.map_or_else(String::new, |above| {
        format!("{}/", above["path"].as_str().expect("a path"))
    });
    let parent = above.map(|above| above["project"].clone());
    json!({"project": IDS[at], "path": format!("{path}{at}"), "parent": parent, "folders": folders, "others": []})
}

/// `list` in the order of the paths of what `of` gives, as the form has it.
fn by_path(mut list: Vec<Value>, of: impl Fn(&Value) -> &Value) -> Vec<Value> {
    list.sort_by_key(|one| of(one)["path"].as_str().map(str::to_owned));
    list
}

/// An answer by what was drawn: two trees of projects, the second of which is the first with changes, and
/// the rules that hold in them.
fn drawn(bytes: Vec<u8>) -> Value {
    let mut draws = Draws(bytes.into_iter());
    let (mut then, mut now): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    let (mut projects, mut gone_projects) = (Vec::new(), Vec::new());
    for at in 0..IDS.len() {
        let claimed = draws.once_in(6).then_some("/srv/elsewhere/project.toml");
        let not_loaded = draws.once_in(6).then(|| format!("/srv/{at}/0"));
        let state = draws.below(8);
        let was = (!matches!(state, 0 | 2)).then(|| draws.project(at, &then));
        then.extend(was.clone());
        let says = match (&was, state) {
            (_, 0) => continue,
            (Some(was), 1) => {
                gone_projects
                    .push(json!({"was": was, "claimed_by": claimed, "not_loaded": not_loaded}));
                continue;
            }
            // Another place or other folders, or the same as before where the project above is there.
            (Some(was), 3) => {
                let moved = draws.project(at, &now);
                json!({"project": was["project"], "path": moved["path"], "parent": moved["parent"], "folders": was["folders"], "others": was["others"]})
            }
            (Some(was), _) => {
                let folders = if state == 4 {
                    draws.folders(at)
                } else {
                    was["folders"].clone()
                };
                let above = now.iter().find(|one| one["project"] == was["parent"]);
                let mut says = placed(at, above, &folders);
                let others = was["others"].clone();
                says["others"] = if state == 5 { draws.others(at) } else { others };
                says
            }
            (None, _) => draws.project(at, &now),
        };
        now.push(says.clone());
        let new = was.is_none();
        let was = was.filter(|was| *was != says);
        projects.push(
            json!({"says": says, "was": was, "new": new, "claimed_by": claimed,
            "not_loaded": not_loaded, "hidden_signs": false}),
        );
    }
    let projects = by_path(projects, |one| &one["says"]);
    let gone_projects = by_path(gone_projects, |one| &one["was"]);
    let ids = |list: Vec<Value>| -> Vec<&'static str> {
        let list = by_path(list, |one| one);
        let id = |one: &Value| IDS.into_iter().find(|id| one["project"] == **id);
        list.iter().filter_map(id).collect()
    };
    let (then, now) = (ids(then), ids(now));
    let (mut rules, mut gone) = (Vec::new(), Vec::new());
    for file in FILES {
        for name in NAMES {
            let says = draws.rule(name, file, &now);
            let state = draws.below(7);
            match state {
                0 | 1 => continue,
                2 => {
                    gone.push(draws.rule(name, file, &then));
                    continue;
                }
                _ => {}
            }
            let new = state == 3;
            let was = Some(draws.rule(name, file, &then)).filter(|was| state == 4 && *was != says);
            let answers = says["does"]["kind"] != "ask";
            let lapsed =
                (answers && !new && draws.once_in(4)).then(|| json!({"kind": "taken_out"}));
            rules.push(
                json!({"says": says, "line": 4, "in_force": !draws.once_in(4),
                "lapsed": lapsed, "was": was, "new": new, "moved": draws.once_in(5),
                "hidden_signs": false}),
            );
        }
    }
    let confirmed = (!draws.once_in(5)).then(|| {
        json!({"event": EVENT, "at": "2030-01-07T08:00:00.000Z",
            "rules": format!("sha256:{}", "0".repeat(64))})
    });
    let mut item = json!({"declared": null, "version": SpelledRules::VERSION, "confirmed": confirmed, "refused": null,
        "projects": projects, "rules": rules, "gone_projects": gone_projects, "gone": gone, "falls": []});
    // The daemon says of some folders to which project they fall, also of one that another project has now.
    let placed = |one: &Value| json!({"project": one["project"], "path": one["path"]});
    let joins: Vec<Value> = (item["projects"].as_array().expect("projects").iter())
        .map(|one| placed(&one["says"]))
        .collect();
    let model = Model { item: &item };
    let mut falls = Vec::new();
    for from in model.confirmed() {
        let now = (model.now(&from["project"])).map(|now| Model::named(&now["says"]));
        for folder in Model::named(from) {
            if now.as_ref().is_some_and(|now| now.contains(&folder)) {
                continue;
            }
            let to = match draws.below(4) {
                0 => continue,
                1 => None,
                _ if joins.is_empty() => None,
                _ => Some(joins[draws.below(4) % joins.len()].clone()),
            };
            falls.push(json!({"folder": folder, "from": placed(from), "to": to}));
        }
    }
    item["falls"] = json!(falls);
    hashed(item)
}

/// The `n`th of the answers that the web UI is held to as well.
pub(super) fn nth(n: u64) -> Value {
    let mut state = n;
    let byte = || {
        // The steps of splitmix64.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z.to_be_bytes()[0]
    };
    drawn(std::iter::repeat_with(byte).take(200).collect())
}

/// A project and a folder of it, with all that the form says of the folder.
type Spot = (String, String);

/// The model.
struct Model<'a> {
    item: &'a Value,
}

impl Model<'_> {
    fn list(&self, name: &str) -> &Vec<Value> {
        self.item[name].as_array().expect("a list")
    }

    fn now(&self, id: &Value) -> Option<&Value> {
        self.list("projects")
            .iter()
            .find(|one| one["says"]["project"] == *id)
    }

    /// The project as it was confirmed.
    fn then(&self, id: &Value) -> Option<&Value> {
        let gone = self.list("gone_projects").iter().map(|one| &one["was"]);
        let mut gone = gone.filter(|one| one["project"] == *id);
        match self.now(id) {
            Some(now) if now["new"] == true => None,
            Some(now) if now["was"].is_null() => Some(&now["says"]),
            Some(now) => Some(&now["was"]),
            None => gone.next(),
        }
    }

    /// Whether a rule may answer in the project today: it and all above it stand as they did.
    fn open(&self, id: &Value) -> bool {
        id.is_null()
            || match (self.then(id), self.now(id)) {
                (Some(then), Some(now)) => {
                    now["claimed_by"].is_null()
                        && now["not_loaded"].is_null()
                        && then["path"] == now["says"]["path"]
                        && then["parent"] == now["says"]["parent"]
                        && self.open(&then["parent"])
                }
                _ => false,
            }
    }

    fn claimed(&self, id: &Value) -> bool {
        (self.now(id))
            .is_some_and(|now| !now["claimed_by"].is_null() || self.claimed(&now["says"]["parent"]))
    }

    /// The folders of a project of the form that stand on this node.
    fn standing(project: &Value) -> Vec<&Value> {
        let folders = project["folders"].as_array().expect("folders").iter();
        folders
            .filter(|one| one["node"].is_null() && one["stands"] == true)
            .collect()
    }

    fn spots_before(&self, id: &Value) -> BTreeSet<Spot> {
        let (Some(then), Some(now)) = (self.then(id), self.now(id)) else {
            return BTreeSet::new();
        };
        let still = |one: &&Value| {
            let now = Self::standing(&now["says"]);
            now.iter().any(|other| other["folder"] == one["folder"])
        };
        let folders = Self::standing(then).into_iter().filter(still);
        let spots = folders.map(|one| (id.to_string(), one.to_string()));
        spots.filter(|_| self.open(id)).collect()
    }

    fn spots_after(&self, id: &Value) -> BTreeSet<Spot> {
        let folders = self.now(id).map(|now| Self::standing(&now["says"]));
        let spots = folders
            .into_iter()
            .flatten()
            .map(|one| (id.to_string(), one.to_string()));
        spots.filter(|_| !self.claimed(id)).collect()
    }

    fn holds(rule: &Value, id: &Value) -> bool {
        rule["holds_in"]["kind"] == "everywhere"
            || rule["holds_in"]["projects"]
                .as_array()
                .expect("projects")
                .contains(id)
    }

    fn answers(rule: &Value) -> bool {
        rule["does"]["kind"] != "ask"
    }

    /// Where the declared rule answers now, and where after a yes.
    fn spots(&self, rule: &Value) -> [BTreeSet<Spot>; 2] {
        let says = &rule["says"];
        let was = if rule["was"].is_null() {
            says
        } else {
            &rule["was"]
        };
        let counts = rule["in_force"] == true && rule["lapsed"].is_null() && rule["new"] == false;
        let mut spots = [BTreeSet::new(), BTreeSet::new()];
        for id in IDS.map(|id| json!(id)) {
            if counts && Self::answers(says) && Self::answers(was) && Self::holds(was, &id) {
                spots[0].extend(self.spots_before(&id));
            }
            if Self::answers(says) && Self::holds(says, &id) {
                spots[1].extend(self.spots_after(&id));
            }
        }
        spots
    }

    /// The projects in which a rule answers before a yes and after it, and in which an asking rule that was
    /// confirmed ends or changes, or a rule gets another place in the order.
    fn kept(&self) -> BTreeSet<String> {
        let (mut answered, mut touched) = (BTreeSet::new(), BTreeSet::new());
        for rule in self.list("rules") {
            let [before, after] = self.spots(rule).map(|spots| {
                let ids = spots.into_iter().map(|spot| spot.0);
                ids.collect::<BTreeSet<String>>()
            });
            answered.extend(before.intersection(&after).cloned());
            for id in IDS.map(|id| json!(id)) {
                let asked = !rule["was"].is_null() && !Self::answers(&rule["was"]);
                let moved = rule["moved"] == true && Self::holds(&rule["says"], &id);
                if (asked && Self::holds(&rule["was"], &id)) || moved {
                    touched.insert(id.to_string());
                }
            }
        }
        for rule in self.list("gone").iter().filter(|rule| !Self::answers(rule)) {
            let held = IDS.map(|id| json!(id)).into_iter();
            touched.extend(
                held.filter(|id| Self::holds(rule, id))
                    .map(|id| id.to_string()),
            );
        }
        answered.intersection(&touched).cloned().collect()
    }

    /// The folders of this node that the form of `project` names.
    fn named(project: &Value) -> BTreeSet<String> {
        let folders = project["folders"].as_array().expect("folders").iter();
        let others = project["others"].as_array().expect("others").iter();
        (folders.filter(|one| one["node"].is_null()).chain(others))
            .map(|one| one["folder"].as_str().expect("a folder").to_owned())
            .collect()
    }

    /// The projects as they were confirmed.
    fn confirmed(&self) -> Vec<&Value> {
        let stood = self
            .list("projects")
            .iter()
            .filter(|one| one["new"] == false);
        let was = |one: &'_ Value| if one["was"].is_null() { "says" } else { "was" };
        (stood.map(|one| &one[was(one)]))
            .chain(self.list("gone_projects").iter().map(|one| &one["was"]))
            .collect()
    }

    /// The folders that were confirmed and that no project names now, where a rule answers after a yes.
    fn falls(&self) -> BTreeSet<String> {
        let mut rules = self.list("rules").iter();
        if rules.all(|rule| self.spots(rule)[1].is_empty()) {
            return BTreeSet::new();
        }
        let now = self.list("projects").iter();
        let now: BTreeSet<String> = now.flat_map(|one| Self::named(&one["says"])).collect();
        let then = self.confirmed().into_iter().flat_map(Self::named);
        then.filter(|folder| !now.contains(folder)).collect()
    }

    /// Those of [`Model::falls`] of which the daemon says nothing.
    fn unsaid(&self) -> BTreeSet<String> {
        let mut falls = self.falls();
        for one in self.list("falls") {
            falls.remove(one["folder"].as_str().expect("a folder"));
        }
        falls
    }

    /// Those of [`Model::falls`] in which a rule may answer after a yes.
    fn open_falls(&self) -> BTreeSet<String> {
        let mut falls = self.unsaid();
        let goes = (self.list("falls").iter()).filter(|one| !one["to"].is_null());
        let goes = goes.map(|one| one["folder"].as_str().expect("a folder").to_owned());
        falls.extend(goes.filter(|folder| self.falls().contains(folder)));
        falls
    }

    /// How many folders the question counts: each that the confirmation loses, where a rule may answer in one.
    fn counted(&self) -> usize {
        let said = self.list("falls").iter();
        let goes = said.clone().any(|one| !one["to"].is_null());
        if !goes && self.unsaid().is_empty() {
            return 0;
        }
        let mut all = self.falls();
        all.extend(said.map(|one| one["folder"].as_str().expect("a folder").to_owned()));
        all.len()
    }

    /// What differs by a yes.
    fn yes(&self) -> BTreeSet<String> {
        let mut facts = BTreeSet::new();
        if self.item["confirmed"].is_null() {
            facts.insert("first".to_owned());
        }
        for (n, rule) in self.list("rules").iter().enumerate() {
            let mut says = |what: &str| facts.insert(format!("{}: {what}", n + 1));
            let was = Some(&rule["was"]).filter(|was| !was.is_null());
            let in_force = rule["in_force"] == true;
            let differs = rule["new"] == true || was.is_some() || !rule["lapsed"].is_null();
            if Self::answers(&rule["says"]) {
                let [before, after] = self.spots(rule);
                let more: BTreeSet<Spot> = after.difference(&before).cloned().collect();
                let folder = |spot: &Spot| {
                    let folder: Value = serde_json::from_str(&spot.1).expect("a folder");
                    (spot.0.clone(), folder["folder"].to_string())
                };
                let kept: BTreeSet<Spot> = after.iter().map(folder).collect();
                let less = before.iter().filter(|spot| !kept.contains(&folder(spot)));
                let less: BTreeSet<Spot> = less.cloned().collect();
                if !more.is_empty() {
                    let how = if before.is_empty() { "begins" } else { "more" };
                    says(&format!("{how} {}", self.places(&more)));
                }
                if !less.is_empty() {
                    says(&format!("less {}", self.places(&less)));
                }
                if more.is_empty() && less.is_empty() && differs {
                    says(if after.is_empty() {
                        "no place"
                    } else {
                        "words"
                    });
                }
            } else if !in_force {
                says("asks");
            } else if differs {
                says("keeps");
            }
            match was.map(Self::answers) {
                Some(false) => {
                    says("ends as it was");
                }
                Some(true) if !Self::answers(&rule["says"]) => {
                    says("answered");
                }
                _ => {}
            }
            if rule["moved"] == true {
                says("moves");
            }
        }
        for (n, rule) in self.list("gone").iter().enumerate() {
            let n = self.list("rules").len() + n + 1;
            let what = if Self::answers(rule) { "goes" } else { "ends" };
            facts.insert(format!("{n}: {what}"));
        }
        let kept = self.kept();
        for one in self.list("projects") {
            if kept.contains(&one["says"]["project"].to_string()) {
                facts.insert(format!("kept {}", place_of(&one["says"]["path"])));
            }
            if one["new"] == true || !one["was"].is_null() {
                let id = one["says"]["project"].to_string();
                let begins = |rule: &Value| {
                    let [before, after] = self.spots(rule);
                    after.difference(&before).any(|spot| spot.0 == id)
                };
                let opens = self.list("rules").iter().any(begins);
                let what = if opens {
                    "opens"
                } else if kept.contains(&id) {
                    "takes more"
                } else {
                    "takes"
                };
                facts.insert(format!("{what} {}", place_of(&one["says"]["path"])));
            }
        }
        for one in self.list("gone_projects") {
            facts.insert(format!("leaves {}", place_of(&one["was"]["path"])));
        }
        let falls = self.unsaid().into_iter();
        facts.extend(falls.map(|folder| format!("falls {folder}")));
        for one in self.list("falls") {
            if one["from"]["project"] == one["to"]["project"] {
                facts.insert(format!(
                    "{} stays with {}",
                    one["folder"], one["to"]["path"]
                ));
                continue;
            }
            let ids = (one["from"]["path"] == one["to"]["path"])
                .then(|| (&one["from"]["project"], &one["to"]["project"]));
            let (from, to) = (&one["from"]["path"], &one["to"]["path"]);
            facts.insert(format!("{} leaves {from} for {to} {ids:?}", one["folder"]));
        }
        facts
    }

    /// The places of the projects of `spots`: `*` where the list has no other project.
    fn places(&self, spots: &BTreeSet<Spot>) -> String {
        let at = |spot: &Spot| {
            let mut ids = IDS.iter().enumerate();
            ids.find(|(_, id)| spot.0.trim_matches('"') == **id)
                .expect("a project")
                .0
        };
        let at: BTreeSet<usize> = spots.iter().map(at).collect();
        format!("{at:?}")
    }
}

/// The place that a drawn path ends with.
fn place_of(path: &Value) -> String {
    let path = path.as_str().expect("a path");
    path.rsplit('/').next().expect("a place").to_owned()
}

/// A part of the lines: Hive's words with the number of a rule as `#`, that number, and the texts.
struct Said {
    says: String,
    number: Option<usize>,
    words: Vec<String>,
}

/// `lines` as the sentences with the texts under them.
fn sentences(lines: &[Line]) -> Vec<Said> {
    let mut said: Vec<Said> = Vec::new();
    for line in lines {
        match line {
            Line::Gap => {}
            Line::Says(words) => {
                let number = words.split("ule ").nth(1).and_then(|rest| {
                    rest.split(|one: char| !one.is_ascii_digit())
                        .next()?
                        .parse()
                        .ok()
                });
                let says = number.map_or_else(
                    || words.clone(),
                    |number: usize| words.replacen(&format!("ule {number}"), "ule #", 1),
                );
                said.push(Said {
                    says,
                    number,
                    words: Vec::new(),
                });
            }
            Line::Words(words) => said
                .last_mut()
                .expect("a sentence")
                .words
                .push(words.clone()),
        }
    }
    said
}

/// The part of the lines that begins with `head`, up to the next gap.
fn part(lines: &[Line], head: impl Fn(&[Line]) -> bool) -> Option<&[Line]> {
    lines
        .split(|line| *line == Line::Gap)
        .find(|part| head(part))
}

/// Reads the last lines back into the facts of the model.
fn told(item: &Value, lines: &[Line]) -> BTreeSet<String> {
    let head = Line::Says("WHAT A YES DOES".into());
    let last = part(lines, |part| part.first() == Some(&head)).expect("the last lines");
    let rules: Vec<&Value> = (item["rules"].as_array().expect("rules").iter())
        .map(|rule| &rule["says"])
        .chain(item["gone"].as_array().expect("gone"))
        .collect();
    let same_name = |rule: &Value| {
        rules
            .iter()
            .filter(|one| one["rule"] == rule["rule"])
            .count()
    };
    let places = |words: &[String]| {
        let at = |path: &String| place_of(&json!(path)).parse().expect("a place");
        words.iter().map(at).collect::<BTreeSet<usize>>()
    };
    let mut facts = BTreeSet::new();
    let mut said = sentences(&last[1..]).into_iter().peekable();
    while let Some(one) = said.next() {
        let what = match one.says.as_str() {
            "It is the first yes to standing rules here." => "first",
            "It lets rule # ANSWER FOR YOU, which answers nothing now:" => "begins",
            "It lets rule # answer for you in MORE PLACES than now:" => "more",
            "It ENDS a part of what rule # answers for you now:" => "less",
            "It confirms rule #, which has no place to answer in now:" => "no place",
            "It confirms what rule # says now, in place of what it said:" => "words",
            "It brings rule # into force, which asks you:" => "asks",
            "It confirms rule #, which asks you already. From then on it asks until a later yes, also where its file loses it:" => {
                "keeps"
            }
            "It ENDS what rule # asked as it was confirmed, and leaves what it says now:" => {
                "ends as it was"
            }
            "It takes out what was confirmed of rule #, which answered for you then and asks you now:" => {
                "answered"
            }
            "It gives rule # its new place in the order:" => "moves",
            "It takes out rule #, which is among the rules no more and answers nothing already:" => {
                "goes"
            }
            "It ENDS rule #, which is among the rules no more and still asks you:" => "ends",
            "It confirms these projects as they are shown above, and a rule begins to answer in each:" => {
                "opens"
            }
            "It confirms these projects as they are shown above, in which a rule may answer more by what stands before this:" => {
                "takes more"
            }
            words if words == yes::STAYS => {
                let to = said.next().expect("the project with which it stays");
                assert_eq!(to.says, yes::JOINS);
                facts.extend(
                    (one.words.iter()).map(|folder| {
                        format!("{} stays with {}", json!(folder), json!(to.words[0]))
                    }),
                );
                continue;
            }
            words if words == yes::GOES || words == yes::ENDS => {
                let from = said.next().expect("the project that it leaves");
                assert_eq!(from.says, yes::LEAVES);
                let to = (words == yes::GOES).then(|| {
                    let to = said.next().expect("the project to which it goes");
                    assert_eq!(to.says, yes::JOINS);
                    to.words[0].clone()
                });
                let ids = said.next_if(|one| one.says.starts_with("Both stand at one path"));
                let ids = ids.map(|one| {
                    let mut ids = one.says.split("the id ").skip(1);
                    let mut id = || json!(ids.next().expect("an id")[..36]);
                    (id(), id())
                });
                let (from, to) = (json!(from.words[0]), json!(to));
                facts.extend(
                    (one.words.iter())
                        .map(|folder| format!("{} leaves {from} for {to} {ids:?}", json!(folder))),
                );
                continue;
            }
            words if words == yes::FALLS => {
                facts.extend(one.words.iter().map(|folder| format!("falls {folder}")));
                continue;
            }
            "It confirms these projects as they are shown above, and no rule begins to answer in a folder that is listed with one now:" => {
                "takes"
            }
            words if words == yes::OPENS => "kept",
            "It takes these projects out of what was confirmed. No rule answers in them now either:" => {
                "leaves"
            }
            "It changes nothing: all of this was confirmed already." => "nothing",
            // Neither says that anything differs.
            words
                if words.starts_with("After a yes, too,")
                    || words.starts_with("To take a yes back") =>
            {
                continue;
            }
            words => panic!("{words}"),
        };
        let Some(number) = one.number else {
            if one.words.is_empty() {
                facts.insert(what.to_owned());
            }
            let each = places(&one.words);
            facts.extend(each.iter().map(|at| format!("{what} {at}")));
            continue;
        };
        let rule = rules[number - 1];
        assert_eq!(
            json!(one.words),
            json!([rule["rule"]]),
            "the name of rule {number}"
        );
        if same_name(rule) > 1 {
            let file = said.next().expect("the file of one of two rules of a name");
            assert_eq!(file.says, "That is the one of this file:");
            assert_eq!(json!(file.words), json!([rule["file"]]));
        }
        let mut fact = format!("{number}: {what}");
        if ["begins", "more", "less"].contains(&what) {
            let places = match said.next().expect("the projects") {
                all if all.says == "It does so in every project in which it holds." => {
                    // One without a folder of this node counts for none: nothing asks in it here.
                    let projects = item["projects"].as_array().expect("projects").iter();
                    let local = |one: &&Value| {
                        let mut folders =
                            one["says"]["folders"].as_array().expect("folders").iter();
                        folders.any(|folder| folder["node"].is_null())
                    };
                    let held = projects.filter(|one| Model::holds(rule, &one["says"]["project"]));
                    let paths = held.filter(local).map(|one| one["says"]["path"].as_str());
                    places(
                        &paths
                            .map(|one| one.expect("a path").to_owned())
                            .collect::<Vec<_>>(),
                    )
                }
                most if most.says.starts_with("It does so in every project of the list that has a folder here, but not in these") => {
                    assert_eq!(rule["holds_in"]["kind"], "everywhere");
                    let left = places(&most.words);
                    assert!(!left.is_empty());
                    let projects = item["projects"].as_array().expect("projects").iter();
                    let local = projects.filter(|one| {
                        let folders = one["says"]["folders"].as_array().expect("folders");
                        folders.iter().any(|folder| folder["node"].is_null())
                    });
                    let paths = local.map(|one| one["says"]["path"].as_str().expect("a path"));
                    let all = places(&paths.map(str::to_owned).collect::<Vec<_>>());
                    all.difference(&left).copied().collect()
                }
                some => places(&some.words),
            };
            fact += &format!(" {places:?}");
        }
        facts.insert(fact);
    }
    facts
}

/// The sentences of a rule that say where it answers.
const PLAIN: &str = "In force, as it was confirmed.";
const DIFFERS: &str = "In force, as it was confirmed. What differs since stands below.";

/// What the rule at the place `n` says of where it answers, against the model.
fn said_at_the_rule(model: &Model<'_>, lines: &[Line], n: usize, rule: &Value) {
    let head = Line::Says(format!("Rule {}", n + 1));
    let part = part(lines, |part| part.first() == Some(&head)).expect("the rule");
    let said = sentences(part);
    let under = |start: &str| -> BTreeSet<String> {
        let one = said.iter().find(|one| one.says.starts_with(start));
        one.into_iter()
            .flat_map(|one| one.words.iter().cloned())
            .collect()
    };
    let mut want: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut some = false;
    for id in IDS.map(|id| json!(id)) {
        let Some(now) = model.now(&id).filter(|_| Model::holds(&rule["says"], &id)) else {
            continue;
        };
        let key = id.to_string();
        let of = |spots: &BTreeSet<Spot>| -> BTreeSet<Spot> {
            spots.iter().filter(|spot| spot.0 == key).cloned().collect()
        };
        let [before, after] = model.spots(rule).map(|spots| of(&spots));
        let (new, differs) = (now["new"] == true, !now["was"].is_null());
        let how = if !before.is_empty() {
            if after.is_subset(&before) {
                "It answers in these projects:"
            } else {
                "It answers in these only"
            }
        } else if !after.is_empty() {
            "It answers nothing in these BEFORE A YES"
        } else if new
            || differs
            || !now["not_loaded"].is_null()
            || model.claimed(&id)
            || !Model::standing(&now["says"]).is_empty()
        {
            "It answers nothing in these, also after a yes"
        } else {
            continue;
        };
        some = true;
        let path = now["says"]["path"].as_str().expect("a path");
        want.entry(how).or_default().insert(path.to_owned());
    }
    let whole = some && want.keys().eq(["It answers in these projects:"].iter());
    let is_whole = said
        .iter()
        .any(|one| [PLAIN, DIFFERS].contains(&one.says.as_str()));
    assert_eq!(is_whole, whole, "rule {}: {want:?}", n + 1);
    if !whole {
        // One that holds everywhere names those in which it does not answer, and no other.
        let most = "It answers in every project of the list below of which a folder stands here, but for those that follow.";
        let everywhere = rule["says"]["holds_in"]["kind"] == "everywhere";
        let answers = want.contains_key("It answers in these projects:");
        let is_most = said.iter().any(|one| one.says == most);
        assert_eq!(is_most, everywhere && answers, "rule {}", n + 1);
        if is_most {
            want.remove("It answers in these projects:");
        }
        for how in [
            "It answers in these projects:",
            "It answers in these only",
            "It answers nothing in these BEFORE A YES",
            "It answers nothing in these, also after a yes",
        ] {
            let want = want.remove(how).unwrap_or_default();
            assert_eq!(under(how), want, "rule {}: {how}", n + 1);
        }
    }
}

proptest! {
    /// Every rule and every project that a yes changes has its line, no other has one, and that nothing
    /// changes is said where nothing does.
    #[test]
    fn what_a_yes_does_is_what_differs_between_before_and_after(bytes in prop::collection::vec(any::<u8>(), 200)) {
        let item = drawn(bytes);
        prop_assume!(!(item["rules"] == json!([]) && item["gone"] == json!([])));
        let shown = read(&item);
        prop_assert!(shown.command.is_ok());
        let model = Model { item: &item };
        prop_assert_eq!(&shown.falls, &yes::count_of_falls(model.counted()));
        let mut want = model.yes();
        if want.is_empty() {
            want.insert("nothing".to_owned());
        }
        prop_assert_eq!(told(&item, &shown.lines), want);
    }

    /// A rule that answers is in force as it was confirmed only where it answers in all of its projects,
    /// and else says of each of them whether it does. Each project says it as well.
    #[test]
    fn a_rule_in_force_says_in_which_projects_it_answers(bytes in prop::collection::vec(any::<u8>(), 200)) {
        let item = drawn(bytes);
        let model = Model { item: &item };
        let lines = read(&item).lines;
        for (n, rule) in model.list("rules").iter().enumerate() {
            // One of another reason says that instead.
            let changed = rule["in_force"] == false && !rule["was"].is_null();
            let waits = rule["new"] == true || !rule["lapsed"].is_null() || changed;
            if Model::answers(&rule["says"]) && !waits {
                said_at_the_rule(&model, &lines, n, rule);
            }
        }
        let falls = model.open_falls();
        for one in model.confirmed() {
            let id = one["project"].as_str().expect("an id");
            let says = |part: &[Line], start: &str| {
                part.iter().any(|line| matches!(line, Line::Says(says) if says.starts_with(start)))
            };
            let its = format!("Its id is {id}");
            let part = part(&lines, |part| says(part, &its)).expect("the project");
            let said = says(part, "A folder that was confirmed with it");
            prop_assert_eq!(said, !Model::named(one).is_disjoint(&falls), "{}", id);
        }
        for one in model.list("projects") {
            let id = &one["says"]["project"];
            let answers = |rule: &&Value| Model::answers(&rule["says"]) && Model::holds(&rule["says"], id);
            let any = model.list("rules").iter().any(|rule| answers(&rule));
            let (before, after) = (model.spots_before(id), model.spots_after(id));
            let path = Line::Words(one["says"]["path"].as_str().expect("a path").to_owned());
            let part = part(&lines, |part| {
                part.get(1) == Some(&path) && matches!(&part[0], Line::Says(says) if says.starts_with("Project"))
            });
            let said = sentences(part.expect("the project"));
            let is = |start: &str| said.iter().any(|one| one.says.starts_with(start));
            prop_assert_eq!(is("NOT YET: no rule answers in it before a yes."), any && before.is_empty() && !after.is_empty());
            prop_assert_eq!(is("Before a yes a rule answers in it ONLY"), any && !before.is_empty() && !after.is_subset(&before));
        }
    }
}
