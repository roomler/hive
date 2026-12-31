//! `hive sanitize --allow` at a terminal of the test's own, over a vault of the test's own. Every value is invented.

use std::cell::Cell;
use std::collections::BTreeMap;

use hive_core::clock::{NoEntropy, SimulatedClock};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;
use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::ALLOWED;
use hive_testkit::runner::home::Home;

use super::super::{allowed, ran};
use super::*;
use crate::cli::answer::terminal::Size;
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::words::Parsed;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// The random bytes of a test, and the digits that they give.
pub(crate) struct Drawn;

impl Entropy for Drawn {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        Ok([0, 0, 18, 219, 9, 9, 9, 9, 9, 9])
    }
}

pub(crate) const DIGITS: &str = "4827\n";

/// The terminal of the person of a test.
pub(crate) struct Desk {
    pub(crate) is_there: bool,
    pub(crate) drops: bool,
    pub(crate) size: Option<Size>,
    /// What happens while the person is asked.
    pub(crate) meanwhile: Cell<Option<Box<dyn FnOnce()>>>,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            is_there: true,
            drops: true,
            size: Some(Size {
                columns: 80,
                rows: 50,
            }),
            meanwhile: Cell::default(),
        }
    }
}

impl Terminal for Desk {
    fn answers(&self) -> bool {
        self.is_there
    }

    fn shows(&self) -> bool {
        self.is_there
    }

    fn size(&self) -> Option<Size> {
        self.size
    }

    fn drop_typed(&self) -> io::Result<()> {
        if let Some(happens) = self.meanwhile.take() {
            happens();
        }
        self.drops
            .then_some(())
            .ok_or_else(|| io::ErrorKind::Unsupported.into())
    }
}

/// A token of a form that ships with Hive. It is put together here, so that no search of this repository
/// takes it for one.
pub(crate) fn token() -> String {
    format!("ghp_{}", "aB3dE6".repeat(6))
}

/// A signed token, which two patterns find behind `Bearer`.
fn signed() -> String {
    let part = "aB3dE6gH1jK2".repeat(3);
    format!("eyJ{part}.eyJ{part}.{part}")
}

/// The time at which the person of the tests allows a text.
pub(crate) fn said_at() -> Timestamp {
    "2026-12-24T22:40:00.000Z".parse().expect("a time")
}

/// The home of a test, in which `notes.md` holds `text`.
fn home(text: &str) -> Home {
    let home = Home::new("allow").expect("a home");
    fs::write(home.folder().join("notes.md"), text).expect("a file");
    home
}

/// The sanitizer of the tests with what `home` adds, as the command makes it.
pub(crate) fn of(home: &Home) -> HomeSanitizer {
    let (sanitizer, told, _) = guarding();
    told.stands_in(home.folder());
    sanitizer.adds_and_allows(file_of(home.folder(), &Disk));
    sanitizer
}

