//! The words of every check of the contract and of the mock. A check that fails says what it
//! found and what the contract wants, so that a reader of its failure needs no debugger: no
//! `unwrap`, no `assert!`, `debug_assert!` or `prop_assert!` without a message, and no `expect`
//! whose words are empty or blank. Their forms `_eq` and `_ne` print both sides when they fail, and
//! need no message.
//!
//! The lint `clippy::unwrap_used`, which `contract/mod.rs` and `mock_api/mod.rs` deny, holds
//! `unwrap` and `unwrap_err`. No lint of clippy asks a message of these macros or words of
//! `expect`, so the test below reads the sources of both folders for them.

#[cfg(test)]
mod tests {
    /// The places of the sources under `folder` where a check gives no words, as [`bare_in`] finds
    /// them. `unwrap` and `unwrap_err` are held by the lint `clippy::unwrap_used`, which `mod.rs`
    /// denies; a test over the sources holds the rest, since no lint of clippy asks a message of
    /// the family of `assert!`.
    fn bare_messages(folder: &std::path::Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut files = vec![folder.to_path_buf()];
        while let Some(path) = files.pop() {
            if path.is_dir() {
                let entries = std::fs::read_dir(&path)
                    .unwrap_or_else(|why| panic!("the folder {} reads: {why}", path.display()));
                files.extend(entries.filter_map(|entry| entry.ok().map(|entry| entry.path())));
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|why| panic!("the source {} reads: {why}", path.display()));
            let name = path
                .strip_prefix(folder)
                .unwrap_or(&path)
                .display()
                .to_string();
            found.extend(
                bare_in(&text)
                    .into_iter()
                    .map(|(line, what)| format!("{name}:{line}: {what}")),
            );
        }
        found.sort();
        found
    }

    /// The macros of the family of `assert!` that take a message after their condition. Their
    /// forms `_eq` and `_ne` print both sides when they fail, and the rule asks no message of
    /// them.
    const ASSERTS: [&str; 3] = ["assert!(", "debug_assert!(", "prop_assert!("];

