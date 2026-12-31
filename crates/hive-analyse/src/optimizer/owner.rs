//! A fact with the wrong owner: one that several projects keep, or one about a node that a project
//! keeps.
//!
//! What [`PROJECTS_AT_LEAST`] projects say in the same words, none of them above another, belongs to
//! the nearest project above them all. Two may agree by chance. Only projects of one seal are
//! compared, and the project above them lies in it too, so nothing leaves a seal. The fault is of
//! each place, since each is a change of its own file.
//!
//! A fact about a node is an entry of the memory of a project that names a node by its name. An
//! instruction file may well say on which node a thing runs, so none is looked at for that.

use std::collections::BTreeMap;

use hive_core::id::ProjectId;

use super::repeat::said;
use super::{Evidence, Fault, Kind, LayerSort, Opening, Owner, Place};

/// The projects that must say the same.
pub const PROJECTS_AT_LEAST: usize = 3;

/// The letters that the name of a node must have. A shorter one stands in too many words.
const NAME_AT_LEAST: usize = 4;

/// The facts that the wrong owner keeps.
pub(super) fn find(opening: &Opening<'_>) -> Vec<Fault> {
    let mut found = shared(opening);
    found.extend(of_nodes(opening));
    found
}

/// The facts that several projects keep.
fn shared(opening: &Opening<'_>) -> Vec<Fault> {
    // The edge of a seal, or the root, and the words.
    type Fact = (Option<ProjectId>, String);
    let mut places: BTreeMap<Fact, Vec<(ProjectId, Place)>> = BTreeMap::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        let Owner::Project(project) = layer.owner else {
            continue;
        };
        let line = opening.line(project);
        let seal = line.iter().find(|one| one.sealed).map(|one| one.id);
        for item in layer.text.items() {
            if let Some(said) = said(layer, item) {
                let same = places.entry((seal, said)).or_default();
                same.push((project, Place::new(at, item.lines.clone())));
            }
        }
    }
    let mut found = Vec::new();
    for same in places.into_values() {
        let mut by_project: BTreeMap<ProjectId, Vec<Place>> = BTreeMap::new();
        for (project, place) in same {
            by_project.entry(project).or_default().push(place);
        }
        // What a project says that stands above another is the repeated rule of the other.
        let is_top = |low: &ProjectId| {
            let above = opening.within_seal(*low);
            !above
                .iter()
                .any(|high| high != low && by_project.contains_key(high))
        };
        let tops: Vec<ProjectId> = by_project.keys().copied().filter(is_top).collect();
        if tops.len() < PROJECTS_AT_LEAST {
            continue;
        }
        let to = above_all(opening, &tops);
        for project in &tops {
            // One place of each other project, however often it says it.
            let others = tops.iter().filter(|other| *other != project);
            let others: Vec<Place> = others.map(|other| by_project[other][0].clone()).collect();
            for place in &by_project[project] {
                found.push(Fault {
                    kind: Kind::WrongOwner,
                    owner: Owner::Project(*project),
                    place: Some(place.clone()),
                    evidence: Evidence::Shared {
                        others: others.clone(),
                        to,
                    },
                });
            }
        }
    }
    found
}

/// The nearest project above all of them that lies in their seal.
fn above_all(opening: &Opening<'_>, projects: &[ProjectId]) -> Option<ProjectId> {
    let (first, rest) = projects.split_first()?;
    let lines: Vec<Vec<ProjectId>> = rest.iter().map(|one| opening.within_seal(*one)).collect();
    let line = opening.within_seal(*first);
    line.into_iter()
        .find(|one| lines.iter().all(|line| line.contains(one)))
}

