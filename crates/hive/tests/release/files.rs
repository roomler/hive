//! The list of every file and folder under a folder, and what differs between two lists.
//!
//! A file is listed with its length and the time that the system last wrote it, which it keeps
//! where nobody writes the file, so that a list of the user's whole folder reads no file. A link
//! is listed with what it names and never followed, so a list stays under its folder. An entry
//! that cannot be read is listed as such, with the kind of its error, and a folder that cannot be
//! listed is one entry of that kind: a list of the user's folder meets both, and the two lists of
//! one check hold them alike. The folders of `skip` are left out with all that is under them.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What a list holds of one path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Entry {
    /// A folder.
    Folder,
    /// A file, with its length and the time that it was last written, where the system says it.
    File {
        len: u64,
        written: Option<SystemTime>,
    },
    /// A link, with what it names.
    Link(PathBuf),
    /// An entry that cannot be read or listed, with the kind of its error.
    Unreadable(io::ErrorKind),
}

/// Every path under a folder, by its path below the folder.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Listing(pub BTreeMap<PathBuf, Entry>);

/// Lists every file and folder under `root`, but for the folders of `skip` and what is under them.
/// It fails where `root` itself cannot be listed.
pub fn list(root: &Path, skip: &[PathBuf]) -> io::Result<Listing> {
    let mut listing = Listing::default();
    let mut open = vec![fs::read_dir(root)?];
    while let Some(entries) = open.pop() {
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    // An entry of a folder that does not read has no name: the folder holds it.
                    listing
                        .0
                        .insert(PathBuf::from("?"), Entry::Unreadable(error.kind()));
                    continue;
                }
            };
            let path = entry.path();
            if skip.contains(&path) {
                continue;
            }
            let below = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            let found = match fs::symlink_metadata(&path) {
                Err(error) => Entry::Unreadable(error.kind()),
                Ok(meta) if meta.file_type().is_symlink() => {
                    Entry::Link(fs::read_link(&path).unwrap_or_default())
                }
                Ok(meta) if meta.is_dir() => match fs::read_dir(&path) {
                    Ok(inner) => {
                        open.push(inner);
                        Entry::Folder
                    }
                    Err(error) => Entry::Unreadable(error.kind()),
                },
                Ok(meta) => Entry::File {
                    len: meta.len(),
                    written: meta.modified().ok(),
                },
            };
            listing.0.insert(below, found);
        }
    }
    Ok(listing)
}

/// What differs between `before` and `after`, a line for each path that one of them holds and
/// the other does not, or holds otherwise. Empty where the two are equal.
pub fn differ(before: &Listing, after: &Listing) -> Vec<String> {
    let mut lines = Vec::new();
    for (path, was) in &before.0 {
        match after.0.get(path) {
            None => lines.push(format!("gone: {} ({was:?})", path.display())),
            Some(is) if is != was => {
                lines.push(format!("changed: {} ({was:?}, now {is:?})", path.display()));
            }
            Some(_) => {}
        }
    }
    for (path, is) in &after.0 {
        if !before.0.contains_key(path) {
            lines.push(format!("new: {} ({is:?})", path.display()));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// A folder of the test with a file, a folder with a file in it, and a folder to skip.
    fn folder(word: &str) -> (Home, PathBuf) {
        let home = Home::new(word).expect("a folder of the test");
        let root = home.folder().join("user");
        fs::create_dir_all(root.join("inner")).expect("a folder");
        fs::create_dir_all(root.join("work").join("deep")).expect("a folder");
        fs::write(root.join("one.txt"), b"one").expect("a file");
        fs::write(root.join("inner").join("two.txt"), b"two").expect("a file");
        (home, root)
    }

    #[test]
    fn a_list_holds_every_path_but_the_skipped_ones() {
        let (_home, root) = folder("release-files-list");
        let listing = list(&root, &[root.join("work")]).expect("the folder lists");
        let paths: Vec<PathBuf> = listing.0.keys().cloned().collect();
        assert_eq!(
            paths,
            [
                PathBuf::from("inner"),
                Path::new("inner").join("two.txt"),
                PathBuf::from("one.txt"),
            ]
        );
        assert_eq!(listing.0[Path::new("inner")], Entry::Folder);
        assert!(
            matches!(listing.0[Path::new("one.txt")], Entry::File { len: 3, .. }),
            "{listing:?}"
        );
        assert!(list(&root.join("none"), &[]).is_err());
    }

    #[test]
    fn two_lists_of_a_folder_that_nobody_changed_are_equal() {
        let (_home, root) = folder("release-files-same");
        let before = list(&root, &[]).expect("the folder lists");
        let _ = fs::read(root.join("one.txt")).expect("a read changes nothing");
        assert_eq!(
            differ(&before, &list(&root, &[]).expect("again")),
            [] as [String; 0]
        );
    }

    #[test]
    fn a_new_a_gone_and_a_changed_path_each_differ() {
        let (_home, root) = folder("release-files-differ");
        let before = list(&root, &[]).expect("the folder lists");
        fs::write(root.join("new.txt"), b"new").expect("a new file");
        fs::remove_file(root.join("inner").join("two.txt")).expect("a file goes");
        fs::write(root.join("one.txt"), b"one, longer").expect("a file changes");
        let lines = differ(&before, &list(&root, &[]).expect("again"));
        assert_eq!(lines.len(), 3, "{lines:#?}");
        assert!(
            lines.iter().any(|line| line.starts_with("new: new.txt")),
            "{lines:#?}"
        );
        assert!(
            lines.iter().any(|line| line.starts_with("gone: inner")),
            "{lines:#?}"
        );
        assert!(
            lines
                .iter()
                .any(|line| line.starts_with("changed: one.txt")),
            "{lines:#?}"
        );
    }

    #[test]
    fn a_file_written_again_at_its_length_differs_by_its_time() {
        let (_home, root) = folder("release-files-written");
        let before = list(&root, &[]).expect("the folder lists");
        let Entry::File {
            written: Some(was), ..
        } = before.0[Path::new("one.txt")]
        else {
            panic!("the system says when one.txt was written: {before:?}");
        };
        let file = fs::OpenOptions::new()
            .write(true)
            .open(root.join("one.txt"))
            .expect("the file opens");
        io::Write::write_all(&mut &file, b"two").expect("the file is written again");
        file.set_modified(was + std::time::Duration::from_secs(60))
            .expect("the time of the file is set");
        drop(file);
        let lines = differ(&before, &list(&root, &[]).expect("again"));
        assert_eq!(lines.len(), 1, "{lines:#?}");
        assert!(lines[0].starts_with("changed: one.txt"), "{lines:#?}");
    }
}
