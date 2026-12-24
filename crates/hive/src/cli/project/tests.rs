//! The lists of accounts that are shown for a project are those by which the router holds its work.

use std::path::{Path, PathBuf};

use hive_core::id::ProjectId;
use hive_core::strategy::config;
use hive_registry::file::{Memory, Root};
use hive_registry::kinds::every;
use hive_registry::kinds::project::AccountSelector;
use hive_registry::registry::{Snapshot, load};
use hive_registry::tree::settings::settings;
use hive_router::enforce::files::limited;
use proptest::prelude::*;

/// The id of a project.
fn id(project: usize) -> ProjectId {
    let text = format!("019af463-8f9b-7{project:03}-8203-040506070809");
    text.parse()
        .unwrap_or_else(|_| panic!("{project} makes an id"))
}

/// What one file says: whether it seals its project, and its list of accounts.
type Says = (bool, Option<usize>);

/// Whether the home keeps a project, with what its file says, and what each of its checkouts does. One that
/// is in neither has one checkout that says nothing.
type Drawn = (Option<Says>, Vec<Says>);

fn drawn() -> impl Strategy<Value = Drawn> {
    let says = || (any::<bool>(), proptest::option::of(0_usize..3));
    let kept = proptest::option::weighted(0.6, says());
    (kept, proptest::collection::vec(says(), 0..=2))
}

/// A line of projects, the first at its root.
fn loaded(line: &[Drawn]) -> Snapshot {
    let memory = Memory::new();
    let mut roots = vec![Root::Home(PathBuf::from("home"))];
    let mut above = String::new();
    for (at, (kept, checkouts)) in line.iter().enumerate() {
        let text = |name: &str, (sealed, tag): &Says| {
            let list = tag.map(|tag| format!("[limits]\naccounts = [\"tag:t{tag}\"]\n"));
            let list = list.unwrap_or_default();
            format!("id = \"{}\"\n{name}sealed = {sealed}\n{list}", id(at))
        };
        let path = match above.as_str() {
            "" => format!("p{at}"),
            above => format!("{above}/p{at}"),
        };
        if let Some(says) = kept {
            let file = Path::new("home/projects").join(&path).join("project.toml");
            memory.write(&file, text("", says).as_bytes());
        }
        let bare = (kept.is_none() && checkouts.is_empty()).then_some((false, None));
        for (n, says) in checkouts.iter().chain(&bare).enumerate() {
            let parent = match above.as_str() {
                "" => String::new(),
                above => format!("parent = \"{above}\"\n"),
            };
            let folder = PathBuf::from(format!("c{at}-{n}"));
            let text = text(&format!("name = \"p{at}\"\n{parent}"), says);
            memory.write(&folder.join(".hive/project.toml"), text.as_bytes());
            roots.push(Root::Repository(folder));
        }
        above = path;
    }
    load(&every(), &roots, &memory)
}

proptest! {
    #![proptest_config(config())]

    /// Each list that is shown holds, by the same file and in the same order, and no other holds. A file that
    /// seals its project and has no list lets no account through, which is shown as an empty list.
    #[test]
    fn the_accounts_that_are_shown_are_those_that_the_router_holds_the_work_to(
        line in proptest::collection::vec(drawn(), 1..=4),
    ) {
        let snapshot = loaded(&line);
        for project in 0..line.len() {
            let of = settings(&snapshot, id(project), None);
            let of = of.unwrap_or_else(|why| panic!("{project}: {why}: {:?}", snapshot.problems()));
            let shown = of.limits.accounts.into_iter().map(|one| (one.source.file, one.value));
            let shown: Vec<(String, Vec<AccountSelector>)> = shown.collect();
            // Where the router does not take the files for agreed it holds the work by the same line.
            let held = limited(&snapshot, id(project), None).unwrap_or_else(|unread| unread.line);
            let files = held.into_iter().filter(|one| one.lists).flat_map(|one| one.files);
            let restricts = files.filter(|one| one.accounts.is_some() || one.sealed);
            let held = restricts.map(|one| (one.file, one.accounts.unwrap_or_default()));
            prop_assert_eq!(shown, held.collect::<Vec<_>>(), "{}", project);
        }
    }
}
