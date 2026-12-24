//! The form in which the API gives a list and a person confirms it. A list that spells no form is one
//! that nobody could confirm.

use hive_api::contract::inbox::{
    RuleConsequence, RuleDoes, RuleProject, RuleReach, SpelledRule, SpelledRules,
};
use serde_json::json;

use super::super::list::{List, ListedFolder, Other, Project};
use crate::inbox::rules::{Consequence, Form, Pattern, Reach, Spelled};

/// Whether the API reads the form of `list` as it was written, so that a person can confirm it.
pub(super) fn reads(list: &List) -> bool {
    let form = SpelledRules::new(
        list.projects.iter().map(project).collect(),
        list.rules.iter().map(rule).collect(),
    );
    SpelledRules::read(&form.text()).as_ref() == Some(&form)
}

/// The project in the form. It is read from the names of its members, since the folders beside a project
/// (`others`) stand in a later revision of the API, and a build before that one passes them over.
fn project(of: &Project) -> RuleProject {
    let repository = |folder: &ListedFolder| {
        let of = folder.repository.as_ref();
        of.map(|of| json!({"common": of.common, "checkout": of.checkout}))
    };
    let folder = |folder: &ListedFolder| {
        json!({
            "node": folder.node,
            "folder": folder.folder,
            "stands": folder.stands,
            "repository": repository(folder),
        })
    };
    let other = |other: &Other| {
        json!({
            "folder": other.folder.folder,
            "repository": repository(&other.folder),
            "project": other.project,
            "path": other.path,
        })
    };
    let form = json!({
        "project": of.at.project,
        "path": of.at.path,
        "parent": of.at.parent,
        "folders": of.folders.iter().map(folder).collect::<Vec<_>>(),
        "others": of.others.iter().map(other).collect::<Vec<_>>(),
    });
    serde_json::from_value(form).expect("a project of the form")
}

fn rule(of: &Spelled) -> SpelledRule {
    let texts = |patterns: &[Pattern]| {
        let texts = patterns.iter().map(|pattern| pattern.as_str().to_owned());
        texts.collect()
    };
    let named = |consequences: &[Consequence]| {
        let named = consequences.iter().map(|one| match one {
            Consequence::Publishes => RuleConsequence::Publishes,
            Consequence::Merges => RuleConsequence::Merges,
            Consequence::Deletes => RuleConsequence::Deletes,
        });
        named.collect()
    };
    SpelledRule {
        rule: of.name.clone(),
        file: of.file.clone(),
        project: of.project,
        names: of.names.clone(),
        holds_in: match &of.holds_in {
            Reach::Everywhere => RuleReach::Everywhere {},
            Reach::Projects(projects) => RuleReach::Projects {
                projects: projects.clone(),
            },
        },
        does: match &of.form {
            Form::Yes {
                classes,
                patterns,
                also,
            } => RuleDoes::Yes {
                classes: classes.clone(),
                patterns: texts(patterns),
                also: named(also),
            },
            Form::Recommended { kinds, after } => RuleDoes::Recommended {
                kinds: kinds.clone(),
                after: *after,
            },
            Form::Ask {
                classes,
                patterns,
                consequences,
            } => RuleDoes::Ask {
                classes: classes.clone(),
                patterns: texts(patterns),
                consequences: named(consequences),
            },
        },
    }
}
