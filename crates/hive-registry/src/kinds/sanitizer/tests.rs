use std::io;
use std::path::{Path, PathBuf};

use hive_core::time::Timestamp;

use super::*;
use crate::file::{FilePath, Files, Item, Memory, Stamp};
use crate::kind::Kinds;
use crate::kinds::project::ProjectKind;
use crate::registry::{Registry, load};

// The evidence of the kind of definition `sanitizer` for the coverage ledger: `a_file_reads` loads the
// file from a home, and the tests after it refuse a wrong one at its line.
// Ledger: definition: sanitizer

fn kinds() -> Kinds {
    Kinds::new().with(ProjectKind).with(SanitizerKind)
}

/// The snapshot of a home that holds `files`.
fn loaded(files: &[(&str, &str)]) -> Snapshot {
    let memory = Memory::new();
    for (path, text) in files {
        memory.write(&Path::new("home").join(path), text.as_bytes());
    }
    load(
        &kinds(),
        &[Root::Home(Path::new("home").to_owned())],
        &memory,
    )
}

/// The line and the code of each problem of the file `text` in the home.
fn said(text: &str) -> Vec<(u32, Code)> {
    let snapshot = loaded(&[(FILE, text)]);
    let problems = snapshot.problems().iter();
    problems.map(|one| (one.line, one.code)).collect()
}

/// What the file `text` in the home adds.
fn added(text: &str) -> InForce {
    in_force(&loaded(&[(FILE, text)]))
}

/// A `[[pattern]]` of the file.
fn pattern(name: &str, form: &str) -> String {
    format!("[[pattern]]\nname = '{name}'\nmatch = '{form}'\n")
}

/// A list of the table `[deny]` with `entries`, each on a line of its own.
fn denies(key: &str, entries: impl IntoIterator<Item = String>) -> String {
    let entries = entries.into_iter().map(|entry| format!("'{entry}',\n"));
    format!("[deny]\n{key} = [\n{}]\n", entries.collect::<String>())
}

#[test]
fn a_file_reads() {
    let snapshot = loaded(&[(
        FILE,
        r#"[[pattern]]
name = "internal-api-token"
match = 'itk_[A-Za-z0-9]{32}'

[[pattern]]
name = "customer-number"
match = 'K-No\. [0-9]{8,10}'

[deny]
read = ["**/customers.csv", "~/notes/*.txt"]
execute = ["kubectl get secret"]
"#,
    )]);
    assert_eq!(snapshot.problems(), &[]);
    let origin = Origin::Root(Root::Home(Path::new("home").to_owned()));
    let path = FilePath::new(FILE).expect("a path");
    let read = snapshot.find::<SanitizerKind>(&origin, &path);
    let read = read.expect("the file loads").definition.clone();
    let pattern =
        |name: &str, form: &str| (name.parse().expect("a name"), form.parse().expect("a form"));
    assert_eq!(
        read,
        SanitizerDefinition {
            patterns: vec![
                pattern("internal-api-token", "itk_[A-Za-z0-9]{32}"),
                pattern("customer-number", r"K-No\. [0-9]{8,10}"),
            ],
            read: vec![
                "**/customers.csv".parse().expect("a path"),
                "~/notes/*.txt".parse().expect("a path"),
            ],
            execute: vec!["kubectl get secret".parse().expect("a command")],
            allowed: vec![],
            files: vec![],
            problems: vec![],
        }
    );
    let force = in_force(&snapshot);
    assert_eq!((force.adds, force.unread), (read, None));
    assert_eq!(said(""), []);
    assert_eq!(added(""), InForce::default());
    assert_eq!(in_force(&loaded(&[])), InForce::default());
}

