//! The same rule in two instruction files that one session loads, or twice in one.
//!
//! Two items are the same where they hold the same signs but for the blanks between their words. Two
//! that are only alike are left to a reader: `in C++` and `in C#` differ in a sign, and one of two
//! such rules may be the exception to the other. No row of a table is looked at, whose words mean what
//! its header says, and no item that others hang on.
//!
//! The fault is of the file that fewer sessions load, since the other says it already: of a project
//! below, of a node, of a folder below, and within one file of the later place. Between the person's
//! own file and any other it is the person's own, as the module above says.
//!
//! Memory is not compared. It lies on one node and is read by one harness, so a rule of a file that
//! everybody has is no copy of it.

use std::collections::BTreeMap;

use hive_core::id::ProjectId;

use super::text::{Item, Sort};
use super::{Evidence, Fault, Kind, Layer, LayerSort, Opening, Owner, Place};

/// The words that an item must have. A shorter one is a phrase, which may stand twice.
pub const WORDS_AT_LEAST: usize = 6;

/// What an item of a layer says, with one blank between its words, `None` where it is no rule that
/// can be compared: too short, a row of a table, or one that others hang on.
pub(super) fn said(layer: &Layer, item: &Item) -> Option<String> {
    let is_row = layer.text.lines()[item.lines.start].sort == Sort::Row;
    let words = layer.text.words(item);
    let enough = words.split(' ').count() >= WORDS_AT_LEAST;
    (enough && !is_row && !item.leads).then_some(words)
}

/// The rules that stand twice.
pub(super) fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let mut all: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    // The lines of the tree, each read once.
    let mut within: BTreeMap<ProjectId, Vec<ProjectId>> = BTreeMap::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        if layer.sort != LayerSort::Instructions {
            continue;
        }
        if let Owner::Project(project) = layer.owner {
            let line = || opening.within_seal(project);
            within.entry(project).or_insert_with(line);
        }
        for item in layer.text.items() {
            if let Some(said) = said(layer, item) {
                let same = all.entry(said).or_default();
                same.push(Place::new(at, item.lines.clone()));
            }
        }
    }
    let mut found = Vec::new();
    for places in all.values() {
        // The first place in each layer. A later one repeats that, and that one another layer.
        let mut firsts: BTreeMap<usize, &Place> = BTreeMap::new();
        for place in places {
            firsts.entry(place.layer).or_insert(place);
        }
        for place in places {
            let first = firsts[&place.layer];
            let other = if first == place {
                let mut others = firsts.values();
                others.find(|other| repeats(opening, &within, place.layer, other.layer))
            } else {
                Some(&first)
            };
            if let Some(other) = other {
                found.push(Fault {
                    kind: Kind::Repeated,
                    owner: opening.layers[place.layer].owner,
                    place: Some(place.clone()),
                    evidence: Evidence::Same {
                        other: (*other).clone(),
                    },
                });
            }
        }
    }
    found
}

/// Whether each session that loads the layer `a` loads the layer `b` as well, so that `a` repeats
/// what both say. Of two that are loaded by the same sessions the later one repeats.
fn repeats(
    opening: &Opening<'_>,
    within: &BTreeMap<ProjectId, Vec<ProjectId>>,
    a: usize,
    b: usize,
) -> bool {
    let (one, two) = (&opening.layers[a], &opening.layers[b]);
    if a == b || !is_read_with(one, two) {
        return false;
    }
    let (folder, _) = parted(&one.path);
    let (other_folder, _) = parted(&two.path);
    let below = other_folder.is_empty()
        || folder == other_folder
        || folder
            .strip_prefix(other_folder)
            .is_some_and(|rest| rest.starts_with('/'));
    // What both are read by alike is told of the later one, but where only one names the other.
    let is_later = folder != other_folder || a > b || !is_read_with(two, one);
    match (one.owner, two.owner) {
        (Owner::Person, Owner::Person) => below && is_later,
        (Owner::Person, _) => true,
        (_, Owner::Person) => false,
        (Owner::Node(one), Owner::Node(two)) => one == two && below && is_later,
        (Owner::Node(_), Owner::Project(_)) => true,
        (Owner::Project(_), Owner::Node(_)) => false,
        // A session in one repository of a project does not load the files of another.
        (Owner::Project(p), Owner::Project(q)) if p == q => {
            one.repository == two.repository && below && is_later
        }
        // Of a project above only the file at its root is read in one below.
        (Owner::Project(p), Owner::Project(q)) => {
            other_folder.is_empty() && within.get(&p).is_some_and(|line| line.contains(&q))
        }
    }
}