/// `hive sanitize notes.md` with `words`, where the person types `typed`: its code and all that it said.
fn runs(
    home: &Home,
    words: &[(&'static str, &str)],
    typed: &str,
    does: impl FnOnce(&mut Call<'_, '_>) -> Code,
) -> (Code, String) {
    let file = home.folder().join("notes.md");
    let mut values = BTreeMap::from([("<file>", vec![file.to_string_lossy().into_owned()])]);
    values.extend(
        words
            .iter()
            .map(|(name, word)| (*name, vec![(*word).to_owned()])),
    );
    let parsed = Parsed {
        path: vec!["sanitize"],
        values,
    };
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let mut out = Out::new(&mut output, Style::PLAIN);
    let mut input = typed.as_bytes();
    let code = does(&mut Call {
        home: home.folder(),
        parsed: &parsed,
        look: None,
        out: &mut out,
        errors: &mut errors,
        input: &mut input,
    });
    errors.extend(output);
    (code, String::from_utf8(errors).expect("a text"))
}

/// The same with `--allow` and `--note`, at `desk`, below the process `harness` of a session.
fn allows(
    home: &Home,
    (place, note): (&str, &str),
    typed: &str,
    sanitizer: &HomeSanitizer,
    (desk, harness): (&Desk, Option<u32>),
) -> (Code, String) {
    let words = [("--allow", place), ("--note", note)];
    runs(home, &words, typed, |call| {
        let here = Here {
            terminal: desk,
            harness,
            clock: &SimulatedClock::new(said_at()),
            entropy: &Drawn,
            projects: &no_project,
            place: &|_, _| panic!("no text lies anywhere"),
            yeses: None,
            default_home: Some(home.folder()),
        };
        allowed(call, sanitizer, &here)
    })
}

/// No text is of a project.
fn no_project(word: &str) -> Result<Project, String> {
    panic!("the project {word} is asked for");
}

/// The words of a command, in one line each, as the width of a terminal does not break them.
pub(crate) fn unbroken(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The question names the home where it is another one than the default one of the person, and where they have none.
#[test]
fn another_home_than_the_default_one_is_named() {
    let words = [("--allow", "1:3"), ("--note", "a test")];
    for (is_the_default, is_named) in [(true, false), (false, true)] {
        let home = home(&format!("a {}\n", token()));
        let (code, said) = runs(&home, &words, DIGITS, |call| {
            let here = Here {
                terminal: &Desk::default(),
                harness: None,
                clock: &SimulatedClock::new(said_at()),
                entropy: &Drawn,
                projects: &no_project,
                place: &|_, _| panic!("no text lies anywhere"),
                yeses: None,
                default_home: is_the_default.then_some(home.folder()),
            };
            allowed(call, &of(&home), &here)
        });
        assert_eq!(code, Code::Done, "{said}");
        let one_word = |text: &str| text.replace(char::is_whitespace, "");
        let said = one_word(&said);
        assert_eq!(said.contains("yourdefaultone"), is_named, "{said}");
        let folder = home.folder().to_str().expect("a text");
        let named = one_word(&format!("another home than your default one: {folder}"));
        assert_eq!(said.contains(&named), is_named, "{said}");
    }
}

/// A text is allowed in a file, where the person can look at it, and not on the standard input.
#[test]
fn nothing_is_allowed_of_the_standard_input() {
    let home = home("");
    let words = [("<file>", "-"), ("--allow", "1:3"), ("--note", "a test")];
    let (code, said) = runs(&home, &words, DIGITS, |call| {
        let here = Here {
            terminal: &Desk::default(),
            harness: None,
            clock: &SimulatedClock::new(said_at()),
            entropy: &Drawn,
            projects: &no_project,
            place: &|_, _| panic!("no text lies anywhere"),
            yeses: None,
            default_home: Some(home.folder()),
        };
        allowed(call, &of(&home), &here)
    });
    assert_eq!(code, Code::Failed);
    assert!(said.contains("at a terminal and in a file"), "{said}");
}

/// A file that holds as many texts as it may takes no other, and stays as it is.
#[test]
fn a_full_file_takes_no_other_text() {
    let home = home(&format!("a {}\n", token()));
    let toml = home.folder().join(FILE);
    let full: String = (0..ALLOWED)
        .map(|nth| {
            let at = said_at();
            format!("[[allow]]\npattern = \"github-token\"\nprint = \"{nth:064x}\"\nat = \"{at}\"\nnote = \"n\"\n")
        })
        .collect();
    fs::write(&toml, &full).expect("a file");
    let asked = ("1:3", "a test");
    let (code, said) = allows(&home, asked, DIGITS, &of(&home), (&Desk::default(), None));
    assert_eq!(code, Code::Failed);
    assert!(
        unbroken(&said).contains("holds as many texts as it may"),
        "{said}"
    );
    assert_eq!(fs::read_to_string(&toml).expect("a file"), full);
}

/// The person allows two texts, one after the other. The file keeps what stood in it and holds neither of the
/// texts, the question says how long the text is and where it passes, and both pass from then on.
#[test]
fn a_person_allows_what_a_pattern_found() {
    let (one, two) = (token(), format!("glpat-{}", "aB3dE".repeat(4)));
    let text = format!("a {one}\nü {two}\n");
    let home = home(&text);
    let toml = home.folder().join(FILE);
    let before = "# mine\n[deny]\nread = [\"**/a.txt\"]";
    fs::write(&toml, before).expect("a file");
    for (place, typed, says) in [
        (
            "1:3",
            DIGITS,
            "the 40 characters from 1:3 on, which look like `github-token`",
        ),
        (
            "2:9",
            " 4827 \r\n",
            "the 26 characters from 2:3 on, which look like `gitlab-token`",
        ),
    ] {
        let asked = (place, "of a \"test\"");
        let (code, words) = allows(&home, asked, typed, &of(&home), (&Desk::default(), None));
        let words = unbroken(&words);
        assert_eq!(code, Code::Done, "{words}");
        for part in [
            says,
            "in every project",
            "until you take the entry out of sanitizer.toml",
            "Hive holds them until you say yes once more",
            "once more before you answer",
            "Type 4827",
            "Hive holds the text until you say yes to the question about it in the inbox",
        ] {
            assert!(words.contains(part), "{part}: {words}");
        }
        assert!(!words.contains(&one) && !words.contains(&two), "{words}");
        // The code is that of the entry as the daemon reads it, and no other is said.
        let key = AllowKey::of(home.folder()).expect("it reads");
        let entries = file_of(home.folder(), &Disk).adds.allowed;
        let own = entries.last().expect("the entry");
        let code = key.expect("a key").code(own);
        assert!(
            words.contains(&format!("It opens with the code {code}.")),
            "{words}"
        );
        assert_eq!(words.matches("the code ").count(), 1, "{words}");
        // The key is drawn for the first of them, and the second finds it.
        assert!(!words.contains("was drawn"), "{words}");
    }
    let written = fs::read_to_string(&toml).expect("a file");
    assert!(
        written.starts_with(&format!("{before}\n\n[[allow]]\n")),
        "{written}"
    );
    assert!(
        !written.contains(&one) && !written.contains(&two),
        "{written}"
    );
    let force = file_of(home.folder(), &Disk);
    let times: Vec<_> = force.adds.allowed.iter().map(|one| one.at).collect();
    assert_eq!((times, force.adds.problems), (vec![said_at(); 2], vec![]));
    assert_eq!(force.adds.read.len(), 1);
    let sanitizer = of(&home);
    let (code, words) = runs(&home, &[], "", |call| ran(call, &sanitizer));
    let by = format!(
        "passes by an entry of `sanitizer.toml` of {}: of a \"test\"\n",
        said_at()
    );
    let lines = words.strip_suffix(&text).expect("the text, as it came");
    let said: Vec<&str> = lines.split_inclusive('\n').collect();
    assert_eq!((code, said.len()), (Code::Done, 2), "{words}");
    for (line, what) in said.iter().zip([
        "1:3: what looks like `github-token`",
        "2:3: what looks like `gitlab-token`",
    ]) {
        assert!(line.ends_with(&format!("notes.md:{what} {by}")), "{line}");
    }
    // Without the key nothing is allowed any more.
    fs::remove_file(home.folder().join("sanitizer.key")).expect("the key goes");
    let (sanitizer, words) = (of(&home), "looks like github-token");
    assert!(sanitizer.lifts_nothing().is_some());
    assert!(
        runs(&home, &[], "", |call| ran(call, &sanitizer))
            .1
            .contains(words)
    );
    // Where one is drawn anew, the person is told what became of the entries that stand there.
    let asked = ("1:3", "again");
    let (code, words) = allows(&home, asked, DIGITS, &sanitizer, (&Desk::default(), None));
    let words = unbroken(&words);
    assert_eq!(code, Code::Done, "{words}");
    let gone = "a new one was drawn. The 2 that the file allowed before were known by the old one";
    assert!(words.contains(gone), "{words}");
}

/// Two patterns find a signed token behind `Bearer`. The one question names both, and an entry for each is written.
#[test]
fn one_question_allows_what_two_patterns_find_at_the_place() {
    let text = format!("Authorization: Bearer {}\n", signed());
    let home = home(&text);
    let (code, words) = allows(
        &home,
        ("1:30", "a"),
        DIGITS,
        &of(&home),
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Done, "{words}");
    let words = unbroken(&words);
    for name in ["`bearer-token`", "`signed-token`"] {
        assert_eq!(words.matches(name).count(), 1, "{words}");
    }
    assert_eq!(words.matches("Type 4827").count(), 1, "{words}");
    let force = file_of(home.folder(), &Disk);
    assert_eq!(force.adds.allowed.len(), 2);
    let sanitizer = of(&home);
    let (code, words) = runs(&home, &[], "", |call| ran(call, &sanitizer));
    let lines = words.strip_suffix(&text).expect("the text, as it came");
    assert_eq!(code, Code::Done, "{words}");
    for name in ["`bearer-token`", "`signed-token`"] {
        let said = format!("1:23: what looks like {name} passes by an entry");
        assert_eq!(lines.matches(&said).count(), 1, "{words}");
    }
}

/// Nobody but a person at a terminal who types the digits of the question allows anything, and never a value of the
/// vault. In the shell of a session a terminal and the digits are not enough. The file is not made.
#[test]
fn nothing_is_allowed_without_the_digits_of_a_person() {
    let home = home(&format!("a {}\n{VALUE}\n", token()));
    let toml = home.folder().join(FILE);
    let refused_at = |desk: &Desk, harness, place: &str, note: &str, typed: &str, why: &str| {
        let (code, words) = allows(&home, (place, note), typed, &of(&home), (desk, harness));
        let words = unbroken(&words);
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why), "{why}: {words}");
        assert!(
            !words.contains(VALUE) && !words.contains(&token()),
            "{words}"
        );
        assert!(!toml.exists(), "{words}");
    };
    let none = Desk {
        is_there: false,
        ..Desk::default()
    };
    refused_at(&none, None, "1:3", "a", DIGITS, "at a terminal");
    let own = Desk::default();
    refused_at(
        &own,
        Some(41),
        "1:3",
        "a",
        DIGITS,
        "belongs to the process 41",
    );
    let keeps = Desk {
        drops: false,
        ..Desk::default()
    };
    refused_at(
        &keeps,
        None,
        "1:3",
        "a",
        DIGITS,
        "does not drop what was typed",
    );
    let small = Desk {
        size: None,
        ..Desk::default()
    };
    refused_at(&small, None, "1:3", "a", DIGITS, "how large it is");
    let refused = |place: &str, note: &str, typed: &str, why: &str| {
        refused_at(&own, None, place, note, typed, why);
    };
    for typed in ["", "\n", "yes\n", "4828\n", "4827 4827\n"] {
        refused(
            "1:3",
            "a",
            typed,
            "the digits of the question were not typed",
        );
    }
    refused("1:1", "a", DIGITS, "no pattern finds");
    refused("2:1", "a", DIGITS, "no pattern finds");
    for place in ["1", "0:1", "1:0", "9:1", "a:b", ""] {
        refused(place, "a", DIGITS, "is no place");
    }
    refused("1:3", " ", DIGITS, "give a note");
    refused("1:3", "a\nb", DIGITS, "give a note");
    refused("1:3", &"a".repeat(NOTE + 1), DIGITS, "give a note");
    refused("1:3", VALUE, DIGITS, "the note holds the text itself");
}

/// The person looks at the file once more before they answer. What they saw then is what they allowed, so nothing is
/// where the file holds another text by the time of the answer, or is gone.
#[test]
fn nothing_is_allowed_of_a_file_that_changed_while_the_person_was_asked() {
    let text = format!("a {}\n", token());
    let changes: [fn(&Path); 3] = [
        |file| fs::write(file, "a harmless line\n").expect("a file"),
        |file| fs::write(file, format!("b {}\n", token())).expect("a file"),
        |file| fs::remove_file(file).expect("the file goes"),
    ];
    for change in changes {
        let home = home(&text);
        let file = home.folder().join("notes.md");
        let desk = Desk {
            meanwhile: Cell::new(Some(Box::new(move || change(&file)))),
            ..Desk::default()
        };
        let asked = ("1:3", "a test");
        let (code, words) = allows(&home, asked, DIGITS, &of(&home), (&desk, None));
        assert_eq!(code, Code::Failed, "{words}");
        let words = unbroken(&words);
        assert!(
            words.contains("notes.md changed while you were asked"),
            "{words}"
        );
        assert!(!home.folder().join(FILE).exists(), "{words}");
    }
    // One that is written with the same text is the same.
    let home = home(&text);
    let (file, same) = (home.folder().join("notes.md"), text.clone());
    let desk = Desk {
        meanwhile: Cell::new(Some(Box::new(move || {
            fs::write(&file, same).expect("a file");
        }))),
        ..Desk::default()
    };
    let (code, words) = allows(&home, ("1:3", "a test"), DIGITS, &of(&home), (&desk, None));
    assert_eq!(code, Code::Done, "{words}");
}

/// Each place that an entry let pass is said, however the text is written there, and `--check` ends as where nothing
/// was found. One that is masked all the same did not pass, the character is left out where a secret ended before it
/// in the line, and a note is masked as every text is.
#[test]
fn what_an_entry_let_pass_is_said() {
    let home = home(&format!("a {}\n", token()));
    let (code, words) = allows(
        &home,
        ("1:3", "of a test"),
        DIGITS,
        &of(&home),
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Done, "{words}");
    let told = |text: &str| {
        fs::write(home.folder().join("notes.md"), text).expect("a file");
        let sanitizer = of(&home);
        let check = [("--check", "")];
        let (code, words) = runs(&home, &check, "", |call| ran(call, &sanitizer));
        let by = " what looks like `github-token` passes by an entry of `sanitizer.toml` of ";
        let lines = words.lines().filter(|line| line.contains(by));
        let places: Vec<String> = lines
            .map(|line| {
                let (place, rest) = line.split_once(by).expect("such a line");
                let (_, place) = place.split_once("notes.md:").expect("the file");
                let note = rest.split_once(": ").expect("a note").1;
                format!("{place} {note}")
            })
            .collect();
        (code, places)
    };
    let escaped = format!("{{\"a\":\"\\u0067{}\"}}\n", &token()[1..]);
    for (text, places) in [
        (format!("ü {}\n", token()), vec!["1:3: of a test"]),
        (
            format!("a\n\n{0} {0}\n", token()),
            vec!["3:1: of a test", "3:42: of a test"],
        ),
        (escaped, vec!["1:7: of a test"]),
        ("nothing\n".to_owned(), vec![]),
    ] {
        assert_eq!(
            told(&text),
            (Code::Done, places.iter().map(|&of| of.to_owned()).collect()),
            "{text}"
        );
    }
    let (code, places) = told(&format!("{VALUE} and {}\n", token()));
    assert_eq!(
        (code, places),
        (Code::Failed, vec!["1: of a test".to_owned()])
    );
    // The part of a longer secret is masked with it.
    let within = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        token()
    );
    assert_eq!(told(&within), (Code::Failed, vec![]));
    let toml = home.folder().join(FILE);
    let entries = fs::read_to_string(&toml).expect("a file");
    let other = format!("glpat-{}", "aB3dE".repeat(4));
    fs::write(&toml, entries.replace("of a test", &other)).expect("a file");
    let (_, places) = told(&token());
    let is_not_shown = "1:1: its note is not shown, since a secret stands in it";
    assert_eq!(places, [is_not_shown]);
}

