use std::path::PathBuf;

use hive_api::contract::MAJOR;
use hive_api::contract::door::ApiFile;
use hive_api::contract::resource::Resource;
use hive_core::clock::{Clock as _, SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::FILE;
use hive_testkit::mock_api::{self, MockApi, Options, logs};
use hive_testkit::runner::home::Home;

use super::*;
use crate::cli::client::testing::by_hand;
use crate::cli::out::{Out, Style};
use crate::cli::words::Parsed;
use crate::daemon::home::write_api_file;
use crate::daemon::lock::HomeLock;
use crate::daemon::sources::{Process, process};
use crate::daemon::starting::{Step, Word, write_word};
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

/// What becomes of a daemon that starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goes {
    /// It serves at the first pause.
    Serves,
    /// It opens no port for as long as the command waits.
    OpensNoPort,
    /// It opens its port at the first pause, and refuses to say what it is.
    Refuses,
    /// Its process ends before it opened a port.
    Dies,
}

/// Where the file allows a text, the command waits for a daemon that starts before it reads its input, and says how
/// far the start is where the wait ends first. The text is checked and printed all the same. Where the file allows
/// nothing no daemon is asked, so nothing waits.
#[test]
fn a_text_waits_for_a_daemon_that_starts_where_the_file_allows_one() {
    const FAR: &str = "hive sanitize: Hive starts: ";
    const REFUSED: &str = "hive sanitize: The daemon refused with 501 not_built: ";
    const NOBODY: &str = "hive sanitize: nobody can say now whether what";
    const NO_YES: &str = "hive sanitize: what `sanitizer.toml` allows at line 1 has no yes";
    // The home of the test has no key, which is said last whatever the daemon does.
    const NO_KEY: &str =
        "hive sanitize: what is allowed in `sanitizer.toml` is looked for all the same";
    let entry = format!(
        "[[allow]]\npattern = 'github-token'\nprint = '{}'\nat = '2030-01-01T00:00:00.000Z'\nnote = 'n'\n",
        "0".repeat(64)
    );
    for (goes, file, waited, says) in [
        (Goes::Serves, &*entry, 200, &[NO_YES, NO_KEY][..]),
        (
            Goes::OpensNoPort,
            &entry,
            whole_wait(),
            &[FAR, NOBODY, NO_KEY],
        ),
        (Goes::Refuses, &entry, 200, &[REFUSED, NOBODY, NO_KEY]),
        (Goes::Dies, &entry, 200, &[NOBODY, NO_KEY]),
        (Goes::OpensNoPort, "", 0, &[]),
    ] {
        let (code, output, errors, at) = beside_a_start(goes, file);
        assert_eq!(
            (code, output.as_str(), at),
            (Code::Done, "clean", waited),
            "{goes:?}: {errors}"
        );
        let lines: Vec<&str> = errors.lines().collect();
        assert_eq!(lines.len(), says.len(), "{goes:?}: {errors}");
        for (line, says) in lines.iter().zip(says) {
            assert!(line.starts_with(says), "{goes:?}: {errors}");
        }
    }
}

/// The whole wait of a look for a daemon that starts, in milliseconds.
fn whole_wait() -> u64 {
    crate::cli::client::WAIT.as_secs() * 1000
}

/// `hive sanitize -` of a clean text in a home with `allows` as its `sanitizer.toml`, whose daemon starts: its code, its
/// output, its errors, and how long it waited, in milliseconds.
fn beside_a_start(goes: Goes, allows: &str) -> (Code, String, String, u64) {
    let home = Home::new("sanitize-starts").expect("a home of the test");
    let folder = home.folder().to_owned();
    std::fs::write(folder.join(FILE), allows).expect("a file");
    let lock = HomeLock::take(&folder).expect("the test holds the lock of the home");
    let this = process(std::process::id()).expect("this process");
    let word = |process| Word {
        process,
        step: Step::Opens,
    };
    write_word(&folder, &word(this)).expect("the word is written");
    let without = if goes == Goes::Refuses {
        vec![Resource::Installation]
    } else {
        Vec::new()
    };
    let api = MockApi::start(Options {
        without,
        ..Options::new(logs().join("seed"), folder.clone(), mock_api::draw())
    })
    .expect("the mock server starts");
    let file = ApiFile {
        api: MAJOR,
        port: api.address().port(),
        token: api.token().clone(),
        proof: api.proof().clone(),
    };
    // The mock wrote it at once, and a daemon that starts has none yet.
    std::fs::remove_file(folder.join("api.json")).expect("the file of the mock goes");
    let clock = SimulatedClock::new(Timestamp::from_unix_millis(7).expect("a time"));
    let began = clock.now();
    let at_a_pause = move || match goes {
        Goes::Serves | Goes::Refuses => {
            write_api_file(&folder, &file).expect("api.json is written");
        }
        Goes::Dies => {
            // The system made the process of this id at another time, so the one of the word is gone.
            let made = this.made + 1;
            write_word(&folder, &word(Process { made, ..this })).expect("the word is written");
        }
        Goes::OpensNoPort => {}
    };
    let (code, output, errors) = by_hand(clock.clone(), at_a_pause, || {
        called(&["-"], b"clean", home.folder(), run)
    });
    let waited = clock.now().since(began).map_or(0, u64::from);
    drop((api, lock));
    (code, output, errors, waited)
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
