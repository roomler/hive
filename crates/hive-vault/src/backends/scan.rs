//! Two scans of the sources of the vault, which hold the rule of the repository on credentials:
//! a store is asked for one entry by its name and lists nothing, and no source names a credential
//! of a harness. Each reads the sources as text, so each holds on every system for the stores of
//! all three. This file names what it refuses, so it does not scan itself.

use std::path::{Path, PathBuf};

/// This file, which the scans leave out.
const ITSELF: &str = "scan.rs";

/// Every source of the crate under `folder`, by its path and its text.
fn sources(folder: &str) -> Vec<(PathBuf, String)> {
    fn walk(folder: &Path, found: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|ending| ending == "rs")
                && !path.ends_with(ITSELF)
            {
                let text = std::fs::read_to_string(&path).unwrap();
                found.push((path, text));
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(folder),
        &mut found,
    );
    assert!(!found.is_empty(), "no source under {folder}");
    found
}

/// The text without its white space, so that the layout of a call does not hide it.
fn tight(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// What follows each `call` in `text`, without white space.
fn after<'t>(text: &'t str, call: &'t str) -> impl Iterator<Item = &'t str> {
    text.match_indices(call)
        .map(move |(at, _)| &text[at + call.len()..])
}

#[test]
fn the_backends_call_nothing_that_lists_or_searches_beyond_one_name() {
    // The calls that list the entries of a store, or search for more than one.
    let listing = [
        "CredEnumerate",
        "kSecMatchLimitAll",
        "Limit::All",
        "ItemSearchOptions",
        "get_generic_password",
        "SecItemCopyMatching",
        "\"Items\"",
        "\"Collections\"",
    ];
    let mut searches = 0;
    for (path, text) in sources("src/backends") {
        for name in listing {
            assert!(!text.contains(name), "{} names {name}", path.display());
        }
        let text = tight(&text);
        for call in after(&text, "\"SearchItems\",") {
            searches += 1;
            assert!(
                call.starts_with("&(attributes(entry),))"),
                "{} searches with other than the two attributes of an entry",
                path.display()
            );
        }
        for call in after(&text, "find_generic_password(") {
            searches += 1;
            assert!(
                call.starts_with("&service,entry.account())"),
                "{} reads a keychain by other than the service and the account of an entry",
                path.display()
            );
        }
    }
    assert!(searches >= 4, "the scan found the searches of the stores");
}

#[test]
fn no_source_of_the_vault_names_a_credential_of_a_harness() {
    // The credential files and the keychain services of the harnesses that Hive runs: Claude Code,
    // Codex, Gemini CLI, OpenCode and Copilot.
    let credentials = [
        ".credentials.json",
        "Claude Code-credentials",
        "auth.json",
        "oauth_creds.json",
        "github-copilot",
    ];
    for folder in ["src", "tests"] {
        for (path, text) in sources(folder) {
            for name in credentials {
                assert!(!text.contains(name), "{} names {name}", path.display());
            }
        }
    }
}
