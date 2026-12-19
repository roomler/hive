//! The list of a folder holds every path but the skipped ones, reads no file and follows no link,
//! and two lists differ by each path that was made, removed or changed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::nodes::files::{Entry, differ, list};
use crate::runner::home::Home;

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
    let (_home, root) = folder("nodes-files-list");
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
    let whole = list(&root, &[]).expect("the folder lists");
    assert!(
        whole.0.contains_key(&Path::new("work").join("deep")),
        "{whole:?}"
    );
    assert!(list(&root.join("none"), &[]).is_err());
}

#[test]
fn two_lists_of_a_folder_that_nobody_changed_are_equal() {
    let (_home, root) = folder("nodes-files-same");
    let before = list(&root, &[]).expect("the folder lists");
    let _ = fs::read(root.join("one.txt")).expect("a read changes nothing");
    assert_eq!(
        differ(&before, &list(&root, &[]).expect("again")),
        [] as [String; 0]
    );
}

#[test]
fn a_new_a_gone_and_a_changed_path_each_differ() {
    let (_home, root) = folder("nodes-files-differ");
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
    let (_home, root) = folder("nodes-files-written");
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

#[cfg(unix)]
#[test]
fn a_link_is_listed_by_what_it_names_and_not_followed() {
    let (home, root) = folder("nodes-files-link");
    let outside = home.folder().join("outside");
    fs::create_dir_all(&outside).expect("a folder outside");
    fs::write(outside.join("far.txt"), b"far").expect("a file outside");
    std::os::unix::fs::symlink(&outside, root.join("away")).expect("a link");
    let listing = list(&root, &[]).expect("the folder lists");
    assert_eq!(listing.0[Path::new("away")], Entry::Link(outside.clone()));
    assert!(
        !listing.0.keys().any(|path| path.ends_with("far.txt")),
        "{listing:?}"
    );
}
