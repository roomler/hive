//! Narrowing to projects: a set, in which a parent stands for its subtree.
//!
//! The person names projects by their paths, as `projects.list` gives them (`media/clips`), or by
//! their ids, on the command line (`hive tui --project media,books`) and in the picker of the
//! cockpit. The cockpit sends the ids, and the API expands each to its subtree. The narrowing
//! narrows the view and not the rules: the limits stay whole. The command line reads the words of
//! `--project` by the same rule (B15).

use hive_api::contract::query::ProjectSet;
use hive_api::contract::views::ProjectView;

/// A word of `--project` that names no project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotAProject(pub String);

/// The set that the words name: paths or ids, split at commas, each trimmed. An empty word is
/// passed over, so `media,` names one project.
pub fn resolve(words: &str, projects: &[ProjectView]) -> Result<ProjectSet, NotAProject> {
    let mut set = ProjectSet::default();
    for word in words
        .split(',')
        .map(str::trim)
        .filter(|word| !word.is_empty())
    {
        let found = projects
            .iter()
            .find(|view| view.path == word || view.project.id.to_string() == word);
        match found {
            Some(view) => {
                set.0.insert(view.project.id);
            }
            None => return Err(NotAProject(word.to_owned())),
        }
    }
    Ok(set)
}

/// The value of the parameter `project` for this set, `<id>,<id>`, or `None` where the set is
/// empty, which stands for every project.
pub fn query(set: &ProjectSet) -> Option<String> {
    if set.0.is_empty() {
        return None;
    }
    let ids: Vec<String> = set.0.iter().map(ToString::to_string).collect();
    Some(ids.join(","))
}

/// What the head writes for this set: `all`, or the paths as chosen, in the order of the paths.
pub fn names(set: &ProjectSet, projects: &[ProjectView]) -> String {
    if set.0.is_empty() {
        return "all".to_owned();
    }
    let mut paths: Vec<String> = set
        .0
        .iter()
        .map(|id| {
            projects
                .iter()
                .find(|view| view.project.id == *id)
                .map_or_else(|| id.to_string(), |view| view.path.clone())
        })
        .collect();
    paths.sort();
    paths.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::sample::{id, id_of};

    #[test]
    fn two_paths_name_a_set_and_a_word_that_names_nothing_is_refused() {
        let loaded = crate::page::sample::loaded();
        let projects = &loaded.projects;
        let two = resolve("shop/api, media,", projects).expect("two projects of the sample");
        let ids: Vec<_> = two.0.iter().copied().collect();
        let mut wanted = vec![id_of(911), id_of(912)];
        wanted.sort();
        assert_eq!(ids, wanted, "a path and a path, the empty word passed over");
        assert_eq!(names(&two, projects), "media, shop/api");
        let by_id = resolve(&id(910), projects).expect("an id names its project");
        assert_eq!(names(&by_id, projects), "shop");
        assert_eq!(query(&by_id), Some(id(910)));
        assert_eq!(
            query(&two),
            Some(format!("{},{}", wanted[0], wanted[1])),
            "the ids in their order, joined by commas"
        );
        assert_eq!(
            resolve("media,books", projects),
            Err(NotAProject("books".to_owned()))
        );
        assert_eq!(
            resolve("shop/ap", projects),
            Err(NotAProject("shop/ap".to_owned())),
            "a path is named whole"
        );
        let none = resolve(" , ", projects).expect("no word names no project");
        assert!(none.0.is_empty());
        assert_eq!(query(&none), None, "the empty set stands for every project");
        assert_eq!(names(&none, projects), "all");
    }
}
