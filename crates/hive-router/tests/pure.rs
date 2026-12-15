//! The router reads nothing but its input: no clock, no file, no environment, no thread, no
//! process, no randomness, no state kept between two calls, no hash map whose order a seed decides,
//! no hash whose value a build decides, and no floating point number whose sum depends on its
//! order. What the matcher decides is then a function of the policy, the request and the state
//! alone, which the properties of `rules` hold value by value.
//!
//! The scan reads every source file of the crate but the contract's own, which keeps the same rule
//! and holds the generators of its suite. It reads the code and its comments alike, word by word,
//! so a word that it refuses is not written in a comment either.

use std::path::{Path, PathBuf};

/// The words that no source file of the router holds, but those of its contract.
const REFUSED: &[&str] = &[
    // A map or a set whose order a seed decides, and a hash whose value a build decides.
    "HashMap",
    "HashSet",
    "RandomState",
    "DefaultHasher",
    "BuildHasher",
    "std::hash",
    "core::hash",
    // A number whose sum depends on its order.
    "f32",
    "f64",
    // The world outside the input.
    "std::fs",
    "std::env",
    "env!",
    "option_env!",
    "std::io",
    "std::time",
    "std::thread",
    "std::process",
    "std::net",
    "Instant",
    "SystemTime",
    "rand::",
    "getrandom",
    // The disk through a dependency: the reader of files and the keeper of snapshots of the
    // registry, and the database of the store.
    "Disk",
    "Registry",
    "sqlite",
    // State kept between two calls, and an answer that depends on where a value lies in memory.
    "std::sync",
    "core::sync",
    "std::cell",
    "core::cell",
    "Cell",
    "RefCell",
    "OnceCell",
    "OnceLock",
    "LazyCell",
    "LazyLock",
    "Mutex",
    "RwLock",
    "thread_local",
    "static mut",
    "ptr::eq",
    "ptr_eq",
    "as_ptr",
    "addr_of",
    // A path that a scan word by word cannot read: a group or a rename of the standard library.
    "std::{",
    "core::{",
    "alloc::{",
    "std as",
    "core as",
];

/// Every `.rs` file under a folder, but those under the folders named, in the order of their paths.
fn sources(folder: &Path, but: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut walk = vec![folder.to_path_buf()];
    while let Some(dir) = walk.pop() {
        for entry in std::fs::read_dir(&dir).expect("a folder of the crate") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                if !but.contains(&path) {
                    walk.push(path);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Whether a word stands in a text as a word: no letter, digit or `_` touches an end of it that is
/// itself a letter, a digit or `_`.
fn holds(text: &str, word: &str) -> bool {
    let joins = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    text.match_indices(word).any(|(at, _)| {
        let before = joins(word.chars().next()) && joins(text[..at].chars().next_back());
        let after =
            joins(word.chars().next_back()) && joins(text[at + word.len()..].chars().next());
        !before && !after
    })
}

/// The source files that the scan reads: every one under `src` but those of the contract.
fn scanned() -> Vec<PathBuf> {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    sources(&src, &[src.join("contract")])
}

#[test]
fn the_router_reads_nothing_but_its_input() {
    let mut broken = Vec::new();
    for path in scanned() {
        let text = std::fs::read_to_string(&path).expect("a source file");
        for word in REFUSED {
            if holds(&text, word) {
                broken.push(format!("{} holds {word}", path.display()));
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn the_scan_reads_the_rules_the_tiers_and_shadow_mode_and_not_the_contract() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let read = scanned();
    for file in [
        src.join("lib.rs"),
        src.join("rules").join("matcher.rs"),
        src.join("rules").join("constraints.rs"),
        src.join("rules").join("order.rs"),
        src.join("rules").join("reason.rs"),
        src.join("tiers").join("mod.rs"),
        src.join("shadow").join("mod.rs"),
    ] {
        assert!(read.contains(&file), "{} is not scanned", file.display());
    }
    assert!(
        !read
            .iter()
            .any(|path| path.starts_with(src.join("contract"))),
        "the contract is scanned"
    );
}

#[test]
fn a_word_counts_only_where_it_stands_alone() {
    assert!(holds("let x: f64 = 0.0;", "f64"));
    assert!(!holds("let x = of64;", "f64"));
    assert!(holds("use std::fs::read;", "std::fs"));
    assert!(!holds("HashMapping", "HashMap"));
    assert!(holds("use std::{fs, env};", "std::{"));
    assert!(holds("let at = env!(\"HOME\");", "env!"));
    assert!(!holds("let at = option_env!(\"HOME\");", "env!"));
    assert!(holds("let at = option_env!(\"HOME\");", "option_env!"));
    assert!(holds("use core::cell::Cell;", "Cell"));
    assert!(!holds("use core::cell::RefCell;", "Cell"));
    assert!(holds("extern crate std as s;", "std as"));
}

/// The router depends on the registry and on the store, and each of them can read the disk: the
/// registry through its reader of files and its keeper of snapshots, the store through its
/// database. A line of the router that reads the disk through either holds a refused word.
#[test]
fn the_scan_refuses_a_read_of_the_disk_through_a_dependency() {
    for line in [
        "let snapshot = hive_registry::registry::load(&kinds, &roots, &hive_registry::file::Disk);",
        "let mut kept = hive_registry::registry::Registry::new(kinds, home);",
        "let store = hive_store::sqlite::SqliteStore::open(path);",
    ] {
        assert!(
            REFUSED.iter().any(|word| holds(line, word)),
            "no refused word stands in {line:?}"
        );
    }
}
