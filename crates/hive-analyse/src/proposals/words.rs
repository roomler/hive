//! A fault and the effect of a proposal in plain words, for whoever decides.
//!
//! A fault is told and mostly proposes nothing, so its words end with what to look at. Of a file that
//! is pinned whole since a mark in it could not be read safely, they say why.

use hive_core::cost::Money;
use hive_core::finding::ProposalId;

use crate::detectors::facts::Gift;
use crate::findings::Measure;
use crate::findings::words::measure;
use crate::optimizer::breaker::Varies;
use crate::optimizer::stale::{Gone, Reference, Runner};
use crate::optimizer::{Evidence, Fault, Opening, Owner, Place};
use crate::proposals::diff::Diff;

/// A fault in a few sentences: where it stands, what it is, what shows it and what to look at.
pub fn fault(opening: &Opening<'_>, fault: &Fault) -> String {
    let what = match &fault.evidence {
        Evidence::Gone(gone) => missing(gone),
        Evidence::Same { other } => format!(
            "says the same as {}. Look whether both are needed",
            place(opening, other)
        ),
        Evidence::Varies(varying) => {
            let sort = match varying.sort {
                Varies::Date => "a date",
                Varies::Counter => "a counter",
                Varies::Id => "an id",
            };
            format!(
                "holds {sort} that may change, `{}: {}`. Look whether it does: each change has the prompt cache written again",
                varying.label, varying.value
            )
        }
        Evidence::Unused { gift, sessions } => {
            let (sort, name) = match gift {
                Gift::Tool(name) => ("tool", name),
                Gift::Server(name) => ("MCP server", name),
                Gift::Skill(name) => ("skill", name),
            };
            return format!(
                "The {sort} `{name}` was given to {sessions} sessions and none used it. Look which roles need it."
            );
        }
        Evidence::Shared { others, to } => {
            let places: Vec<String> = others.iter().map(|one| place(opening, one)).collect();
            let to = to.map_or("no project is above them all".to_owned(), |to| {
                format!("it belongs to {}", owner(opening, Owner::Project(to)))
            });
            format!(
                "says the same as {}, and {to}. Look whether it holds there",
                places.join(" and ")
            )
        }
        Evidence::OfNode(node) => {
            let named = opening.nodes.iter().find(|(id, _)| id == node);
            let name = named.map_or("a node", |(_, name)| name.as_str());
            format!(
                "is a fact about the node `{name}`, kept by a project. Look whether the node can keep it"
            )
        }
    };
    let doubt = fault.place.as_ref();
    let doubt = doubt.and_then(|at| opening.layers[at.layer].text.doubt());
    let doubt = doubt.map(|doubt| format!(" {}.", capital(&doubt.to_string())));
    let at = fault.place.as_ref();
    let at = at.map_or_else(|| owner(opening, fault.owner), |at| place(opening, at));
    let at = capital(&at);
    format!("{at}: it {what}.{}", doubt.unwrap_or_default())
}

/// The message of the commit that accepting a proposal makes. It names the file and the proposal and says no
/// more: a repository can be public, and what a finding says names projects of the person. By the proposal an
/// acceptance that was stopped behind its commit knows it again.
pub fn message(diff: &Diff, proposal: ProposalId) -> String {
    format!(
        "Mend {} as a person accepted it in Hive\n\nHive-Proposal: {proposal}\n",
        diff.path
    )
}

/// What is gone and what shows it.
fn missing(gone: &Gone) -> String {
    let what = match &gone.reference {
        Reference::Path(path) => format!("`{path}`"),
        Reference::Command(runner, name) => {
            let runner = match runner {
                Runner::Just => "just",
                Runner::Make => "make",
                Runner::Npm => "npm run",
            };
            format!("the command `{runner} {name}`")
        }
        Reference::Function(name) => format!("the function `{name}`"),
    };
    let commit = gone.commit.get(..12).unwrap_or(&gone.commit);
    match &gone.renamed {
        Some(renamed) => format!(
            "names {what}, which is `{}` since the commit {commit}",
            renamed.to
        ),
        None => format!(
            "names {what}, which is gone since the commit {commit}. Look whether the line still says something"
        ),
    }
}