/// The note stands in the file as it is, so it holds nothing of what is allowed: a pattern finds the password of an
/// address and would not find it in a note.
#[test]
fn a_note_does_not_hold_the_text() {
    let password = "hunter-of-notes-22";
    let home = home(&format!("postgres://app:{password}@db.example/main\n"));
    let note = format!("the password {password}");
    let asked = ("1:16", note.as_str());
    let (code, words) = allows(&home, asked, DIGITS, &of(&home), (&Desk::default(), None));
    assert_eq!(code, Code::Failed);
    assert!(words.contains("the note holds the text itself"), "{words}");
    assert!(!words.contains(password) && !home.folder().join(FILE).exists());
}

/// A value of the vault may have the form of a pattern. It is never allowed, whatever finds it. One that is too short
/// for the vault to find cannot be told from another, so where the vault keeps one, no text as short is allowed.
#[test]
fn a_value_of_the_vault_is_not_allowed_where_a_pattern_finds_it() {
    let home = home(&format!(
        "a {}\npostgres://app:brief-7x@db.example/main\n",
        token()
    ));
    let toml = home.folder().join(FILE);
    let (sanitizer, told, _) = guarding();
    told.stands_in(home.folder());
    told.guards(&[(HANDLE, Box::leak(token().into_boxed_str()))]);
    told.keeps_a_short_one();
    for (place, why) in [
        ("1:3", "stands a value of the vault"),
        ("2:16", "the vault keeps a value that is as short"),
    ] {
        let (code, words) = allows(
            &home,
            (place, "a"),
            DIGITS,
            &sanitizer,
            (&Desk::default(), None),
        );
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why), "{words}");
        assert!(
            !words.contains(&token()) && !words.contains("brief-7x"),
            "{words}"
        );
        assert!(!toml.exists(), "{words}");
    }
    // Where the vault keeps none, such a text is allowed as any other.
    let (code, words) = allows(
        &home,
        ("2:16", "a"),
        DIGITS,
        &of(&home),
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Done, "{words}");
}

