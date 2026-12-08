//! The project, and the project tree.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{SpineError, check_forest, checked};
use crate::id::ProjectId;
use crate::name::ProjectName;

checked! {
    /// A named body of work that Hive manages: its workspaces, its tracker, its prompts, its
    /// policies and its knowledge.
    ///
    /// A project has at most one parent and is not its own parent. Projects form a tree under the
    /// installation. A project is read from the file the person keeps, `.hive/project.toml` or its
    /// copy under `~/.hive/projects/`, as every definition is (`docs/concepts/storage.md`,
    /// `docs/concepts/project.md`, Sketch). No event makes, renames or moves one, so it is no
    /// projection of the event log, and the log names it only by its id. Serialised as its fields,
    /// `{"id":"<id>","name":"shop-backend","parent":"<id>","sealed":false}`, with `"parent":null`
    /// for a project at the top of the tree.
    Project(ProjectFields) = "ProjectFields"
}

/// The fields of a project, as they are written. [`Project::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectFields {
    /// The project's id. It stays when the project is renamed or moved.
    pub id: ProjectId,
    /// The project's name within its parent. With the names of its parents it is the project's
    /// path, such as `clients/acme`.
    pub name: ProjectName,
    /// The parent project, or `None` at the top of the tree.
    pub parent: Option<ProjectId>,
    /// Whether the project is sealed: its subtree shares no knowledge base, project memory,
    /// accounts, landscapes or secret handles with anything outside it. The person's own
    /// instruction file and personal memory still apply inside a seal, and totals still add up
    /// across it (`docs/concepts/project.md`, sealed projects).
    pub sealed: bool,
}

impl ProjectFields {
    /// The project's own rule: it is not its own parent.
    fn check(&self) -> Result<(), SpineError> {
        if self.parent == Some(self.id) {
            Err(SpineError::OwnParent)
        } else {
            Ok(())
        }
    }
}

/// Checks that projects form a tree in which a path names one project: every parent is among them,
/// no chain of parents leads in a circle, and no two projects under one parent share a name.
pub fn check_projects(projects: &[Project]) -> Result<(), SpineError> {
    check_forest(projects.iter().map(|p| (p.id, p.parent)))?;
    let mut paths = BTreeSet::new();
    if !projects.iter().all(|p| paths.insert((p.parent, &p.name))) {
        return Err(SpineError::DuplicateName);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{any_project_fields, config};
    use proptest::prelude::*;

    const A: &str = "019af463-8f9b-7001-8203-040506070809";
    const B: &str = "019af463-8f9b-7002-8203-040506070809";
    const C: &str = "019af463-8f9b-7003-8203-040506070809";

    fn named(id: &str, name: &str, parent: Option<&str>) -> Project {
        Project::new(ProjectFields {
            id: id.parse().unwrap(),
            name: name.parse().unwrap(),
            parent: parent.map(|p| p.parse().unwrap()),
            sealed: false,
        })
        .unwrap()
    }

    #[test]
    fn a_project_is_written_as_its_fields() {
        let json = format!(r#"{{"id":"{B}","name":"shop-backend","parent":"{A}","sealed":true}}"#);
        let project: Project = serde_json::from_str(&json).unwrap();
        assert!(project.sealed);
        assert_eq!(serde_json::to_string(&project).unwrap(), json);
    }

    #[test]
    fn an_absent_optional_field_reads_as_null() {
        let absent = format!(r#"{{"id":"{A}","name":"clients","sealed":false}}"#);
        let project: Project = serde_json::from_str(&absent).unwrap();
        assert_eq!(project, named(A, "clients", None));
        let written = format!(r#"{{"id":"{A}","name":"clients","parent":null,"sealed":false}}"#);
        assert_eq!(serde_json::to_string(&project).unwrap(), written);
    }

    #[test]
    fn a_project_has_at_most_one_parent_and_is_not_its_own() {
        let two = format!(r#"{{"id":"{B}","name":"x","parent":["{A}","{A}"],"sealed":false}}"#);
        assert!(serde_json::from_str::<Project>(&two).is_err());
        let own = format!(r#"{{"id":"{A}","name":"x","parent":"{A}","sealed":false}}"#);
        assert!(serde_json::from_str::<Project>(&own).is_err());
    }

    #[test]
    fn projects_form_a_tree_in_which_a_path_names_one_project() {
        let tree = [named(A, "clients", None), named(B, "acme", Some(A))];
        assert_eq!(check_projects(&tree), Ok(()));
        let circle = [named(A, "clients", Some(B)), named(B, "acme", Some(A))];
        assert_eq!(check_projects(&circle), Err(SpineError::Cycle));
        assert_eq!(check_projects(&tree[1..]), Err(SpineError::UnknownParent));
        let siblings = [tree[0].clone(), tree[1].clone(), named(C, "acme", Some(A))];
        assert_eq!(check_projects(&siblings), Err(SpineError::DuplicateName));
        let roots = [tree[0].clone(), named(C, "clients", None)];
        assert_eq!(check_projects(&roots), Err(SpineError::DuplicateName));
        let cousins = [
            tree[0].clone(),
            tree[1].clone(),
            named(C, "clients", Some(B)),
        ];
        assert_eq!(check_projects(&cousins), Ok(()));
        let copies = [tree[0].clone(), tree[0].clone()];
        assert_eq!(check_projects(&copies), Err(SpineError::Duplicate));
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_project_keeps_its_rules(fields in any_project_fields()) {
            let read = serde_json::from_str::<Project>(&serde_json::to_string(&fields).unwrap());
            match Project::new(fields) {
                Ok(project) => prop_assert_eq!(read.unwrap(), project),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