/// Lines of a layer: `lines 3 to 5 of AGENTS.md of the project shop`.
fn place(opening: &Opening<'_>, place: &Place) -> String {
    let layer = &opening.layers[place.layer];
    let lines = if place.end == place.first + 1 {
        format!("line {}", place.end)
    } else {
        format!("lines {} to {}", place.first + 1, place.end)
    };
    // Which repository it is says something only where the project has more than one.
    let of_project = |(project, _): &&(_, _)| Owner::Project(*project) == layer.owner;
    let several = opening.repositories.keys().filter(of_project).count() > 1;
    let within = layer.repository.as_ref().filter(|_| several);
    let within = within.map(|name| format!(" in the repository {name}"));
    format!(
        "{lines} of {}{} of {}",
        layer.path,
        within.unwrap_or_default(),
        owner(opening, layer.owner)
    )
}

/// Whose a layer is.
fn owner(opening: &Opening<'_>, owner: Owner) -> String {
    match owner {
        Owner::Person => "the person".to_owned(),
        Owner::Project(id) => {
            let project = opening.projects.iter().find(|one| one.id == id);
            let name = project.map(|one| one.name.as_str().to_owned());
            format!("the project {}", name.unwrap_or_else(|| id.to_string()))
        }
        Owner::Node(id) => {
            let node = opening.nodes.iter().find(|(node, _)| *node == id);
            let name = node.map(|(_, name)| name.clone());
            format!("the node {}", name.unwrap_or_else(|| id.to_string()))
        }
    }
}

fn capital(text: &str) -> String {
    let mut signs = text.chars();
    let first = signs.next().map(|sign| sign.to_ascii_uppercase());
    first.into_iter().chain(signs).collect()
}