#[test]
fn an_entry_that_does_not_read_says_why_at_its_line() {
    let is = |name: &str, form: &str| said(&pattern(name, form));
    let form = "itk_[a-z]{32}";
    assert_eq!(is("a-b", form), []);
    assert_eq!(is("a b", form), [(2, Code::WrongValue)]);
    assert_eq!(is("github-token", form), [(2, Code::DuplicateName)]);
    for form in ["itk_.*", "[a-z]{32}", "itk_[a-z]{4}", "itk_[a-z]+", ""] {
        assert_eq!(is("a-b", form), [(3, Code::BadPattern)], "{form}");
    }
    let twice = pattern("a-b", form).repeat(2);
    assert_eq!(said(&twice), [(5, Code::DuplicateName)]);
    let denied =
        "[deny]\nread = [\n'.env',\n'**/*',\n'**/a',\n]\nexecute = ['a',\n'  ',\n'a | b']\n";
    assert_eq!(
        said(denied),
        [
            (3, Code::BadPattern),
            (4, Code::BadPattern),
            (8, Code::WrongValue),
            (9, Code::WrongValue)
        ]
    );
    // Nothing takes away what ships with Hive.
    for text in [
        "[patterns]\nuse = []\n",
        "[doors]\ntyped_prompt = 'pass'\n",
        "off = true\n",
    ] {
        assert_eq!(said(text), [(1, Code::UnknownKey)], "{text}");
    }
    // A form is no secret, and yet no problem repeats one that somebody took for it.
    let secret = "planted-value-that-is-no-form";
    let snapshot = loaded(&[(FILE, &pattern("a-b", &format!("{secret}+")))]);
    let problems = format!("{:?}", snapshot.problems());
    assert!(
        problems.contains("BadPattern") && !problems.contains(secret),
        "{problems}"
    );
}

/// A text is allowed by the name of its pattern, its print, a time and a note. Without one of them it is looked for as
/// before, and the problem of one without a time names the command that writes it.
#[test]
fn a_text_is_allowed_with_its_time_and_a_note() {
    let print = TextPrint([0xa1; 32]);
    let entry = |pattern: &str, print: &str, at: &str, note: &str| {
        format!(
            "[[allow]]\npattern = '{pattern}'\nprint = '{print}'\nat = '{at}'\nnote = '{note}'\n"
        )
    };
    let (is, time) = (print.to_string(), "2026-12-24T22:40:00.000Z");
    let whole = entry("github-token", &is, time, "of a test");
    assert_eq!(said(&whole), []);
    let one = AllowedText {
        pattern: "github-token".parse().expect("a name"),
        print,
        at: time.parse().expect("a time"),
        note: "of a test".to_owned(),
        line: 1,
    };
    assert_eq!(added(&whole).adds.allowed, std::slice::from_ref(&one));
    // The line is that at which the entry stands now.
    let lines: Vec<u32> = (added(&format!("\n{whole}{whole}")).adds.allowed.iter())
        .map(|one| one.line)
        .collect();
    assert_eq!(lines, [2, 7]);
    let undated = whole.replace(&format!("at = '{time}'\n"), "");
    assert_eq!(said(&undated), [(1, Code::MissingKey)]);
    let snapshot = loaded(&[(FILE, &undated)]);
    let problem = &snapshot.problems()[0].message;
    assert!(
        problem.contains("hive sanitize <file> --allow"),
        "{problem}"
    );
    let long = "a".repeat(NOTE + 1);
    for (text, line) in [
        (entry("a b", &is, time, "a"), 2),
        (entry("github-token", "a1", time, "a"), 3),
        (entry("github-token", &is, "today", "a"), 4),
        (entry("github-token", &is, time, " "), 5),
        (entry("github-token", &is, time, &long), 5),
        (undated, 1),
    ] {
        // One that does not hold takes no other away, before it or behind it.
        let behind = u32::try_from(text.lines().count()).expect("a few lines") + 1;
        for (text, line, stands) in [
            (format!("{text}{whole}"), line, behind),
            (format!("{whole}{text}"), line + 5, 1),
        ] {
            let one = AllowedText {
                line: stands,
                ..one.clone()
            };
            let read = added(&text);
            assert_eq!(
                (read.adds.allowed, read.unread),
                (vec![one], None),
                "{text}"
            );
            let at = read
                .adds
                .problems
                .iter()
                .map(|one| one.line)
                .collect::<Vec<_>>();
            assert_eq!(at, [line], "{text}");
        }
    }
    let many = added(&whole.repeat(ALLOWED + 1)).adds;
    assert_eq!((many.allowed.len(), many.problems.len()), (ALLOWED, 1));
}