/// Whether the harness that reads one file reads another as well: the two have the name of one
/// harness, or the first one names the second, beside it, with an `@`, as a harness has it read a
/// file.
fn is_read_with(one: &Layer, two: &Layer) -> bool {
    let ((folder, name), (other_folder, other_name)) = (parted(&one.path), parted(&two.path));
    let of_harness = |name: &str| name.replace(".local.", ".").to_lowercase();
    let names = || {
        let mut words = one.text.whole().split_whitespace();
        words.any(|word| {
            let file = word.strip_prefix('@');
            file.is_some_and(|file| file.trim_start_matches("./") == other_name)
        })
    };
    let beside = one.owner == two.owner && folder == other_folder;
    of_harness(name) == of_harness(other_name) || (beside && names())
}

/// The folder and the name of a path.
fn parted(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

#[cfg(test)]
mod tests {
    use hive_core::spine::Project;

    use super::super::tests::{id, layer, project};
    use super::*;

    const RULE: &str = "- Run `just test` before every push to the main branch.\n";

    /// The places that repeat something, each with the layer that keeps it: the number of the layer
    /// and of the line, and the number of the other layer.
    fn repeated(layers: &[Layer], projects: &[Project]) -> Vec<(usize, usize, usize)> {
        let found = find(&Opening {
            layers,
            projects,
            ..Opening::default()
        });
        let read = found.into_iter().map(|fault| {
            let place = fault.place.expect("a place");
            assert_eq!(fault.owner, layers[place.layer].owner);
            let Evidence::Same { other } = fault.evidence else {
                panic!("{:?}", fault.evidence);
            };
            (place.layer, place.first, other.layer)
        });
        read.collect()
    }

    fn of(n: usize, text: &str) -> Layer {
        layer(Owner::Project(id(n)), text)
    }

    fn at(n: usize, path: &str, text: &str) -> Layer {
        let mut layer = of(n, text);
        layer.path = path.into();
        layer
    }

    #[test]
    fn the_file_that_fewer_sessions_load_repeats_the_rule() {
        let projects = [
            project(1, None, false),
            project(2, Some(1), false),
            project(3, Some(1), false),
        ];
        let below = format!("# Shop\n\n{RULE}");
        assert_eq!(
            repeated(&[of(1, RULE), of(2, &below)], &projects),
            [(1, 2, 0)]
        );
        assert_eq!(
            repeated(&[of(2, RULE), of(1, RULE)], &projects),
            [(0, 0, 1)],
            "whatever the order of the layers"
        );
        assert_eq!(
            repeated(&[of(2, RULE), of(3, RULE)], &projects),
            [],
            "siblings"
        );
        assert_eq!(
            repeated(&[of(1, &RULE.repeat(3))], &projects),
            [(0, 1, 0), (0, 2, 0)]
        );
        let node = layer(Owner::Node(id(8)), RULE);
        assert_eq!(repeated(&[node, of(1, RULE)], &projects), [(0, 0, 1)]);
    }

    /// Nobody but the person sees the person's own file, so no other has the fault.
    #[test]
    fn between_the_person_and_a_project_the_fault_is_the_persons_own() {
        let projects = [project(1, None, true)];
        let own = layer(Owner::Person, RULE);
        assert_eq!(
            repeated(&[own.clone(), of(1, RULE)], &projects),
            [(0, 0, 1)],
            "inside a seal as well, where the person's own file applies"
        );
        assert_eq!(repeated(&[of(1, RULE), own], &projects), [(1, 0, 0)]);
    }

    #[test]
    fn nothing_is_compared_across_the_edge_of_a_seal() {
        let projects = [
            project(1, None, false),
            project(2, Some(1), true),
            project(3, Some(2), false),
        ];
        let layers = [of(1, RULE), of(2, RULE), of(3, RULE)];
        assert_eq!(repeated(&layers, &projects), [(2, 0, 1)]);
    }

    #[test]
    fn a_folder_is_compared_with_those_above_it_alone() {
        let projects = [project(1, None, false), project(2, Some(1), false)];
        let (api, web) = (at(1, "api/AGENTS.md", RULE), at(1, "web/AGENTS.md", RULE));
        assert_eq!(repeated(&[api.clone(), web.clone()], &projects), []);
        assert_eq!(
            repeated(&[web.clone(), of(1, RULE)], &projects),
            [(0, 0, 1)],
            "never the file at the root"
        );
        assert_eq!(
            repeated(&[web.clone(), at(1, "web/cart/AGENTS.md", RULE)], &projects),
            [(1, 0, 0)]
        );
        assert_eq!(
            repeated(&[web.clone(), at(1, "website/AGENTS.md", RULE)], &projects),
            []
        );
        assert_eq!(
            repeated(&[web, of(2, RULE)], &projects),
            [],
            "a project below"
        );
    }

    #[test]
    fn the_files_of_two_harnesses_are_read_together_where_one_names_the_other() {
        let projects = [project(1, None, false), project(2, Some(1), false)];
        for path in ["CLAUDE.md", "web/CLAUDE.md"] {
            assert_eq!(
                repeated(&[of(1, RULE), at(1, path, RULE)], &projects),
                [],
                "{path}"
            );
        }
        assert_eq!(
            repeated(&[of(1, RULE), at(2, "CLAUDE.md", RULE)], &projects),
            []
        );
        let names = at(1, "CLAUDE.md", &format!("@AGENTS.md\n\n{RULE}"));
        assert_eq!(
            repeated(&[of(1, RULE), names.clone()], &projects),
            [(1, 2, 0)]
        );
        assert_eq!(
            repeated(&[names, of(1, RULE)], &projects),
            [(0, 2, 1)],
            "the other harness does not read the one that names"
        );
        let below = at(1, "web/CLAUDE.md", &format!("@AGENTS.md\n\n{RULE}"));
        assert_eq!(
            repeated(&[of(1, RULE), below], &projects),
            [],
            "it names its neighbour"
        );
        let local = at(1, "CLAUDE.local.md", RULE);
        assert_eq!(
            repeated(&[at(1, "CLAUDE.md", RULE), local], &projects),
            [(1, 0, 0)]
        );
    }

    #[test]
    fn what_differs_in_a_sign_or_is_no_rule_is_not_the_same() {
        let long = "- Write the parts of the reader in C++ alone.\n";
        let two = |other: &str| {
            let text = format!("{long}\n{other}");
            repeated(&[layer(Owner::Person, &text)], &[]).len()
        };
        assert_eq!(
            two("- Write  the parts of the\n  reader in C++ alone.\n"),
            1
        );
        for other in [
            long.replace("C++", "C#"),
            long.replace("Write", "write"),
            long.replace("alone", "**alone**"),
        ] {
            assert_eq!(two(&other), 0, "{other}");
        }
        for text in [
            "- Keep the tests green.\n",
            "| Field | Type | What | Since | Unit |\n",
            "- Before a push to main do these:\n  - Test.\n",
        ] {
            let twice = layer(Owner::Person, &format!("{text}\nText.\n\n{text}"));
            assert_eq!(repeated(&[twice], &[]), [], "{text}");
        }
        let mut memory = of(1, RULE);
        memory.sort = LayerSort::Memory;
        let projects = [project(1, None, false)];
        assert_eq!(repeated(&[memory, of(1, RULE)], &projects), []);
    }
}