/// The effect that a change of a file is to have, and the number that will show whether it had it.
pub fn effect(diff: &Diff, per_day: Option<Money>) -> String {
    let grows = diff.grows();
    let (goes, comes) = diff.counts();
    let less = if goes > comes {
        format!("It takes {goes} lines away and adds {comes}. ")
    } else {
        String::new()
    };
    let tokens = crate::optimizer::measure::tokens(grows.unsigned_abs() as usize);
    let tokens = measure(Measure::Tokens(tokens));
    let size = match grows {
        ..0 => format!("The file is about {tokens} shorter"),
        0 => "The file is as long as before".to_owned(),
        1.. => format!("The file is about {tokens} longer"),
    };
    let saves = per_day.map(|money| {
        let money = measure(Measure::Money(money));
        format!(", which saves an estimated {money} a day")
    });
    format!(
        "{less}{size}{}. The tokens of the first request of a session will show it.",
        saves.unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimizer::find;
    use crate::optimizer::stale::Renamed;
    use crate::optimizer::tests::{id, layer, project};
    use crate::optimizer::unused::Carried;
    use crate::proposals::diff::Replaced;

    #[test]
    fn a_fault_says_where_it_stands_and_what_shows_it() {
        let rule = "- Run every test before a push to the main branch.\n";
        let projects = [project(1, None, false), project(2, Some(1), false)];
        let layers = [
            layer(Owner::Project(id(1)), rule),
            layer(
                Owner::Project(id(2)),
                &format!("Build number: 12\n\n{rule}"),
            ),
        ];
        let carried = [Carried {
            project: id(2),
            gift: Gift::Server("tracker".into()),
            given: 40,
            used: 0,
        }];
        let opening = Opening {
            layers: &layers,
            projects: &projects,
            carried: &carried,
            ..Opening::default()
        };
        let mut said: Vec<String> = find(&opening)
            .iter()
            .map(|one| fault(&opening, one))
            .collect();
        let gone = |reference, now: Option<&str>| {
            let evidence = Evidence::Gone(Gone {
                reference,
                commit: "3f9a0c1d2e4b5a69788796a5b4c3d2e1f0a1b2c3".into(),
                renamed: now.map(|now| Renamed {
                    from: "a.rs".into(),
                    to: now.into(),
                }),
            });
            let made = Fault {
                kind: crate::optimizer::Kind::Stale,
                owner: Owner::Project(id(2)),
                place: Some(Place::new(1, 0..3)),
                evidence,
            };
            fault(&opening, &made)
        };
        said.push(gone(Reference::Path("a.rs".into()), Some("b.rs")));
        said.push(gone(Reference::Command(Runner::Npm, "x".into()), None));
        assert_eq!(
            said,
            [
                "Line 3 of AGENTS.md of the project p2: it says the same as line 1 of AGENTS.md of the project p1. Look whether both are needed.",
                "Line 1 of AGENTS.md of the project p2: it holds a counter that may change, `build number: 12`. Look whether it does: each change has the prompt cache written again.",
                "The MCP server `tracker` was given to 40 sessions and none used it. Look which roles need it.",
                "Lines 1 to 3 of AGENTS.md of the project p2: it names `a.rs`, which is `b.rs` since the commit 3f9a0c1d2e4b.",
                "Lines 1 to 3 of AGENTS.md of the project p2: it names the command `npm run x`, which is gone since the commit 3f9a0c1d2e4b. Look whether the line still says something.",
            ]
        );
    }

    /// By its last line an acceptance that was stopped finds its commit again, and nothing else of the finding
    /// goes into a repository.
    #[test]
    fn the_message_of_a_commit_names_the_file_and_the_proposal_alone() {
        let changes = [Replaced {
            start: 1,
            end: 2,
            with: Vec::new(),
        }];
        let diff = Diff::of("web/AGENTS.md", "One\nTwo\n", &changes);
        assert_eq!(
            message(&diff, id(7)),
            format!(
                "Mend web/AGENTS.md as a person accepted it in Hive\n\nHive-Proposal: {}\n",
                id::<ProposalId>(7)
            )
        );
    }

    /// Nothing is proposed for such a file, and whoever wonders why reads it here.
    #[test]
    fn a_fault_in_a_file_that_is_pinned_whole_says_why() {
        let text = "Last updated: 2030-01-07\n<!-- hive:pinned -->\n";
        let layers = [layer(Owner::Person, text)];
        let opening = Opening {
            layers: &layers,
            ..Opening::default()
        };
        let found = find(&opening);
        let said = fault(&opening, &found[0]);
        let why = "written again. The file has a pin and is pinned whole: at line 2 ";
        assert!(said.contains(why), "{said}");
    }

    #[test]
    fn an_effect_names_the_tokens_and_the_number_that_will_show_it() {
        let diff = |goes: usize, line: &str, comes: usize, new: &str| {
            let text = format!("{line}\n").repeat(goes);
            let with = vec![new; comes];
            let with: String = with.iter().map(|line| format!("{line}\n")).collect();
            let replaced = Replaced {
                start: 0,
                end: goes,
                with: with.split_inclusive('\n').collect(),
            };
            Diff::of("AGENTS.md", &text, &[replaced])
        };
        let money = Money::from_dollars("2.1").expect("an amount");
        assert_eq!(
            effect(&diff(2, &"x".repeat(1_999), 0, ""), Some(money)),
            "It takes 2 lines away and adds 0. The file is about 1,000 tokens shorter, which saves an estimated $2.10 a day. The tokens of the first request of a session will show it."
        );
        assert!(
            effect(&diff(0, "", 1, "12345678"), None)
                .starts_with("The file is about 3 tokens longer. ")
        );
    }
}