    /// The lines of `text` where a check gives no words, each with what it is: a macro of
    /// [`ASSERTS`] with no message, or an `expect` whose words are empty or blank.
    fn bare_in(text: &str) -> Vec<(usize, String)> {
        let mut found = Vec::new();
        for macro_name in ASSERTS {
            for (at, _) in text.match_indices(macro_name) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '"') {
                    continue;
                }
                if !has_message(&text[at + macro_name.len()..]) {
                    let line = text[..at].lines().count().max(1);
                    let shown = macro_name.trim_end_matches('(');
                    found.push((line, format!("{shown} with no message")));
                }
            }
        }
        for (at, _) in text.match_indices(".expect(\"") {
            let open = at + ".expect(".len();
            let end = string_end(text.as_bytes(), open);
            let words = text.get(open + 1..end).unwrap_or_default();
            if words.trim().is_empty() {
                let line = text[..at].lines().count().max(1);
                found.push((line, "an expect with no words".to_owned()));
            }
        }
        found
    }

    /// Whether the arguments of a macro, from after its opening parenthesis, hold a second
    /// argument: a comma outside every string, character and bracket, followed by more than the
    /// close.
    fn has_message(rest: &str) -> bool {
        let bytes = rest.as_bytes();
        let mut depth = 0usize;
        let mut at = 0;
        while at < bytes.len() {
            match bytes[at] {
                b'"' => at = string_end(bytes, at),
                b'r' if bytes.get(at + 1).is_some_and(|b| *b == b'"' || *b == b'#')
                    && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric()) =>
                {
                    at = raw_end(bytes, at);
                }
                b'\'' if bytes.get(at + 2) == Some(&b'\'') || bytes.get(at + 1) == Some(&b'\\') => {
                    at = char_end(bytes, at);
                }
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        return false;
                    }
                    depth -= 1;
                }
                b',' if depth == 0 => {
                    return rest[at + 1..]
                        .trim_start()
                        .chars()
                        .next()
                        .is_some_and(|c| c != ')');
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    /// The place of the closing quote of the string that opens at `at`.
    fn string_end(bytes: &[u8], mut at: usize) -> usize {
        at += 1;
        while at < bytes.len() && bytes[at] != b'"' {
            if bytes[at] == b'\\' {
                at += 1;
            }
            at += 1;
        }
        at
    }

    /// The place of the last character of the raw string that opens at `at`, `r#"..."#`.
    fn raw_end(bytes: &[u8], at: usize) -> usize {
        let hashes = bytes[at + 1..].iter().take_while(|b| **b == b'#').count();
        let open = at + 1 + hashes;
        if bytes.get(open) != Some(&b'"') {
            return at;
        }
        let close: Vec<u8> = core::iter::once(b'"')
            .chain(core::iter::repeat_n(b'#', hashes))
            .collect();
        bytes[open + 1..]
            .windows(close.len())
            .position(|window| window == close.as_slice())
            .map_or(bytes.len(), |found| open + 1 + found + close.len() - 1)
    }

    /// The place of the closing quote of the character literal that opens at `at`.
    fn char_end(bytes: &[u8], at: usize) -> usize {
        let mut end = at + 1;
        if bytes.get(end) == Some(&b'\\') {
            end += 1;
        }
        end += 1;
        while end < bytes.len() && bytes[end] != b'\'' {
            end += 1;
        }
        end
    }

    /// The two folders whose checks the test holds: the contract and the mock.
    fn folders() -> [std::path::PathBuf; 2] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        [
            root.join("src/mock_api"),
            root.join("../hive-api/src/contract"),
        ]
    }

    #[test]
    fn every_check_of_the_contract_and_of_the_mock_says_what_it_found() {
        let mut found = Vec::new();
        for folder in folders() {
            assert!(
                folder.is_dir(),
                "the folder {} of the test is missing: words.rs reads the sources of the contract and of the mock",
                folder.display()
            );
            found.extend(bare_messages(&folder));
        }
        assert!(
            found.is_empty(),
            "{} checks say nothing of what they found: give each assert!, debug_assert! and prop_assert! a message and each expect its words, which say what holds and where to look:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    #[test]
    fn the_reading_of_the_sources_finds_a_check_without_words_and_passes_one_with_them() {
        let cases = [
            ("assert!(ready);", false),
            ("assert!(a == b, \"a is b\");", true),
            ("assert!(f(a, b));", false),
            ("assert!(f(a, b), \"{a}\");", true),
            ("assert!(text == \"a, b\");", false),
            ("assert!(c == ',' );", false),
            ("assert!(c == ',', \"c\");", true),
            ("assert!(text == r#\"a, \"b\"\"#);", false),
            ("assert!(\n    ready,\n);", false),
            ("assert!(\n    ready,\n    \"ready\"\n);", true),
        ];
        for (text, has) in cases {
            assert_eq!(
                has_message(&text["assert!(".len()..]),
                has,
                "the reading of {text:?} says {}a message, where has_message in words.rs skips strings, characters and brackets",
                if has { "no " } else { "" }
            );
        }
    }

    #[test]
    fn the_reading_of_the_sources_holds_the_whole_family_of_assert_and_of_expect() {
        let cases = [
            ("assert!(ready);", true),
            ("debug_assert!(ready);", true),
            ("prop_assert!(ready);", true),
            ("debug_assert!(ready, \"ready\");", false),
            ("prop_assert!(a < b, \"{a} < {b}\");", false),
            ("assert_eq!(a, b);", false),
            ("assert_ne!(a, b);", false),
            ("debug_assert_eq!(a, b);", false),
            ("prop_assert_eq!(a, b);", false),
            ("prop_assert_ne!(a, b);", false),
            ("x.expect(\"\");", true),
            ("x.expect(\"   \");", true),
            ("x.expect(\"the file reads\");", false),
            ("x.expect(\"a \\\" b\");", false),
        ];
        for (text, bare) in cases {
            assert_eq!(
                !bare_in(text).is_empty(),
                bare,
                "the reading of {text:?} finds {:?}, where it finds {}: words.rs reads assert!, debug_assert! and prop_assert! with no message, and an expect whose words are empty or blank, and passes over the forms _eq and _ne",
                bare_in(text),
                if bare {
                    "a check without words"
                } else {
                    "none"
                }
            );
        }
    }
}
