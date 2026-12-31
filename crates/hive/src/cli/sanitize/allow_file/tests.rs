//! `hive sanitize --allow-file` at a terminal of the test's own, over files that the test makes. Every value is invented.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use hive_core::clock::SimulatedClock;
use hive_core::id::RANDOM_BYTES;
use hive_registry::file::Disk;
use hive_registry::kinds::sanitizer::{InForce, NOTE};
use hive_testkit::runner::home::Home;
use hive_vault::folder::Files as _;
use serde_json::json;

use super::super::allow::tests::{DIGITS, Desk, Drawn, of, said_at, token, unbroken};
use super::super::allowed;
use super::*;
use crate::cli::code::Code;
use crate::cli::out::{Out, Style};
use crate::cli::words::Parsed;
use crate::sanitizer::allowed::AllowKey;
use crate::sanitizer::file_of;
use crate::sanitizer::tests::VALUE;
use crate::vault::files::HomeFiles;

const NAME: &str = ".env.test";

/// The project that the home of a test knows, by the word `shop`.
fn shop() -> Project {
    Project {
        id: ProjectId::new(said_at(), [6; RANDOM_BYTES]),
        path: "clients/shop".to_owned(),
    }
}

/// A home of Hive, and beside it a folder with the file [`NAME`], to which no link leads.
struct Case {
    home: Home,
    _beside: Home,
    folder: PathBuf,
    /// The sanitizer of the command over the home.
    sanitizer: fn(&Home) -> HomeSanitizer,
    /// Whether a session of the project could be given the file where it lies.
    place: Given,
    /// Whether the home is the default one of the person.
    is_the_default: bool,
    /// How often the daemon was asked for the project.
    asked: Cell<usize>,
    /// What it says from the second time on, where that is another thing.
    then: Option<Result<Project, String>>,
}

/// The sanitizer as the command makes it, which knows where the home is.
fn at_its_home(home: &Home) -> HomeSanitizer {
    let clock = Arc::new(SimulatedClock::new(said_at()));
    HomeSanitizer::as_it_stands(home.folder(), clock)
}

