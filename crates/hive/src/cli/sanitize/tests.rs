use std::path::PathBuf;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::FILE;

use super::*;
use crate::cli::out::{Out, Style};
use crate::cli::words::Parsed;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// `hive sanitize` with these words over `sanitizer`: its code, its output and its errors.
fn said(words: &[&str], input: &[u8], sanitizer: &HomeSanitizer) -> (Code, String, String) {
    called(words, input, Path::new(""), |call| ran(call, sanitizer))
}

/// What `runs` gives of the call `hive sanitize` with these words over `home`.
fn called(
    words: &[&str],
    input: &[u8],
    home: &Path,
    runs: impl FnOnce(&mut Call<'_, '_>) -> Code,
) -> (Code, String, String) {
    let mut values = std::collections::BTreeMap::new();
    for &word in words {
        if word == "--check" {
            values.insert("--check", Vec::new());
        } else {
            values.insert("<file>", vec![word.to_owned()]);
        }
    }
    let parsed = Parsed {
        path: vec!["sanitize"],
        values,
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut out = Out::new(&mut output, Style::PLAIN);
    let mut input = input;
    let code = runs(&mut Call {
        home,
        parsed: &parsed,
        look: None,
        out: &mut out,
        errors: &mut errors,
        input: &mut input,
    });
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("a text");
    (code, text(output), text(errors))
}

/// A token of a form that ships with Hive. It is put together here, so that no search of this repository
/// takes it for one.
fn token() -> String {
    format!("ghp_{}", "aB3dE6".repeat(6))
}

#[test]
fn a_text_is_printed_with_each_secret_masked_and_its_places_are_said() {
    let (sanitizer, _, _) = guarding();
    let text = format!("one\nü {VALUE}\n\n{} and {VALUE}\n", token());
    // The character of the second one in a line would tell how long the first one is.
    let found = format!(
        "-:2:3: the value of `{HANDLE}`\n-:4:1: what looks like `github-token`\n-:4: the value of `{HANDLE}`\n"
    );
    let (code, output, errors) = said(&["-"], text.as_bytes(), &sanitizer);
    assert_eq!(code, Code::Done);
    assert_eq!(
        output,
        format!("one\nü {HANDLE}\n\n[masked: looks like github-token] and {HANDLE}\n")
    );
    assert_eq!(errors, found);
    // For a script the places are the output, and the code says that there are some.
    let (code, output, errors) = said(&["--check", "-"], text.as_bytes(), &sanitizer);
    assert_eq!((code, output, errors), (Code::Failed, found, String::new()));
    for words in [&["-"][..], &["--check", "-"]] {
        let (code, output, errors) = said(words, b"clean\n", &sanitizer);
        let is = if words.len() == 1 { "clean\n" } else { "" };
        assert_eq!(
            (code, output.as_str(), errors.as_str()),
            (Code::Done, is, "")
        );
    }
}

/// Nothing of a text that nobody could check is printed, and no value stands in what is said of it.
#[test]
fn a_text_that_is_unchecked_is_not_printed() {
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    let deep = format!("{VALUE} {}u0041", "\\".repeat(1 << 18));
    let (code, output, errors) = said(&["-"], deep.as_bytes(), &sanitizer);
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(errors.contains("too many layers of escapes"), "{errors}");
    assert!(!errors.contains(VALUE), "{errors}");
    let (code, output, errors) = said(&["-"], b"a\xff\xfe", &sanitizer);
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(errors.contains("no text of UTF-8"), "{errors}");

    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
    let text = format!("{} and {VALUE}", token());
    for (words, text) in [
        (&["-"][..], text.as_str()),
        (&["-"], "clean"),
        (&["--check", "-"], "clean"),
    ] {
        let (code, output, errors) = said(words, text.as_bytes(), &sanitizer);
        assert_eq!((code, output.as_str()), (Code::Failed, ""), "{text}");
        assert!(errors.contains("the vault cannot be read") && errors.contains("locked"));
        // What is found without the vault is said all the same.
        assert_eq!(errors.contains("github-token"), text != "clean", "{errors}");
    }
}

/// A folder of the test `seed`, which the test takes away.
fn folder(seed: u64) -> PathBuf {
    let at = Timestamp::from_unix_millis(7).expect("a time");
    let id =
        draw(&SimulatedClock::new(at), &SeededEntropy::new(seed)).expect("seeded entropy draws");
    let folder: PathBuf = std::env::temp_dir().join(format!(
        "hive-sanitize-{}-{:?}",
        std::process::id(),
        id.id(hive_core::id::NodeId::new)
    ));
    std::fs::create_dir_all(&folder).expect("a folder");
    folder
}

/// What the file of the home adds is looked for, an entry that does not read is said, and where the file does not
/// read, or the home is not there, nobody knows what to look for, so nothing is printed.
#[test]
fn the_file_of_the_home_is_read_and_a_home_that_is_not_there_is_said() {
    let home = folder(31);
    let file = home.join(FILE);
    let said = |text: &str| called(&["-"], text.as_bytes(), &home, run);
    assert_eq!(
        said("a itk_abcdefghijkl"),
        (Code::Done, "a itk_abcdefghijkl".into(), String::new())
    );
    let pattern = "[[pattern]]\nname = 'internal'\nmatch = 'itk_[a-z]{12}'\n";
    std::fs::write(&file, pattern).expect("a file");
    let (code, output, errors) = said("a itk_abcdefghijkl");
    assert_eq!(code, Code::Done);
    assert_eq!(output, "a [masked: looks like internal]");
    assert_eq!(errors, "-:1:3: what looks like `internal`\n");
    std::fs::write(&file, format!("{pattern}[deny]\nexecute = ['a; b']\n")).expect("a file");
    let (code, output, errors) = said("a");
    assert_eq!((code, output.as_str()), (Code::Done, "a"));
    let words =
        "hive sanitize: what does not hold in `sanitizer.toml` is not looked for, at line 5: ";
    assert!(errors.starts_with(words), "{errors}");
    // A script goes by the code, and not all was looked for.
    assert_eq!(called(&["--check", "-"], b"a", &home, run).0, Code::Failed);
    std::fs::write(&file, pattern).expect("a file");
    assert_eq!(called(&["--check", "-"], b"a", &home, run).0, Code::Done);
    std::fs::write(&file, "[[pattern]]\nname = 7\n").expect("a file");
    let (code, output, errors) = said("a ghp");
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    let words = "the file `sanitizer.toml` in the home of Hive does not read, at line 2";
    assert!(
        errors.contains(words) && !errors.contains("the vault"),
        "{errors}"
    );
    std::fs::remove_dir_all(&home).expect("the folder goes");
    for words in [&["-"][..], &["--check", "-"]] {
        let (code, output, errors) = called(words, b"a", &home, run);
        assert_eq!((code, output.as_str()), (Code::Failed, ""));
        assert!(errors.contains("the home of Hive is not there"), "{errors}");
    }
}

#[test]
fn a_file_is_read_by_its_name_and_one_that_is_not_there_is_said() {
    let folder = folder(30);
    let file = folder.join("notes.md");
    std::fs::write(&file, format!("a {VALUE}")).expect("a file");
    let (sanitizer, _, _) = guarding();
    let name = file.to_string_lossy().into_owned();
    let (code, output, errors) = said(&[&name], b"", &sanitizer);
    assert_eq!((code, output), (Code::Done, format!("a {HANDLE}")));
    assert!(
        errors.ends_with(&format!(":1:3: the value of `{HANDLE}`\n")),
        "{errors}"
    );
    std::fs::remove_dir_all(&folder).expect("the folder goes");
    let (code, output, errors) = said(&[&name], b"", &sanitizer);
    assert_eq!((code, output.as_str()), (Code::Failed, ""));
    assert!(errors.starts_with("hive sanitize: "), "{errors}");
}

#[test]
fn a_text_longer_than_the_most_is_not_read() {
    let error = read(io::repeat(b'a')).expect_err("it has no end");
    assert!(error.to_string().contains("longer than 64 MB"), "{error}");
    assert_eq!(read(&b"short"[..]).expect("a text"), b"short");
}
