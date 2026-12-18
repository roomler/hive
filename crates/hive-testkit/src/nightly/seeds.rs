//! The seeds of a fuzz target, played on every change (block B23).
//!
//! A fuzz target is a file `fuzz_<name>.rs` under the tests of a crate, with a function
//! `pub fn fuzz(data: &[u8])`. The lane `fuzz` of the night runs it under libFuzzer on Linux. Its
//! seeds lie beside it, in the folder `fuzz_<name>/`, one input a file, and a crash that the night
//! finds is added there with its fix. A `#[test]` of the target plays them on every change, on
//! every system, so that a seed that once crashed stays a test:
//!
//! ```no_run
//! # fn fuzz(_: &[u8]) {}
//! hive_testkit::nightly::seeds::play(file!(), fuzz);
//! ```

use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

/// The name under which a target without seeds plays the empty input.
pub const EMPTY: &str = "the empty input";

/// The folder of the workspace: the nearest folder at or above this crate that holds `Cargo.lock`.
fn root() -> PathBuf {
    let mut folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    loop {
        if folder.join("Cargo.lock").is_file() {
            return folder.to_path_buf();
        }
        folder = folder.parent().unwrap_or_else(|| {
            panic!(
                "no folder above {} holds a Cargo.lock",
                env!("CARGO_MANIFEST_DIR")
            )
        });
    }
}

/// The folder of the seeds of the target whose file `file!()` names: beside the file, named as
/// the file without its ending. A path that is not absolute is read from the folder of the
/// workspace, as cargo gives `file!()` for a crate of the workspace, and `\` reads as `/`.
pub fn folder(file: &str) -> PathBuf {
    folder_in(&root(), file)
}

fn folder_in(root: &Path, file: &str) -> PathBuf {
    let file = file.replace('\\', "/");
    let stem = Path::new(file.strip_suffix(".rs").unwrap_or(&file));
    if stem.is_absolute() {
        stem.to_path_buf()
    } else {
        root.join(stem)
    }
}

/// The seeds of the target whose file `file!()` names, each with the name of its file, in the
/// order of their names. A target without a folder of seeds has none.
pub fn read(file: &str) -> Vec<(String, Vec<u8>)> {
    read_in(&folder(file))
}

fn read_in(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(why) => panic!("the seeds of {} are read: {why}", folder.display()),
    };
    let mut seeds: Vec<(String, Vec<u8>)> = entries
        .map(|entry| {
            entry.unwrap_or_else(|why| panic!("the seeds of {} are read: {why}", folder.display()))
        })
        .filter(|entry| {
            entry
                .file_type()
                .unwrap_or_else(|why| panic!("the seed {} is read: {why}", entry.path().display()))
                .is_file()
        })
        .map(|entry| {
            let path = entry.path();
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|why| panic!("the seed {} is read: {why}", path.display()));
            (entry.file_name().to_string_lossy().into_owned(), bytes)
        })
        .collect();
    seeds.sort();
    seeds
}

/// Plays each seed of the target whose file `file!()` names through `fuzz`, and the empty input
/// where it has none, and panics naming every seed under which `fuzz` panicked. It also panics
/// where `file` names no file of the workspace, so that a folder of seeds that is read from the
/// wrong place is never taken for a target without seeds.
pub fn play(file: &str, fuzz: fn(&[u8])) {
    let folder = folder(file);
    assert!(
        folder.with_extension("rs").is_file(),
        "the fuzz target {file} is no file {}, so its seeds would be read from the wrong place",
        folder.with_extension("rs").display()
    );
    let panicked = played(&folder, fuzz);
    assert!(
        panicked.is_empty(),
        "the fuzz target {file} panics under the seeds {panicked:?} of {}",
        folder.display()
    );
}

/// The names of the seeds of a folder under which `fuzz` panicked.
fn played(folder: &Path, fuzz: fn(&[u8])) -> Vec<String> {
    let mut seeds = read_in(folder);
    if seeds.is_empty() {
        seeds.push((EMPTY.to_owned(), Vec::new()));
    }
    seeds
        .into_iter()
        .filter(|(_, bytes)| panic::catch_unwind(AssertUnwindSafe(|| fuzz(bytes))).is_err())
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::golden::hold::Scratch;

    fn refuses_boom(data: &[u8]) {
        assert_ne!(data, b"boom", "a crash that a seed holds");
    }

    fn refuses_nothing(data: &[u8]) {
        assert!(!data.is_empty(), "the empty input crashes");
    }

    #[test]
    fn the_folder_of_a_target_is_beside_it_and_bears_its_name() {
        let root = Path::new("work");
        let beside = root
            .join("crates")
            .join("hive")
            .join("tests")
            .join("fuzz")
            .join("fuzz_event");
        assert_eq!(
            folder_in(root, "crates/hive/tests/fuzz/fuzz_event.rs"),
            beside
        );
        assert_eq!(
            folder_in(root, "crates\\hive\\tests\\fuzz\\fuzz_event.rs"),
            beside
        );
        assert_eq!(
            folder_in(root, "/elsewhere/tests/fuzz_x.rs"),
            Path::new("/")
                .join("elsewhere")
                .join("tests")
                .join("fuzz_x")
        );
        let absolute = if cfg!(windows) {
            "C:\\a\\tests\\fuzz_x.rs"
        } else {
            "/a/tests/fuzz_x.rs"
        };
        assert_eq!(
            folder_in(root, absolute),
            Path::new(absolute).with_extension(""),
            "an absolute path stays absolute"
        );
        assert!(folder_in(root, absolute).is_absolute());
        let real = folder("crates/hive/tests/fuzz/fuzz_event.rs");
        let workspace = real.ancestors().nth(5).expect("the folder lies five down");
        assert!(
            workspace.join("Cargo.lock").is_file(),
            "{} is the workspace",
            workspace.display()
        );
    }

    #[test]
    fn a_seed_that_panics_is_named() {
        let scratch = Scratch::new("seeds-panics");
        std::fs::write(scratch.path().join("a-quiet"), b"quiet").expect("a seed is written");
        std::fs::write(scratch.path().join("b-boom"), b"boom").expect("a seed is written");
        std::fs::create_dir(scratch.path().join("c-folder")).expect("a folder is made");
        assert_eq!(read_in(scratch.path()).len(), 2, "a folder is no seed");
        assert_eq!(played(scratch.path(), refuses_boom), ["b-boom"]);
        assert_eq!(
            played(scratch.path(), refuses_nothing),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_target_without_a_folder_plays_the_empty_input() {
        let scratch = Scratch::new("seeds-none");
        let none = scratch.path().join("fuzz_none");
        assert!(read_in(&none).is_empty());
        assert_eq!(played(&none, refuses_nothing), [EMPTY]);
        assert_eq!(played(&none, refuses_boom), Vec::<String>::new());
    }

    #[test]
    fn a_target_that_is_no_file_fails_rather_than_play_the_empty_input() {
        let played = panic::catch_unwind(|| {
            play("crates/hive/tests/fuzz/fuzz_no_such_target.rs", |_| {});
        });
        assert!(played.is_err(), "a target that is no file is refused");
        play("crates/hive/tests/fuzz/fuzz_event.rs", |_| {});
    }

    #[test]
    fn a_folder_of_seeds_that_does_not_read_fails() {
        let scratch = Scratch::new("seeds-unread");
        let file = scratch.path().join("fuzz_file");
        std::fs::write(&file, b"no folder").expect("a file is written");
        let read = panic::catch_unwind(|| read_in(&file));
        assert!(
            read.is_err(),
            "a folder that does not read is no target without seeds"
        );
    }
}