impl Case {
    fn new(text: &str) -> Self {
        let home = Home::new("allow-file").expect("a home");
        let beside = Home::new("allow-file-beside").expect("a folder");
        let led = fs::canonicalize(beside.folder()).expect("it is there");
        let led = led.to_str().expect("a text").trim_start_matches(r"\\?\");
        let folder = PathBuf::from(led);
        fs::write(folder.join(NAME), text).expect("a file");
        Self {
            home,
            _beside: beside,
            folder,
            sanitizer: of,
            place: Given::There,
            is_the_default: true,
            asked: Cell::default(),
            then: None,
        }
    }

    /// The path of the file `name` beside the home.
    fn at(&self, name: &str) -> String {
        let file = name
            .split('/')
            .fold(self.folder.clone(), |at, name| at.join(name));
        file.to_str().expect("a text").to_owned()
    }

    /// `hive sanitize` with these words, where the person types `typed` at `desk`, below the process `harness` of a
    /// session: its code and all that it said.
    fn runs(
        &self,
        words: &[(&'static str, &str)],
        typed: &str,
        (desk, harness): (&Desk, Option<u32>),
    ) -> (Code, String) {
        let words = words
            .iter()
            .map(|(name, word)| (*name, vec![(*word).to_owned()]));
        let parsed = Parsed {
            path: vec!["sanitize"],
            values: words.collect::<BTreeMap<_, _>>(),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut out = Out::new(&mut output, Style::PLAIN);
        let mut input = typed.as_bytes();
        let mut call = Call {
            home: self.home.folder(),
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        };
        let here = Here {
            terminal: desk,
            harness,
            clock: &SimulatedClock::new(said_at()),
            entropy: &Drawn,
            projects: &|word| {
                let nth = self.asked.replace(self.asked.get() + 1);
                match (word, &self.then) {
                    (_, Some(then)) if nth > 0 => then.clone(),
                    ("shop", _) => Ok(shop()),
                    _ => Err(format!(
                        "--project names \"{word}\", which is no project of this home."
                    )),
                }
            },
            place: &|_, _| self.place.clone(),
            yeses: None,
            default_home: self.is_the_default.then_some(self.home.folder()),
        };
        let code = allowed(&mut call, &(self.sanitizer)(&self.home), &here);
        errors.extend(output);
        (code, String::from_utf8(errors).expect("a text"))
    }

    /// The same for `file`, which is to be allowed for the project `shop` with a note.
    fn allows(&self, file: &str, typed: &str, desk: &Desk) -> (Code, String) {
        let words = [
            ("<file>", file),
            ("--allow-file", ""),
            ("--project", "shop"),
            ("--note", "the tests"),
        ];
        let (code, said) = self.runs(&words, typed, (desk, None));
        (code, unbroken(&said))
    }

    /// The file of the home, or nothing.
    fn toml(&self) -> Option<String> {
        fs::read_to_string(self.home.folder().join(FILE)).ok()
    }

    fn force(&self) -> InForce {
        file_of(self.home.folder(), &Disk)
    }
}

/// The question names the whole path, the rule, the project and how wide the yes is, and says how many secrets stand
/// there and none of them. The entry holds the path, the project, the time and the note, and the code is that of the entry
/// as the daemon reads it. A second entry for the same file and project is not written.
#[test]
fn a_person_allows_one_file_for_one_project() {
    let case = Case::new(&format!("A={}\nB=2\n", token()));
    let before = "# mine\n[deny]\nread = [\"**/a.txt\"]";
    fs::write(case.home.folder().join(FILE), before).expect("a file");
    let file = case.at(NAME);
    let (code, words) = case.allows(&file, DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    let whole = unbroken(&format!("the file `{file}`"));
    let id = format!(
        "The project has the id {}, which the question in the inbox names too, and says of itself that it is `clients/shop`.",
        shop().id
    );
    for part in [
        "the rule `**/.env.*` keeps from every session",
        &id,
        "none in another checkout or worktree",
        "or, where that is in no checkout, in the folder of the file or above it",
        "The tools of its harness that read a file and that search in one give it, and no command does",
        "One that Hive does not know goes to the model as it stands",
        "whatever stands in the file later",
        "It finds one there now.",
        "until you say yes once more",
        "Type 4827",
        "No session is given the file until you say yes to the question about it in the inbox",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
    // A path longer than a line is broken within a name.
    let joined = |text: &str| text.replace(' ', "");
    assert!(joined(&words).contains(&joined(&whole)), "{whole}: {words}");
    assert!(!words.contains(&token()), "{words}");
    let force = case.force();
    let [entry] = force.adds.files.as_slice() else {
        panic!("one entry: {force:?}");
    };
    assert_eq!(
        (entry.path.as_str(), entry.project),
        (file.as_str(), shop().id)
    );
    assert_eq!((entry.at, entry.note.as_str()), (said_at(), "the tests"));
    assert_eq!((force.adds.read.len(), force.adds.problems.len()), (1, 0));
    let written = case.toml().expect("the file");
    assert!(
        written.starts_with(&format!("{before}\n\n[[allow_file]]\n")),
        "{written}"
    );
    assert!(!written.contains(&token()), "{written}");
    let key = AllowKey::of(case.home.folder())
        .expect("it reads")
        .expect("a key");
    let opens = format!("It opens with the code {}.", key.code(entry));
    assert!(words.contains(&opens), "{words}");
    let (code, words) = case.allows(&file, DIGITS, &Desk::default());
    assert_eq!(code, Code::Failed, "{words}");
    assert!(
        words.contains("has an entry for this file and project already, at line 5"),
        "{words}"
    );
    assert!(
        words.contains("Nobody can say now whether you said yes to it"),
        "{words}"
    );
    for named in [
        "Nobody can say for sure now",
        "another home than your default one",
    ] {
        assert!(!words.contains(named), "{words}");
    }
    assert_eq!(case.toml().as_deref(), Some(written.as_str()));
}

/// Nobody but a person at a terminal who types the digits of the question allows a file. In the shell of a session a
/// terminal and the digits are not enough, and nothing is looked at there. The file of the home is not made.
#[test]
fn no_file_is_allowed_without_the_digits_of_a_person() {
    let case = Case::new("PORT=1\n");
    let file = case.at(NAME);
    let nothing = |why: &str, (code, words): (Code, String)| {
        let words = unbroken(&words);
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why), "{why}: {words}");
        assert_eq!(case.toml(), None, "{words}");
    };
    let all = |file| {
        [
            ("<file>", file),
            ("--allow-file", ""),
            ("--project", "shop"),
            ("--note", "a"),
        ]
    };
    let desk = Desk::default();
    let none = Desk {
        is_there: false,
        ..Desk::default()
    };
    nothing(
        "belongs to the process 41",
        case.runs(&all(&file), DIGITS, (&desk, Some(41))),
    );
    // Not even whether the file is there is said to a session.
    let gone = case.at("gone/.env");
    let gone = case.runs(&all(&gone), DIGITS, (&desk, Some(41)));
    nothing(
        "Only the person allows a file, and this command comes from a process of a session",
        gone,
    );
    nothing(
        "at a terminal",
        case.runs(&all(&file), DIGITS, (&none, None)),
    );
    nothing(
        "at a terminal and in a file",
        case.runs(&all("-"), DIGITS, (&desk, None)),
    );
    for typed in ["", "\n", "yes\n", "4828\n"] {
        nothing(
            "the digits of the question were not typed",
            case.runs(&all(&file), typed, (&desk, None)),
        );
    }
    let file = file.as_str();
    let long = "a".repeat(NOTE + 1);
    for (words, why) in [
        (
            vec![("--project", "shop")],
            "goes with --project and --note",
        ),
        (vec![("--note", "a")], "goes with --project and --note"),
        (
            vec![("--project", "other"), ("--note", "a")],
            "names \"other\", which is no project",
        ),
        (vec![("--project", "shop"), ("--note", " ")], "give a note"),
        (
            vec![("--project", "shop"), ("--note", "a\nb")],
            "give a note",
        ),
        (
            vec![("--project", "shop"), ("--note", &long)],
            "give a note",
        ),
        (
            vec![("--project", "shop"), ("--note", VALUE)],
            "or a secret",
        ),
    ] {
        let words = [vec![("<file>", file), ("--allow-file", "")], words].concat();
        nothing(why, case.runs(&words, DIGITS, (&desk, None)));
    }
    let words = [
        ("<file>", file),
        ("--allow", "1:1"),
        ("--project", "shop"),
        ("--note", "a"),
    ];
    nothing(
        "--project goes with --allow-file",
        case.runs(&words, DIGITS, (&desk, None)),
    );
}

/// A file that no session could be given is refused at once, with the reason: one that no rule keeps, one whose rule
/// nobody can lift, one below a folder of a program, a folder, one with a second name, and one that nobody can search.
#[test]
fn a_file_that_no_session_could_be_given_is_refused_at_once() {
    let case = Case::new("PORT=1\n");
    for (name, bytes) in [
        ("readme.md", &b"a"[..]),
        ("id_rsa", b"a"),
        (".aws/test.pem", b"a"),
        ("binary.key", b"\xff\xfe"),
        ("$dollar/.env", b"a"),
    ] {
        let file = PathBuf::from(case.at(name));
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(file, bytes).expect("a file");
    }
    fs::create_dir_all(case.at("folder/.env")).expect("a folder");
    fs::write(case.at("two.pem"), "a").expect("a file");
    fs::hard_link(case.at("two.pem"), case.at("second.txt")).expect("a hard link");
    for (name, why) in [
        ("readme.md", "no rule of the sanitizer keeps this file"),
        (
            "id_rsa",
            "the rule `**/id_rsa` keeps this file from every session, and nobody can lift it",
        ),
        (".aws/test.pem", "it lies below the folder `.aws`"),
        ("binary.key", "it is no text of UTF-8"),
        ("$dollar/.env", "it names one file, by letters, digits"),
        ("folder/.env", "is no plain file with one name"),
        ("two.pem", "is no plain file with one name"),
        ("gone/.env", ".env: "),
    ] {
        let (code, words) = case.allows(&case.at(name), DIGITS, &Desk::default());
        assert_eq!(code, Code::Failed, "{name}: {words}");
        assert!(words.contains(why), "{name}, {why}: {words}");
        assert!(!words.contains("Type 4827"), "{name}: {words}");
        assert_eq!(case.toml(), None, "{name}");
    }
}

/// What the door would refuse for all that is refused before the question: a file in the home of Hive, whatever the name of
/// that is, one that a path under `[deny]` keeps too, and one whose path holds a secret, about which nobody would be asked.
#[test]
fn a_file_that_a_yes_would_not_open_is_refused_before_the_question() {
    let mut case = Case::new("PORT=1\n");
    case.sanitizer = at_its_home;
    let before = "[deny]\nread = [\"**/kept/**\"]\n";
    fs::write(case.home.folder().join(FILE), before).expect("a file");
    let secret = format!("{}/.env", token());
    for name in ["kept/.env", &secret] {
        let file = PathBuf::from(case.at(name));
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(file, "PORT=1\n").expect("a file");
    }
    let own = case.home.folder().join("sanitizer.key");
    fs::write(&own, "PORT=1\n").expect("a file");
    for (file, why) in [
        (
            case.at("kept/.env"),
            "a path under [deny] in sanitizer.toml keeps it",
        ),
        (
            own.to_str().expect("a text").to_owned(),
            "it lies in the home of Hive",
        ),
        (
            case.at(&secret),
            "a part of the whole path of this file is a secret to Hive",
        ),
    ] {
        let (code, words) = case.allows(&file, DIGITS, &Desk::default());
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why), "{why}: {words}");
        assert!(!words.contains("Type 4827"), "{words}");
        assert_eq!(case.toml().as_deref(), Some(before));
    }
}

/// The key of the home is gone, so a new one is drawn, and what the file allowed before is known by none. The command says so,
/// as the one for a text does. It says nothing of it where the key was there, or where nothing was allowed.
#[test]
fn a_key_that_was_drawn_anew_is_said() {
    let case = Case::new("PORT=1\n");
    fs::write(case.at("two.pem"), "PORT=2\n").expect("a file");
    fs::write(case.at("three.pem"), "PORT=3\n").expect("a file");
    let anew = "so a new one was drawn. The 2 that the file allowed before";
    for name in [NAME, "two.pem"] {
        let (code, words) = case.allows(&case.at(name), DIGITS, &Desk::default());
        assert_eq!(code, Code::Done, "{words}");
        assert!(!words.contains("a new one was drawn"), "{words}");
    }
    fs::remove_file(case.home.folder().join("sanitizer.key")).expect("it goes");
    let (code, words) = case.allows(&case.at("three.pem"), DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    assert!(words.contains(anew), "{words}");
}

/// The daemon that knows the projects has to read the entry of a file, which its revision of the API says. One of before would
/// take the entry for a fault of the whole file, and its sanitizer would close. To a read of events by a kind that it does not
/// know it gives an empty page, as each daemon does, so that tells nothing.
#[test]
fn a_daemon_that_may_not_know_the_entry_is_refused() {
    use super::super::{OF_BEFORE, project_by};
    use crate::cli::look::fake::{Fake, id, installation, page, project};
    let of = |revision: u32, build: &str| {
        let mut own = installation("UTC");
        own["api"]["revision"] = revision.into();
        own["build"] = build.into();
        let daemon = Fake::new()
            .with("/v1/installation", own)
            .with("/v1/projects", page(json!([project(1, "shop")])))
            .with("/v1/events", page(json!([])));
        project_by(&daemon, "shop")
    };
    let own = env!("CARGO_PKG_VERSION");
    for (revision, build) in [(45, own), (45, "999.0.0"), (46, own)] {
        let one = of(revision, build).expect("the project");
        assert_eq!((one.id, one.path.as_str()), (id(1), "shop"));
    }
    for (revision, build) in [(44, own), (43, own), (0, own), (44, "999.0.0")] {
        let refused = of(revision, build);
        assert_eq!(refused, Err(OF_BEFORE.to_owned()), "{revision} {build}");
    }
    assert!(OF_BEFORE.contains("nothing was allowed") && OF_BEFORE.contains("hive daemon restart"));
}

/// The daemon is asked once more when the person answered, since another one can have been started meanwhile. Where that may
/// not know the entry, or where the word of the person names another project there, nothing is written, and no key is drawn.
#[test]
fn the_daemon_is_asked_again_before_the_entry_is_written() {
    let other = Project {
        id: ProjectId::new(said_at(), [9; RANDOM_BYTES]),
        ..shop()
    };
    for (then, why) in [
        (Err("it is of before".to_owned()), "it is of before"),
        (
            Ok(other),
            "`shop` is another project than when you were asked",
        ),
    ] {
        let mut case = Case::new("PORT=1\n");
        case.then = Some(then);
        let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
        assert_eq!(code, Code::Failed, "{words}");
        assert!(
            words.contains("Type 4827") && words.contains(why),
            "{words}"
        );
        assert_eq!(case.toml(), None);
        assert!(!case.home.folder().join("sanitizer.key").exists());
        assert_eq!(case.asked.get(), 2);
    }
}

/// An entry of another project for the same file is no entry of this one.
#[test]
fn an_entry_of_another_project_does_not_stand_for_this_one() {
    let case = Case::new("PORT=1\n");
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    let other = ProjectId::new(said_at(), [7; RANDOM_BYTES]).to_string();
    let toml = case.toml().expect("the file");
    let toml = toml.replace(&shop().id.to_string(), &other);
    fs::write(case.home.folder().join(FILE), toml).expect("a file");
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    let force = case.force();
    let projects: Vec<String> = force
        .adds
        .files
        .iter()
        .map(|one| one.project.to_string())
        .collect();
    assert_eq!(projects, [other, shop().id.to_string()]);
}

/// The person is sent to a yes by the code that this command showed them, and nowhere once they answered.
#[test]
fn an_entry_that_stands_is_said_with_what_became_of_its_question() {
    const BY_THE_CODE: &str =
        "a question alone that opens with the code which this command showed you";
    const ANEW: &str = "take the entry out and allow the file again";
    for (became, says, by_the_code, anew) in [
        (
            Became::Yes,
            "You said yes to it in the inbox, and that holds",
            false,
            false,
        ),
        (
            Became::No,
            "Its question in the inbox was answered without a yes of yours",
            false,
            true,
        ),
        (Became::Waits, "It waits for you in the inbox.", true, true),
        (
            Became::Unasked,
            "You were not asked about it in the inbox yet",
            true,
            true,
        ),
        (Became::Off, "while the setting steer is off", true, true),
        (
            Became::ForNone,
            "no yes opens it: take it out",
            false,
            false,
        ),
        (
            Became::Keyless,
            "whatever you said in the inbox, since the key of the home cannot be read",
            false,
            true,
        ),
        (
            Became::Refused,
            "Nobody can say now whether you said yes",
            true,
            true,
        ),
        (
            Became::Unsaid,
            "Nobody can say now whether you said yes",
            true,
            true,
        ),
    ] {
        let words = stands(7, became);
        let begins = "nothing was allowed: sanitizer.toml has an entry for this file and project already, at line 7. ";
        assert!(words.starts_with(begins) && words.contains(says), "{words}");
        assert_eq!(words.contains(BY_THE_CODE), by_the_code, "{words}");
        assert_eq!(words.contains(ANEW), anew, "{words}");
    }
}

/// A place that gives the file, or of which nobody can say it, is refused nowhere, also where a listed folder is away.
#[test]
fn only_a_place_that_gives_nothing_is_refused() {
    let project = Project {
        id: ProjectId::new(said_at(), [1; 10]),
        path: "shop".to_owned(),
    };
    let path: AllowedPath = "/srv/shop/.env.test".parse().expect("a path");
    for then in [Given::There, Given::Unsaid] {
        assert_eq!(nowhere(&then, &path, &project), None);
    }
}

/// Where no session of the project could be given the file, nothing is asked, and the command says whose the folder is. Where
/// nobody can say it for sure, the question says that.
#[test]
fn a_file_that_lies_elsewhere_is_refused_before_the_question() {
    let mut case = Case::new("PORT=1\n");
    for (place, says) in [
        (
            Given::OfAnother("own/blog".to_owned()),
            "lies in a folder of the project `own/blog`, so no session of `clients/shop` could be given it",
        ),
        (
            Given::OfNone,
            "lies in a folder of no project, so no session of `clients/shop`",
        ),
        (
            Given::CutOff,
            "no session of it could be given the file all the same",
        ),
        (
            Given::Away {
                folder: "/srv/away".to_owned(),
                then: Box::new(Given::OfNone),
            },
            "of no project, so no session of `clients/shop` could be given it. A folder is of a project by a file `.hive/project.toml` in it or above it, or by a [[workspace]] in a project file of your home. A folder that is listed for `clients/shop` is not there or gives no answer, so nobody could look from it: /srv/away",
        ),
    ] {
        case.place = place;
        let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
        assert_eq!(code, Code::Failed, "{words}");
        assert!(
            words.contains(says) && words.contains("nothing was allowed"),
            "{words}"
        );
        assert!(!words.contains("Type 4827"), "{words}");
        assert_eq!(case.toml(), None);
    }
    case.place = Given::Unsaid;
    case.is_the_default = false;
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    assert!(
        words.contains(
            "Nobody can say for sure now that a session of this project is given the file"
        ),
        "{words}"
    );
    assert!(
        words.contains("This goes to the Hive of another home than your default one:"),
        "{words}"
    );
}

/// The question says how many secrets stand in the file. One that cannot be searched to its end is refused, since nobody could
/// say it.
#[test]
fn the_secrets_of_the_file_are_counted() {
    let two = format!("A={}\nB={}\nC=3\n", token(), token());
    let case = Case::new(&two);
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    assert!(words.contains("It finds 2 there now."), "{words}");
    let case = Case::new(&format!("{}u0041", "\\".repeat(1 << 18)));
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Failed, "{words}");
    assert!(words.contains("has too many layers of escapes"), "{words}");
    assert!(!words.contains("Type 4827"), "{words}");
}

/// The entry holds the path to which the system leads the word of the command, and the question shows that one.
#[test]
fn the_path_is_the_one_to_which_the_word_leads() {
    let case = Case::new("PORT=1\n");
    fs::create_dir_all(case.at("app")).expect("a folder");
    let by_the_way = case.at("app").replace("app", "app/../.env.test");
    let (code, words) = case.allows(&by_the_way, DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    assert_eq!(case.force().adds.files[0].path.as_str(), case.at(NAME));
    #[cfg(unix)]
    {
        let case = Case::new("PORT=1\n");
        std::os::unix::fs::symlink(case.at(NAME), case.at("link.pem")).expect("a link");
        let (code, words) = case.allows(&case.at("link.pem"), DIGITS, &Desk::default());
        assert_eq!(code, Code::Done, "{words}");
        assert_eq!(case.force().adds.files[0].path.as_str(), case.at(NAME));
    }
}

/// What changes in a case while the person is asked.
type Change = fn(&Case) -> Box<dyn FnOnce()>;

/// Another file that was put in the place of this one while the person was asked is not allowed, and nor is anything where
/// the file of the home changed by then.
#[test]
fn nothing_is_allowed_where_the_file_was_swapped_while_the_person_was_asked() {
    let changes: [(Change, &str); 3] = [
        (
            |case| {
                let (file, other) = (case.at(NAME), case.at("other.txt"));
                Box::new(move || {
                    fs::write(&other, "b").expect("a file");
                    fs::remove_file(&file).expect("it goes");
                    fs::hard_link(other, file).expect("a hard link");
                })
            },
            "is another file than when you were asked",
        ),
        (
            |case| {
                let file = case.at(NAME);
                Box::new(move || fs::remove_file(file).expect("it goes"))
            },
            "is another file than when you were asked",
        ),
        (
            |case| {
                let toml = case.home.folder().join(FILE);
                Box::new(move || fs::write(toml, "# another\n").expect("a file"))
            },
            "sanitizer.toml changed while you were asked",
        ),
    ];
    for (change, why) in changes {
        let case = Case::new("PORT=1\n");
        let desk = Desk {
            meanwhile: Cell::new(Some(change(&case))),
            ..Desk::default()
        };
        let (code, words) = case.allows(&case.at(NAME), DIGITS, &desk);
        assert_eq!(code, Code::Failed, "{words}");
        assert!(words.contains(why), "{why}: {words}");
        assert_eq!(case.force().adds.files, []);
    }
}

/// A file with as many entries as it may hold takes no other one, and stays as it is.
#[test]
fn a_full_file_takes_no_other_file() {
    let case = Case::new("PORT=1\n");
    let entry = |nth: usize| {
        format!(
            "[[allow_file]]\npath = \"/srv/{nth}/.env\"\nproject = \"{}\"\nat = \"{}\"\nnote = \"n\"\n",
            shop().id,
            said_at()
        )
    };
    let full: String = (0..FILES).map(entry).collect();
    fs::write(case.home.folder().join(FILE), &full).expect("a file");
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Failed, "{words}");
    assert!(
        words.contains("holds as many files as it may, which are 64"),
        "{words}"
    );
    assert_eq!(case.toml(), Some(full));
}

/// A name in which a mark stands behind its letter is refused by its letters, and the refusal says what helps, which it does. A
/// Mac finds the file by the letter as one sign as well, and gives back the name that stands on the disk. On the other systems
/// that is the name of another file, which is not there.
#[test]
fn a_name_with_a_mark_apart_is_refused_with_what_helps() {
    let case = Case::new("PORT=1\n");
    let (apart, as_one) = (case.at(".env.e\u{301}"), case.at(".env.\u{e9}"));
    fs::write(&apart, "PORT=1\n").expect("a file");
    let by_its_letters = |path: &str| {
        let (code, words) = case.allows(path, DIGITS, &Desk::default());
        assert_eq!(code, Code::Failed, "{words}");
        assert!(!words.contains("Type 4827"), "{words}");
        assert_eq!(case.toml(), None);
        let says = [
            "nobody can allow",
            "it holds the letter U+0301",
            "macOS can give back a name so",
            "make the file or the folder anew under a name in which each letter is typed as one sign",
            "or under one without such a letter",
        ];
        says.iter().all(|says| words.contains(says))
    };
    assert!(by_its_letters(&apart));
    assert_eq!(by_its_letters(&as_one), cfg!(target_os = "macos"));

    fs::remove_file(&apart).expect("it goes");
    fs::write(&as_one, "PORT=1\n").expect("a file");
    let (code, words) = case.allows(&as_one, DIGITS, &Desk::default());
    assert_eq!(code, Code::Done, "{words}");
    let [one] = &case.force().adds.files[..] else {
        panic!("one entry");
    };
    assert_eq!(one.path.as_str(), as_one);
}

/// Letters that look like others and blanks are named behind the path, since the person reads it.
#[test]
fn the_question_names_the_letters_that_can_deceive() {
    let path = "/srv/a sh\u{43e}p/x y/.env"
        .parse::<AllowedPath>()
        .expect("a path");
    let lines = question(&path, &shop(), 0, true);
    let text: Vec<String> = lines.iter().map(|line| format!("{line:?}")).collect();
    let text = text.join(" ");
    let named = "whose path holds 2 blanks and letters beyond a to z, U+043E";
    assert!(text.contains(named), "{text}");
    assert!(
        text.contains("It finds none there now, which does not say that there is none."),
        "{text}"
    );
}

/// A word has to name one project of the home, and no more.
#[test]
fn one_project_is_named() {
    use super::super::one_of;
    use hive_api::contract::query::ProjectSet;
    use hive_api::contract::views::ProjectView;
    use hive_core::spine::{self, ProjectFields};
    let view = |sign: u8, path: &str| {
        let project = spine::Project::new(ProjectFields {
            id: ProjectId::new(said_at(), [sign; RANDOM_BYTES]),
            name: "shop".parse().expect("a name"),
            parent: None,
            sealed: false,
        });
        ProjectView {
            project: project.expect("a project"),
            path: path.to_owned(),
        }
    };
    let tree = [
        view(1, "clients/shop"),
        view(2, "own/shop"),
        view(3, "unfiled"),
    ];
    let of = |ids: &[usize]| {
        let mut set = ProjectSet::default();
        set.0.extend(ids.iter().map(|nth| tree[*nth].project.id));
        one_of(Some(&set), &tree)
    };
    let one = of(&[1]).expect("one project");
    assert_eq!(
        (one.id, one.path.as_str()),
        (tree[1].project.id, "own/shop")
    );
    for none in [of(&[]), of(&[0, 1]), one_of(None, &tree)] {
        assert!(
            none.expect_err("no one project")
                .contains("name one project")
        );
    }
    // The sessions of no project are in none.
    let why = of(&[2]).expect_err("the work of no project");
    assert!(why.contains("the sessions that are in no project"), "{why}");
}

/// A home with a daemon that knows the projects `shop` and `blog`, and a checkout of each beside it, with a file of its tests.
struct Wired {
    _all: Home,
    top: PathBuf,
}

impl Wired {
    /// The daemon says that the log has a yes of the person to the entry of the file of `shop` that [`Self::allows`] writes, and
    /// that the inbox has no item.
    fn new() -> Self {
        use crate::cli::look::fake::{id, installation, page, project};
        use crate::cli::sanitize::fake::{a_yes_to, daemon};

        let all = Home::new("allow-file-run").expect("a folder");
        let led = fs::canonicalize(all.folder()).expect("it is there");
        let led = led.to_str().expect("a text").trim_start_matches(r"\\?\");
        let wired = Self {
            _all: all,
            top: PathBuf::from(led),
        };
        for (n, name) in [(1, "shop"), (2, "blog")] {
            let folder = wired.top.join(name);
            for below in [".git", ".hive"] {
                fs::create_dir_all(folder.join(below)).expect("a folder");
            }
            let text = format!("id = \"{}\"\nname = \"{name}\"\n", id::<ProjectId>(n));
            fs::write(folder.join(".hive").join("project.toml"), text).expect("a file");
            fs::write(folder.join(NAME), "PORT=1\n").expect("a file");
        }
        fs::create_dir_all(wired.home()).expect("the home");
        crate::sanitizer::tests::write_the_ids(&wired.home());
        AllowKey::made(&wired.home(), &Drawn).expect("a key");

        let log = a_yes_to(&wired.home(), Entry::from(wired.entry()));
        let mut own = installation("UTC");
        own["api"]["revision"] = 45.into();
        let tree = page(json!([project(1, "shop"), project(2, "blog")]));
        daemon(&wired.home(), move |target| match target {
            "/v1/installation" => (200, own.to_string()),
            "/v1/projects" => (200, tree.to_string()),
            target if target.starts_with("/v1/events") => (200, log.clone()),
            _ => (404, String::new()),
        });
        wired
    }

    /// The home, which is the default one of the person whose folder is around it.
    fn home(&self) -> PathBuf {
        self.top.join("person").join(".hive")
    }

    /// The entry of the file of `shop`.
    fn entry(&self) -> AllowedFile {
        let path = self.top.join("shop").join(NAME);
        AllowedFile {
            path: path.to_str().expect("a text").parse().expect("a path"),
            project: crate::cli::look::fake::id(1),
            at: said_at(),
            note: "by hand".to_owned(),
            line: 1,
        }
    }

    /// Writes that entry, as another program can.
    fn allows(&self) {
        let one = self.entry();
        let path = Value::from(one.path.as_str());
        let text = format!(
            "[[allow_file]]\npath = {path}\nproject = \"{}\"\nat = \"{}\"\nnote = \"by hand\"\n",
            one.project, one.at
        );
        fs::write(self.home().join(FILE), text).expect("the file of the home");
    }

    /// What the whole command says to the person of the folder `person` who allows the file of `folder` for `shop`, and leaves
    /// the question where one comes.
    fn says(&self, folder: &str, person: &str) -> String {
        let file = self.top.join(folder).join(NAME);
        let words = [
            ("<file>", file.to_str().expect("a text")),
            ("--allow-file", ""),
            ("--project", "shop"),
            ("--note", "a test"),
        ];
        let words = words.map(|(name, word)| (name, vec![word.to_owned()]));
        let parsed = Parsed {
            path: vec!["sanitize"],
            values: words.into_iter().collect::<BTreeMap<_, _>>(),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let mut out = Out::new(&mut output, Style::PLAIN);
        let (home, mut input) = (self.home(), &b"\n"[..]);
        let mut call = Call {
            home: &home,
            parsed: &parsed,
            look: None,
            out: &mut out,
            errors: &mut errors,
            input: &mut input,
        };
        let person = Some(self.top.join(person));
        let code = super::super::run_by(&mut call, (&Desk::default(), None), person);
        assert_eq!(code, Code::Failed);
        assert!(output.is_empty());
        unbroken(&String::from_utf8(errors).expect("words"))
    }
}

/// The whole command goes by the home, by the files that say whose a folder is, and by what the daemon and the key say of an
/// entry that stands.
#[test]
fn the_command_asks_the_home_the_files_and_the_daemon() {
    const ANOTHER: &str = "another home than your default one";
    let wired = Wired::new();
    let asked = wired.says("shop", "person");
    assert!(
        asked.contains("to confirm") && !asked.contains(ANOTHER),
        "{asked}"
    );
    let asked = wired.says("shop", "another");
    assert!(
        asked.contains("to confirm") && asked.contains(ANOTHER),
        "{asked}"
    );
    let of_blog = wired.says("blog", "person");
    let why = "lies in a folder of the project `blog`, so no session of `shop` could be given it";
    assert!(
        of_blog.contains(why) && !of_blog.contains("to confirm"),
        "{of_blog}"
    );

    wired.allows();
    let stands = "has an entry for this file and project already, at line 1.";
    let unasked = wired.says("shop", "person");
    let why = format!("{stands} You were not asked about it in the inbox yet.");
    assert!(unasked.contains(&why), "{unasked}");
    // The log has a yes to it, which without the key opens nothing.
    fs::remove_file(wired.home().join("sanitizer.key")).expect("the key goes");
    let keyless = wired.says("shop", "person");
    let why = format!("{stands} No session is given the file now");
    assert!(keyless.contains(&why), "{keyless}");
    assert!(!keyless.contains("that holds"), "{keyless}");
}

/// A key that does not read is no key that can be drawn anew. So nobody is asked for digits that could not help.
#[test]
fn a_key_that_does_not_read_is_said_before_the_question() {
    let case = Case::new("PORT=1\n");
    let key = case.home.folder().join("sanitizer.key");
    HomeFiles.write(&key, b"0123").expect("the key");
    let (code, words) = case.allows(&case.at(NAME), DIGITS, &Desk::default());
    assert_eq!(code, Code::Failed, "{words}");
    let why =
        "nothing was allowed, since the key by which Hive knows what you allow cannot be read";
    assert!(
        words.contains(why) && !words.contains("Type 4827"),
        "{words}"
    );
    assert_eq!(case.toml(), None);
}