/// The facts about a node that a project keeps in its memory.
fn of_nodes(opening: &Opening<'_>) -> Vec<Fault> {
    let mut found = Vec::new();
    for (at, layer) in opening.layers.iter().enumerate() {
        if layer.sort != LayerSort::Memory || !matches!(layer.owner, Owner::Project(_)) {
            continue;
        }
        for item in layer.text.items() {
            let words = layer.text.words(item).to_lowercase();
            let in_name = |sign: char| sign.is_alphanumeric() || matches!(sign, '-' | '_');
            let words: Vec<&str> = words.split(|sign| !in_name(sign)).collect();
            let named = opening.nodes.iter().find(|(_, name)| {
                let name = name.to_lowercase();
                name.len() >= NAME_AT_LEAST && words.contains(&name.as_str())
            });
            if let Some((node, _)) = named {
                found.push(Fault {
                    kind: Kind::WrongOwner,
                    owner: layer.owner,
                    place: Some(Place::new(at, item.lines.clone())),
                    evidence: Evidence::OfNode(*node),
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use hive_core::spine::Project;

    use super::super::Layer;
    use super::super::tests::{id, layer, project};
    use super::*;

    const FACT: &str = "- The registry of the packages is closed on Sundays.\n";

    fn of(n: usize, text: &str) -> Layer {
        layer(Owner::Project(id(n)), text)
    }

    /// The layers that keep a fact of another owner, each with the number of the other places and
    /// where the fact belongs.
    fn shared(layers: &[Layer], projects: &[Project]) -> Vec<(usize, usize, Option<ProjectId>)> {
        let found = find(&Opening {
            layers,
            projects,
            ..Opening::default()
        });
        let read = found.into_iter().map(|fault| {
            let place = fault.place.expect("a place");
            assert_eq!(fault.owner, layers[place.layer].owner);
            let Evidence::Shared { others, to } = fault.evidence else {
                panic!("{:?}", fault.evidence);
            };
            assert!(!others.contains(&place));
            (place.layer, others.len(), to)
        });
        read.collect()
    }

    #[test]
    fn what_three_projects_keep_belongs_to_the_one_above_them() {
        let projects = [
            project(1, None, false),
            project(2, Some(1), false),
            project(3, Some(2), false),
            project(4, Some(2), false),
            project(5, Some(2), false),
            project(6, Some(1), false),
            project(7, None, false),
        ];
        let three = [of(3, FACT), of(4, FACT), of(5, FACT)];
        let to = |n| Some(id(n));
        assert_eq!(
            shared(&three, &projects),
            [(0, 2, to(2)), (1, 2, to(2)), (2, 2, to(2))]
        );
        // One that says it twice has two faults, and stands once among the others.
        let twice = [of(3, &FACT.repeat(2)), of(4, FACT), of(5, FACT)];
        assert_eq!(
            shared(&twice, &projects),
            [(0, 2, to(2)), (0, 2, to(2)), (1, 2, to(2)), (2, 2, to(2))]
        );
        assert_eq!(
            shared(&three[..2], &projects),
            [],
            "two may agree by chance"
        );
        assert_eq!(
            shared(&[of(3, FACT), of(4, FACT), of(6, FACT)], &projects)[0],
            (0, 2, to(1)),
            "the nearest above them all"
        );
        assert_eq!(
            shared(&[of(3, FACT), of(4, FACT), of(7, FACT)], &projects)[0],
            (0, 2, None),
            "nothing is above them all"
        );
        let with_parent = [of(2, FACT), of(3, FACT), of(4, FACT), of(5, FACT)];
        assert_eq!(
            shared(&with_parent, &projects),
            [],
            "the parent says it, so each of the three repeats it"
        );
        let own = layer(Owner::Person, FACT);
        assert_eq!(shared(&[own, of(3, FACT), of(4, FACT)], &projects), []);
    }

    #[test]
    fn a_seal_is_compared_within_itself_alone() {
        let projects = [
            project(1, None, false),
            project(2, Some(1), true),
            project(3, Some(2), false),
            project(4, Some(2), false),
            project(5, Some(2), false),
            project(6, Some(1), false),
            project(7, Some(1), false),
        ];
        let mixed = [of(3, FACT), of(4, FACT), of(6, FACT), of(7, FACT)];
        assert_eq!(shared(&mixed, &projects), []);
        let inside = [of(3, FACT), of(4, FACT), of(5, FACT)];
        assert_eq!(shared(&inside, &projects)[0], (0, 2, Some(id(2))));
    }

    #[test]
    fn an_entry_of_memory_that_names_a_node_is_a_fact_about_the_node() {
        let nodes = [(id(21), "Build-One".to_owned()), (id(22), "lab".to_owned())];
        let text =
            "- On build-one the disk is full by Friday.\n- The lab is cold.\n- A build-one-off.\n";
        let mut memory = of(1, text);
        memory.sort = LayerSort::Memory;
        let instructions = of(1, text);
        let mut of_node = layer(Owner::Node(id(21)), text);
        of_node.sort = LayerSort::Memory;
        let layers = [memory, instructions, of_node];
        let found = find(&Opening {
            layers: &layers,
            nodes: &nodes,
            ..Opening::default()
        });
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].place, Some(Place::new(0, 0..1)));
        assert_eq!(found[0].evidence, Evidence::OfNode(id(21)));
    }
}