/// A file is allowed by its whole path, the id of a project, a time and a note. Without one of them, and with a path of
/// which no file can be allowed, it stays kept from a session.
#[test]
fn a_file_is_allowed_with_its_project_its_time_and_a_note() {
    let entry = |path: &str, project: &str, at: &str, note: &str| {
        format!(
            "[[allow_file]]\npath = '{path}'\nproject = '{project}'\nat = '{at}'\nnote = '{note}'\n"
        )
    };
    let id = "019af463-8f9b-7001-8203-040506070809";
    let (path, time) = ("/srv/shop/.env.test", "2026-12-24T22:40:00.000Z");
    let whole = entry(path, id, time, "of the tests");
    assert_eq!(said(&whole), []);
    let one = AllowedFile {
        path: path.parse().expect("a path"),
        project: id.parse().expect("an id"),
        at: time.parse().expect("a time"),
        note: "of the tests".to_owned(),
        line: 1,
    };
    let read = added(&whole).adds;
    assert_eq!(read.files, std::slice::from_ref(&one));
    // It allows a file and no text.
    assert_eq!(read.allowed, []);
    let windows = entry("C:\\work\\shop\\.env.test", id, time, "a");
    assert_eq!(said(&windows), []);
    let without = |line: String| whole.replace(&format!("{line}\n"), "");
    let undated = without(format!("at = '{time}'"));
    let nowhere = without(format!("path = '{path}'"));
    let anywhere = without(format!("project = '{id}'"));
    let unsaid = without("note = 'of the tests'".to_owned());
    let long = "a".repeat(NOTE + 1);
    for (text, line, code) in [
        (entry(".env.test", id, time, "a"), 2, Code::WrongValue),
        (
            entry("/srv/shop/.env.*", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry("/srv/shop/../.env", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry("/srv/shop/README.md", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry("/home/ada/.ssh/id_rsa", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (entry(path, "shop", time, "a"), 3, Code::WrongValue),
        (entry(path, "", time, "a"), 3, Code::WrongValue),
        (entry(path, "*", time, "a"), 3, Code::WrongValue),
        // Nothing is taken off a text, and none is brought into another form.
        (
            entry(" /srv/shop/.env.test", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry("/srv/shop/.env.test ", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry("C:/work/shop/.env.test", id, time, "a"),
            2,
            Code::WrongValue,
        ),
        (
            entry(path, &format!(" {id}"), time, "a"),
            3,
            Code::WrongValue,
        ),
        (
            entry(path, &format!("{id} "), time, "a"),
            3,
            Code::WrongValue,
        ),
        (
            entry(path, &id.to_uppercase(), time, "a"),
            3,
            Code::WrongValue,
        ),
        (entry(path, id, "today", "a"), 4, Code::WrongValue),
        (entry(path, id, time, " "), 5, Code::WrongValue),
        (entry(path, id, time, &long), 5, Code::WrongValue),
        (undated, 1, Code::MissingKey),
        (nowhere, 1, Code::MissingKey),
        (anywhere.clone(), 1, Code::MissingKey),
        (unsaid, 1, Code::MissingKey),
    ] {
        assert_eq!(said(&text), [(line, code)], "{text}");
        assert_eq!(added(&text).adds.files, [], "{text}");
        // One that does not hold takes no other away.
        let behind = u32::try_from(text.lines().count()).expect("a few lines") + 1;
        let stands = AllowedFile {
            line: behind,
            ..one.clone()
        };
        assert_eq!(added(&format!("{text}{whole}")).adds.files, [stands]);
    }
    // Who has no project, or a name in its place, reads where its id stands.
    for text in [anywhere, entry(path, "shop", time, "a")] {
        let problems = added(&text).adds.problems;
        let why = &problems[0].message;
        assert!(
            why.contains("`id` that stands in `.hive/project.toml`"),
            "{why}"
        );
    }
    // An entry with a key that says more is of a file that nobody reads.
    let more = added(&format!("{whole}folder = true\n"));
    assert_eq!(more.adds.files, []);
    assert!(more.unread.is_some());
    let many = added(&whole.repeat(FILES + 1)).adds;
    assert_eq!((many.files.len(), many.problems.len()), (FILES, 1));
}

/// One bad entry takes none of the others away.
#[test]
fn each_entry_that_reads_holds_beside_one_that_does_not() {
    let text = [
        pattern("first", "itk_[a-z]{32}"),
        pattern("second", "itk_[a-z]+"),
        pattern("github-token", "itk_[a-z]{33}"),
        pattern("last", "itk_[a-z]{34}"),
        denies("read", ["**/a.csv", ".env", "**/b.csv"].map(Into::into)),
        "execute = ['pass show', 'a; b', 'vault']\n".into(),
    ]
    .concat();
    let force = added(&text);
    assert_eq!(force.unread, None, "the file reads");
    let names = force.adds.patterns.iter().map(|(name, _)| name.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["first", "last"]);
    let read = force.adds.read.iter().map(DeniedPath::as_str);
    assert_eq!(read.collect::<Vec<_>>(), ["**/a.csv", "**/b.csv"]);
    let execute = ["pass show", "vault"].map(|one| one.parse().expect("a command"));
    assert_eq!(force.adds.execute, execute);
    let lines: Vec<u32> = force.adds.problems.iter().map(|one| one.line).collect();
    assert_eq!(lines, [6, 8, 16, 19]);
    // Each of them is a problem of the check, and of a check of the file alone.
    assert_eq!(loaded(&[(FILE, &text)]).problems(), force.adds.problems);
}

/// What a file costs has an end, and an entry past it says so.
#[test]
fn a_file_that_costs_too_much_holds_up_to_its_bound() {
    let form = |nth: usize| format!("itk{nth:02}_[a-z]{{32}}");
    let patterns = |many: usize| {
        let patterns = (0..many).map(|nth| pattern(&format!("a{nth}"), &form(nth)));
        added(&patterns.collect::<String>())
    };
    assert_eq!(patterns(PATTERNS).adds.problems, []);
    let past = patterns(PATTERNS + 2).adds;
    assert_eq!(past.patterns.len(), PATTERNS);
    let lines = past.problems.iter().map(|one| one.line);
    assert_eq!(lines.collect::<Vec<_>>(), [193, 196]);
    let why = &past.problems[0].message;
    assert!(why.contains("64 patterns at the most"), "{why}");

    let paths = |many: usize| {
        let paths = (0..many).map(|nth| format!("**/a{nth}.csv"));
        added(&denies("read", paths)).adds
    };
    assert_eq!(paths(PATHS).problems, []);
    assert_eq!(
        (
            paths(PATHS + 1).read.len(),
            paths(PATHS + 1).problems[0].line
        ),
        (PATHS, 67)
    );
    let commands = |many: usize| {
        let commands = (0..many).map(|nth| format!("tool{nth} show"));
        added(&denies("execute", commands)).adds
    };
    assert_eq!(commands(COMMANDS).problems, []);
    let past = commands(COMMANDS + 1);
    assert_eq!((past.execute.len(), past.problems[0].line), (COMMANDS, 67));

    // What the entries take together is bounded as well, and one that takes little holds behind it.
    let wide = |nth: usize| {
        pattern(
            &format!("a{nth}"),
            &format!("ab{nth}[a-z]{{1,100}}[0-9]{{12}}"),
        )
    };
    let text: String = (0..9).map(wide).collect();
    let little = pattern("little", "itk_[a-z]{32}");
    let force = added(&(text + &little));
    let taken: usize = force
        .adds
        .patterns
        .iter()
        .map(|(_, form)| form.cost())
        .sum();
    assert!(taken <= COST, "{taken}");
    assert!(!force.adds.problems.is_empty() && force.adds.problems.len() < 9);
    let last = force.adds.patterns.last().map(|(name, _)| name.as_str());
    assert_eq!(last, Some("little"));
    let why = &force.adds.problems[0].message;
    assert!(why.contains("would take too long"), "{why}");
    let deep = (0..PATHS).map(|nth| format!("**/{}a{nth}", "a*/".repeat(8)));
    let deep = added(&denies("read", deep)).adds;
    let names: usize = deep.read.iter().map(DeniedPath::steps).sum();
    assert!(names <= NAMES && !deep.problems.is_empty(), "{names}");
}

/// However many entries of a file do not hold, few problems are made of them, and the last says how many there are. Of
/// a list that is longer than any person writes the first entries alone are read.
#[test]
fn a_file_of_many_wrong_entries_gives_few_problems() {
    let wrong = |many: usize| (0..many).map(|nth| pattern(&format!("a{nth}"), "itk"));
    let good = pattern("good", "itk_[a-z]{32}");
    let force = added(&(wrong(100).collect::<String>() + &good));
    assert_eq!(force.adds.patterns.len(), 1);
    assert_eq!(force.adds.problems.len(), SAID + 1);
    let last = &force.adds.problems[SAID].message;
    assert!(last.contains("36 more problems"), "{last}");
    assert_eq!((force.unread, added(&good).adds.problems.len()), (None, 0));

    let force = added(&(wrong(READ).collect::<String>() + &good));
    assert_eq!(force.adds.patterns, []);
    let first = &force.adds.problems[0];
    assert_eq!(first.line as usize, 3 * READ + 1, "{first:?}");
    assert!(first.message.contains("the first 512"), "{first:?}");
    let last = &force.adds.problems[SAID].message;
    assert!(last.contains("449 more problems"), "{last}");
}

/// A file that does not read says so, also where it read before, and what it added then stays.
#[test]
fn a_file_that_does_not_read_at_all_is_no_empty_one() {
    for (text, line) in [
        ("[deny]\nread = [\n", 2),
        ("off = true\n", 1),
        ("\n[deny]\nwrite = ['**/a']\n", 3),
        ("[deny]\nread = 'a'\n", 2),
    ] {
        let force = added(text);
        assert_eq!(force.adds, SanitizerDefinition::default(), "{text}");
        assert_eq!(force.unread, Some(line), "{text}");
    }
    let memory = Memory::new();
    let file = Path::new("home").join(FILE);
    let good = pattern("first", "itk_[a-z]{32}") + &pattern("second", "itk_[a-z]+");
    memory.write(&file, good.as_bytes());
    let at = |at| Timestamp::from_unix_millis(at).expect("a time");
    let mut registry = Registry::new(kinds(), Path::new("home"));
    let read = in_force(&registry.load(&memory, at(1_000)));
    assert_eq!((read.unread, read.adds.patterns.len()), (None, 1));
    memory.write(&file, b"[[pattern]]\nname = 'first\n");
    registry.scan(&memory, at(5_000)).expect("a change");
    let unread = in_force(&registry.current());
    assert_eq!((unread.unread, &unread.adds), (Some(2), &read.adds));
    memory.write(&file, good.as_bytes());
    registry.scan(&memory, at(9_000)).expect("a change");
    assert_eq!(in_force(&registry.current()), read);
}

/// A home that does not list.
struct Unlisted(Memory);

impl Files for Unlisted {
    fn items(&self, folder: &Path) -> io::Result<Vec<Item>> {
        if folder == Path::new("home") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.items(folder)
    }

    fn stamp(&self, file: &Path) -> io::Result<Option<Stamp>> {
        self.0.stamp(file)
    }

    fn read(&self, file: &Path) -> io::Result<Vec<u8>> {
        self.0.read(file)
    }

    fn canonical(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonical(path)
    }
}

/// Nobody knows whether a home that does not list holds the file, so it is as one that does not read.
#[test]
fn a_home_that_does_not_list_can_hold_the_file() {
    let files = Unlisted(Memory::new());
    let home = [Root::Home(Path::new("home").to_owned())];
    let force = in_force(&load(&kinds(), &home, &files));
    assert_eq!(force.adds, SanitizerDefinition::default());
    assert!(force.unread.is_some());
}

/// Hive takes the file of the home alone, and says so of one in a project.
#[test]
fn a_file_of_a_project_adds_nothing_and_is_said() {
    let id = "019af463-8f9b-7001-8203-040506070809";
    let project = format!("id = '{id}'\nname = 'acme'\n");
    let of_it = format!(
        "{}\n[[allow_file]]\npath = '/srv/acme/.env.test'\nproject = '{id}'\nat = '2026-12-24T22:40:00.000Z'\nnote = 'a'\n",
        pattern("of-acme", "atk_[a-z]{32}")
    );
    let snapshot = loaded(&[
        (FILE, &pattern("everywhere", "itk_[a-z]{32}")),
        ("projects/acme/project.toml", &project),
        ("projects/acme/sanitizer.toml", &of_it),
    ]);
    let said: Vec<_> = snapshot.problems().iter().collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].code, Code::NotBuilt);
    let why = &said[0].message;
    assert!(why.contains("no such file of a project yet"), "{why}");
    let force = in_force(&snapshot);
    let names = force.adds.patterns.iter().map(|(name, _)| name.as_str());
    assert_eq!(names.collect::<Vec<_>>(), ["everywhere"]);
    assert_eq!(force.adds.files, []);
    assert_eq!(force.unread, None);
}
