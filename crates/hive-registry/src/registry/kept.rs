//! What the checks of a kind over all roots said, kept for as long as they would see the same.
//!
//! The daemon looks for changes every few seconds, and most of these scans find none. A check over all roots
//! ([`crate::kind::Kind::check`]) runs at each of them, so one whose cost grows with the files of its kind has
//! a form of its own ([`crate::kind::Kind::check_kept`]). It goes by these alone, and what it said stands in
//! the next snapshot while each of them is the same:
//!
//! - the files of its kind, in every root;
//! - every file of the home, of the projects that the person keeps there, and of those that ship with Hive;
//! - the roots, and where each checkout lies in git;
//! - what was said of single files and of folders before any check across files ran.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{FileState, Origin, Snapshot};
use crate::file::Root;
use crate::kind::Kinds;
use crate::problem::{Problem, bounded};

/// What such checks said, by the kind, no more of one file than are said ([`bounded`]).
pub(super) type Said = BTreeMap<&'static str, Arc<Vec<Problem>>>;

/// The files of a snapshot that such a check of `kind` goes by.
fn seen<'a>(snapshot: &'a Snapshot, kind: &str) -> impl Iterator<Item = &'a Arc<FileState>> {
    let files = snapshot.files.iter();
    files.filter(move |file| {
        file.kind == kind || !matches!(file.origin, Origin::Root(Root::Repository(_)))
    })
}

/// Whether a check that is kept sees the same in two snapshots, but for the files.
fn is_alike(one: &Snapshot, other: &Snapshot) -> bool {
    one.roots == other.roots
        && one.checkouts == other.checkouts
        && one.problems.get(..one.of_files) == other.problems.get(..other.of_files)
}

/// What the kept checks of each kind say of a snapshot whose problems are those of its files alone, with what
/// they said in the snapshot `before` taken over for each kind of which they would see the same.
pub(super) fn said(kinds: &Kinds, snapshot: &Snapshot, before: Option<&Snapshot>) -> Said {
    let before = before.filter(|before| is_alike(snapshot, before));
    let of_kind = |kind: &'static str| {
        let before = before?;
        let said = before.kept.get(kind)?;
        let (mut now, mut then) = (seen(snapshot, kind), seen(before, kind));
        let is_same = loop {
            match (now.next(), then.next()) {
                (None, None) => break true,
                (Some(one), Some(other)) if Arc::ptr_eq(one, other) => {}
                _ => break false,
            }
        };
        is_same.then(|| Arc::clone(said))
    };
    let kinds = kinds.built().iter();
    kinds
        .map(|kind| {
            let said = of_kind(kind.name()).unwrap_or_else(|| {
                let mut problems = Vec::new();
                kind.check_kept(snapshot, &mut problems);
                Arc::new(bounded(problems))
            });
            (kind.name(), said)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hive_core::time::Timestamp;

    use super::*;
    use crate::file::Memory;
    use crate::kinds;
    use crate::problem::Code;
    use crate::registry::Registry;

    /// The limits that are wider than those of a project above are looked for once, and not at each scan.
    #[test]
    fn what_was_said_of_the_project_files_stands_while_they_are_the_same() {
        let files = Memory::new();
        let write = |file: &str, more: &str| {
            let folder = Path::new(file);
            files.write(&folder.join("project.toml"), more.as_bytes());
        };
        let top = "id = \"01900000-0000-7000-8000-000000000001\"\n[limits]\nlandscapes = [\"a\"]\n";
        let shop = |landscape: &str| {
            format!(
                "id = \"01900000-0000-7000-8000-000000000002\"\nname = \"shop\"\nparent = \"top\"\n[limits]\nlandscapes = [\"{landscape}\"]\n"
            )
        };
        write("home/projects/top", top);
        write("shop/.hive", &shop("b"));
        let at = |scan: i64| Timestamp::from_unix_millis(scan * 3_600_000).expect("a time");
        let mut registry = Registry::new(kinds::every(), Path::new("home"));
        registry.load(&files, at(0));
        registry.add_repository(Path::new("shop"), &files);
        // A file that was read soon after it was written is read once more.
        registry.scan(&files, at(1));
        registry.scan(&files, at(2));
        let of_projects = |registry: &Registry| Arc::clone(&registry.current().kept["project"]);
        let first = of_projects(&registry);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].code, Code::WiderLimit);
        registry.scan(&files, at(3));
        assert!(Arc::ptr_eq(&first, &of_projects(&registry)));

        write("shop/.hive", &shop("a"));
        registry.scan(&files, at(4));
        assert_eq!(*of_projects(&registry), []);
    }
}