/// An entry that would lift nothing is not written, and the reason is the one that holds: the text is written with
/// escapes, or another secret reaches over the place.
#[test]
fn an_entry_that_would_lift_nothing_is_not_written() {
    let escaped = format!("{{\"key\":\"{}\\u0061bc\"}}", token());
    let two = format!("{}-{}", signed(), signed().replace('a', "b"));
    for (text, place, why, other) in [
        (escaped, "1:9", "written with escapes", "another secret"),
        (
            two,
            "1:1",
            "another secret reaches over the place",
            "escapes",
        ),
    ] {
        let home = home(&text);
        let (code, words) = allows(
            &home,
            (place, "a"),
            DIGITS,
            &of(&home),
            (&Desk::default(), None),
        );
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why) && !words.contains(other), "{words}");
        assert!(
            !words.contains(&token()) && !words.contains(&signed()),
            "{words}"
        );
        assert!(!home.folder().join(FILE).exists(), "{words}");
    }
}

/// While the vault cannot be read nobody can say that a text is none of its values, so nothing is allowed. A file that
/// does not read is not written to, and nor is one that changed while the person was asked.
#[test]
fn nothing_is_allowed_while_the_vault_or_the_file_cannot_be_read() {
    let home = home(&token());
    let toml = home.folder().join(FILE);
    let (sanitizer, told, _) = guarding();
    sanitizer.ready();
    told.closes(Some("locked"));
    told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
    let (code, words) = allows(
        &home,
        ("1:1", "a"),
        DIGITS,
        &sanitizer,
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Failed);
    assert!(
        words.contains("nothing can be allowed now") && words.contains("locked"),
        "{words}"
    );
    let off = "off = true\n";
    fs::write(&toml, off).expect("a file");
    let (code, words) = allows(
        &home,
        ("1:1", "a"),
        DIGITS,
        &of(&home),
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Failed);
    assert!(words.contains("does not read, at line 1"), "{words}");
    assert_eq!(fs::read_to_string(&toml).expect("a file"), off);
    fs::write(&toml, "# one\n").expect("a file");
    let (sanitizer, other) = (of(&home), toml.clone());
    let changes = move || fs::write(other, "# another\n").expect("a file");
    let desk = Desk {
        meanwhile: Cell::new(Some(Box::new(changes))),
        ..Desk::default()
    };
    let (code, words) = allows(&home, ("1:1", "a"), DIGITS, &sanitizer, (&desk, None));
    assert_eq!(code, Code::Failed);
    assert!(words.contains("changed while you were asked"), "{words}");
    assert_eq!(fs::read_to_string(&toml).expect("a file"), "# another\n");
}

/// The file with the texts is its owner's alone from then on, and a link to it stays one.
#[cfg(unix)]
#[test]
fn the_file_is_its_owners_alone_and_a_link_to_it_stays() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let home = home(&token());
    let (toml, real) = (home.folder().join(FILE), home.folder().join("mine.toml"));
    fs::write(&real, "# mine\n").expect("a file");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o644)).expect("a mode");
    symlink(&real, &toml).expect("a link");
    let (code, words) = allows(
        &home,
        ("1:1", "a"),
        DIGITS,
        &of(&home),
        (&Desk::default(), None),
    );
    assert_eq!(code, Code::Done, "{words}");
    assert!(fs::symlink_metadata(&toml).expect("the link").is_symlink());
    let written = fs::read_to_string(&real).expect("a file");
    assert!(written.starts_with("# mine\n\n[[allow]]\n"), "{written}");
    let mode = fs::metadata(&real).expect("the file").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
