//! The interface for a later kind (step 7, layer `integration`), through a stand-in kind of the
//! test's own.
//!
//! A kind added with `Kinds::with` is found by its patterns, read in its format, versioned, made
//! and checked across files like a kind of B11. A file of a kind that is listed with
//! `Kinds::later` is a `not_built` warning and is not read, and a personal one inside a repository
//! is a `personal_file` error. Every later kind of `kinds::every` names a block and at least one
//! pattern, and no two kinds share a pattern of one scope.
//!
//! Each code that a check of the kinds of B11 gained after their review is tested here too, with
//! every kind and the files that it looks across.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hive_registry::file::{FilePath, Memory, Root, Scope};
use hive_registry::format::Format;
use hive_registry::kind::{FileOf, Kind, Kinds, Layout, Pattern, Shipped};
use hive_registry::kinds::{every, inbox};
use hive_registry::problem::{Code, Problem, Severity};
use hive_registry::registry::{Origin, Snapshot, load};
use hive_registry::version::version_of;
use schemars::JsonSchema;
use serde::Deserialize;

/// A stand-in for the kind of a later block: a checklist, `checklists/*.yaml` in both scopes,
/// whose items are each written once, and whose name is unique across files.
struct ChecklistKind;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ChecklistFields {
    name: String,
    items: Vec<String>,
}

#[derive(Clone, PartialEq, Debug)]
struct Checklist {
    name: String,
    items: Vec<String>,
}

const CHECKLIST_PATTERNS: &[Pattern] = &[
    Pattern {
        scope: Scope::Installation,
        glob: "checklists/*.yaml",
    },
    Pattern {
        scope: Scope::Project,
        glob: "checklists/*.yaml",
    },
];

impl Kind for ChecklistKind {
    type Fields = ChecklistFields;
    type Definition = Checklist;
    const NAME: &'static str = "checklist";

    fn layout(&self) -> Layout {
        Layout {
            format: Format::Yaml,
            patterns: CHECKLIST_PATTERNS,
        }
    }

    fn make(&self, fields: ChecklistFields, file: &FileOf<'_>) -> Result<Checklist, Vec<Problem>> {
        let problems: Vec<Problem> = fields
            .items
            .iter()
            .enumerate()
            .filter(|(index, item)| fields.items[..*index].contains(item))
            .map(|(index, _)| {
                file.problem(
                    &format!("items[{index}]"),
                    Code::DuplicateName,
                    "each item of `items` is written once",
                )
            })
            .collect();
        if problems.is_empty() {
            Ok(Checklist {
                name: fields.name,
                items: fields.items,
            })
        } else {
            Err(problems)
        }
    }

    fn shipped(&self) -> &'static [Shipped] {
        &[Shipped {
            path: "checklists/release.yaml",
            text: "name: release\nitems: [tag, notes]\n",
        }]
    }

    fn check(&self, snapshot: &Snapshot, problems: &mut Vec<Problem>) {
        let all = snapshot.all::<Self>();
        for (index, later) in all.iter().enumerate() {
            let first = all[..index]
                .iter()
                .find(|earlier| earlier.definition.name == later.definition.name);
            if first.is_some() {
                problems.push(snapshot.problem(
                    &later.origin,
                    &later.path,
                    "name",
                    Code::DuplicateName,
                    "`name` is unique across the checklists",
                ));
            }
        }
    }
}

/// Writes files below a folder, by paths of `/`.
fn write_all(memory: &Memory, folder: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let file = path
            .split('/')
            .fold(folder.to_owned(), |file, name| file.join(name));
        memory.write(&file, text.as_bytes());
    }
}

/// How many files a snapshot of `kinds::every` holds with no root: the files that ship with Hive,
/// which every such snapshot reads before the files of its roots.
fn shipped_files() -> usize {
    load(&every(), &[], &Memory::new()).files()
}

/// The problems of a snapshot as the end of their file, their line, their code and their weight.
fn said(snapshot: &Snapshot) -> Vec<(String, u32, Code, Severity)> {
    snapshot
        .problems()
        .iter()
        .map(|problem| {
            let file = problem.file.replace('\\', "/");
            let tail: Vec<&str> = file.rsplit('/').take(2).collect();
            (
                format!("{}/{}", tail.get(1).unwrap_or(&""), tail[0]),
                problem.line,
                problem.code,
                problem.severity,
            )
        })
        .collect()
}

/// A path below a root.
fn path(text: &str) -> FilePath {
    FilePath::new(text).unwrap_or_else(|| panic!("{text:?} is a path below a root"))
}

#[test]
fn a_kind_added_through_the_interface_loads_like_ours() {
    let memory = Memory::new();
    let home = PathBuf::from("home");
    let repository = Path::new("work").join("app");
    let ours = "name: ours\nitems:\n  - build\n  - test\n";
    write_all(
        &memory,
        &home,
        &[
            ("checklists/ours.yaml", ours),
            (
                "checklists/twice.yaml",
                "name: twice\nitems:\n  - a\n  - b\n  - a\n",
            ),
        ],
    );
    write_all(
        &memory,
        &repository,
        &[
            (".hive/project.toml", "id = \"x\"\n"),
            (
                ".hive/checklists/release.yaml",
                "name: release\nitems: [deploy]\n",
            ),
            (".hive/checklists/broken.yaml", "name: broken\nitems: [a\n"),
        ],
    );
    let kinds = Kinds::new().with(ChecklistKind);
    let snapshot = load(
        &kinds,
        &[
            Root::Home(home.clone()),
            Root::Repository(repository.clone()),
        ],
        &memory,
    );

    // Found by its patterns in both scopes, shipped first, in the order of a snapshot.
    let names: Vec<(&Origin, &str)> = snapshot
        .all::<ChecklistKind>()
        .iter()
        .map(|loaded| (&loaded.origin, loaded.definition.name.as_str()))
        .collect();
    let home_origin = Origin::Root(Root::Home(home));
    let repository_origin = Origin::Root(Root::Repository(repository));
    assert_eq!(
        names,
        [
            (&Origin::Shipped, "release"),
            (&home_origin, "ours"),
            (&repository_origin, "release"),
        ]
    );
    // Versioned by its text, and found by its file.
    let found = snapshot.find::<ChecklistKind>(&home_origin, &path("checklists/ours.yaml"));
    assert_eq!(
        found.map(|loaded| (&loaded.version, loaded.definition.items.len())),
        Some((&version_of(ours), 2))
    );
    // Its checks of one file and across files name their lines, and the reader's problem its own.
    assert_eq!(
        said(&snapshot),
        [
            (
                "checklists/twice.yaml".to_owned(),
                5,
                Code::DuplicateName,
                Severity::Error
            ),
            (
                "checklists/broken.yaml".to_owned(),
                2,
                Code::Syntax,
                Severity::Error
            ),
            (
                ".hive/project.toml".to_owned(),
                1,
                Code::UnknownFile,
                Severity::Warning
            ),
            (
                "checklists/release.yaml".to_owned(),
                1,
                Code::DuplicateName,
                Severity::Error
            ),
        ]
    );
    assert_eq!(snapshot.files(), 5);
    assert_eq!(kinds.names(), ["checklist"]);
}

#[test]
fn a_file_of_a_later_kind_is_not_built_yet() {
    // The files are made from the list of the later kinds, so that a block that builds its kind
    // changes its own line of the list and nothing here.
    let kinds = every();
    let memory = Memory::new();
    let home = PathBuf::from("home");
    let mut wanted = Vec::new();
    for later in kinds.later_kinds() {
        for pattern in later.patterns {
            if pattern.scope == Scope::Installation {
                let file = pattern.glob.replace('*', "one");
                write_all(
                    &memory,
                    &home,
                    &[(file.as_str(), "a file that is not read")],
                );
                wanted.push((file, later));
            }
        }
    }
    let snapshot = load(&kinds, &[Root::Home(home)], &memory);
    assert_eq!(snapshot.problems().len(), wanted.len());
    // No file of a later kind is read: the snapshot holds the shipped files alone.
    assert_eq!(snapshot.files(), shipped_files());
    for (file, later) in wanted {
        let name = file.rsplit('/').next().unwrap_or_default();
        let problem = snapshot
            .problems()
            .iter()
            .find(|problem| problem.file.ends_with(name) && problem.message.contains(later.kind))
            .unwrap_or_else(|| panic!("{file}: nothing is said of it"));
        assert_eq!(
            (problem.code, problem.severity),
            (Code::NotBuilt, Severity::Warning),
            "{file}"
        );
        // The warning names the block that builds the kind.
        assert!(
            problem.message.contains(later.block),
            "{file}: {}",
            problem.message
        );
    }
}

#[test]
fn account_and_landscape_files_are_refused_in_a_repository() {
    let memory = Memory::new();
    let home = PathBuf::from("home");
    let repository = PathBuf::from("app");
    let personal = [("accounts.toml", "[x]\n"), ("landscapes/lab.toml", "[x]\n")];
    write_all(&memory, &home, &personal);
    write_all(&memory, &repository.join(".hive"), &personal);
    let kinds = every();
    let landscape_is_later = kinds
        .later_kinds()
        .iter()
        .any(|later| later.kind == "landscape");
    let snapshot = load(
        &kinds,
        &[Root::Home(home), Root::Repository(repository)],
        &memory,
    );
    // The home's landscape waits for its block, or its text gives no definition once the kind is
    // built. What is said of it then is the matter of that kind.
    let (landscape, others): (Vec<_>, Vec<_>) =
        said(&snapshot).into_iter().partition(|(file, _, code, _)| {
            file == "landscapes/lab.toml" && *code != Code::PersonalFile
        });
    assert!(!landscape.is_empty());
    if landscape_is_later {
        assert_eq!(
            landscape,
            [(
                "landscapes/lab.toml".to_owned(),
                1,
                Code::NotBuilt,
                Severity::Warning
            )]
        );
    }
    assert_eq!(
        others,
        [
            (
                "home/accounts.toml".to_owned(),
                1,
                Code::UnknownKey,
                Severity::Error
            ),
            (
                ".hive/accounts.toml".to_owned(),
                1,
                Code::PersonalFile,
                Severity::Error
            ),
            (
                "landscapes/lab.toml".to_owned(),
                1,
                Code::PersonalFile,
                Severity::Error
            ),
        ]
    );
    // No personal file of the repository is read. The snapshot holds the shipped files and those of
    // the home whose kind is built: the accounts, and the landscape once its block built it.
    assert_eq!(
        snapshot.files(),
        shipped_files() + if landscape_is_later { 1 } else { 2 }
    );
}

#[test]
fn no_two_kinds_share_a_pattern() {
    let kinds = every();
    let mut seen: BTreeMap<(Scope, String), &str> = BTreeMap::new();
    for (kind, pattern) in kinds.patterns() {
        // Names are compared as written, and NTFS and APFS compare them without case: two patterns
        // that differ in case alone would name one file there.
        let key = (pattern.scope, pattern.glob.to_lowercase());
        if let Some(other) = seen.insert(key, kind) {
            panic!(
                "the kinds {other} and {kind} share the pattern {} of one scope in kinds::every of crates/hive-registry/src/kinds/mod.rs",
                pattern.glob
            );
        }
        assert_eq!(
            pattern.glob,
            pattern.glob.to_lowercase(),
            "{kind}: a pattern is lowercase"
        );
        assert!(
            Format::of_path(pattern.glob).is_some(),
            "{kind}: the pattern {} ends in the ending of a format",
            pattern.glob
        );
    }
    let mut names: Vec<&str> = kinds.names();
    for later in kinds.later_kinds() {
        names.push(later.kind);
        assert!(
            later.block.len() == 3
                && later.block.starts_with('B')
                && later.block[1..].bytes().all(|digit| digit.is_ascii_digit()),
            "{}: names a block as Bnn",
            later.kind
        );
        assert!(
            !later.patterns.is_empty(),
            "{}: names a pattern",
            later.kind
        );
    }
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count, "two kinds share a name: {names:?}");
}

/// The crates of Hive that a manifest names, by the table that names them.
fn crates_of_hive(manifest: &str) -> BTreeMap<&str, Vec<&str>> {
    let mut table = "";
    let mut named: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            table = line;
        } else if line.starts_with("hive") {
            let name = line.split(['=', '.', ' ']).next().unwrap_or_default();
            named.entry(table).or_default().push(name);
        }
    }
    named
}

#[test]
fn the_registry_builds_on_the_core_and_the_rules_alone() {
    // The code layout of docs/architecture.md: the registry is below the router and the
    // orchestrator. Its manifest names `hive-core` among the crates of Hive, may name `hive-rules` for
    // the forms that the sanitizer searches by, and names the test kit as a dev-dependency.
    let named = crates_of_hive(include_str!("../Cargo.toml"));
    let builds_on = named.get("[dependencies]").map(Vec::as_slice);
    assert!(
        matches!(builds_on, Some(["hive-core"] | ["hive-core", "hive-rules"])),
        "{builds_on:?}"
    );
    assert_eq!(
        named.get("[dev-dependencies]").map(Vec::as_slice),
        Some(&["hive-core", "hive-testkit"][..])
    );
    assert_eq!(
        named.keys().copied().collect::<Vec<_>>(),
        ["[dependencies]", "[dev-dependencies]"],
        "a crate of Hive is named under another table of the manifest"
    );
    // The crate of the rules names the core alone, so nothing above the registry comes in with it.
    let rules = crates_of_hive(include_str!("../../hive-rules/Cargo.toml"));
    assert_eq!(
        rules.into_iter().collect::<Vec<_>>(),
        [
            ("[dependencies]", vec!["hive-core"]),
            ("[dev-dependencies]", vec!["hive-core"])
        ]
    );
}

// The codes of the checks of the kinds of B11 that came after its review.

/// A snapshot of every kind of files below the folder of the test: the home `home`, and a
/// repository for each name given.
fn every_of(files: &[(&str, &str)], repositories: &[&str]) -> Snapshot {
    let memory = Memory::new();
    write_all(&memory, Path::new(""), files);
    let mut roots = vec![Root::Home(PathBuf::from("home"))];
    roots.extend(
        repositories
            .iter()
            .map(|checkout| Root::Repository(PathBuf::from(checkout))),
    );
    load(&every(), &roots, &memory)
}

/// The file, the line, the column and the code of each problem, the file with `/`.
fn placed(snapshot: &Snapshot) -> Vec<(String, u32, u32, Code)> {
    let mut placed: Vec<(String, u32, u32, Code)> = snapshot
        .problems()
        .iter()
        .map(|problem| {
            (
                problem.file.replace('\\', "/"),
                problem.line,
                problem.column,
                problem.code,
            )
        })
        .collect();
    placed.sort();
    placed
}

/// The ids of the projects of the tests.
const A: &str = "019af463-8f9b-7001-8203-040506070809";
const B: &str = "019af463-8f9b-7002-8203-040506070809";
const C: &str = "019af463-8f9b-7003-8203-040506070809";

/// An error about a limit that does not count keeps nothing from being read: the standing rules of the
/// installation go on answering in its project.
#[test]
fn a_project_file_with_a_wider_limit_counts_as_read() {
    let rule = "[[rule]]\nname = \"reads\"\nyes = { classes = [\"read\"] }\n";
    let top =
        format!("id = \"{A}\"\n[limits]\nbudget_per_run_usd = 40\nhandles = [\"vault:own/a\"]\n");
    let with = |limits: &str| {
        let shop = format!("id = \"{B}\"\nname = \"shop\"\nparent = \"top\"\n[limits]\n{limits}\n");
        every_of(
            &[
                ("home/projects/top/project.toml", &top),
                ("shop/.hive/project.toml", &shop),
                ("home/inbox.toml", rule),
            ],
            &["shop"],
        )
    };
    let of = |cap: &str| with(&format!("budget_per_run_usd = {cap}"));
    for (cap, code) in [("40", None), ("41", Some(Code::WiderLimit))] {
        let snapshot = of(cap);
        let mut said = placed(&snapshot);
        said.retain(|(file, ..)| file != "home/inbox.toml");
        let file = "shop/.hive/project.toml".to_owned();
        let wider: Vec<_> = code.map(|code| (file, 5, 1, code)).into_iter().collect();
        assert_eq!(said, wider);
        assert_eq!(inbox::unread(&snapshot), [], "{cap}");
        assert_eq!(inbox::in_force(&snapshot).len(), 1, "{cap}");
    }
    // Nor does the problem that stands for those past the first hundred of a file.
    let handles: Vec<String> = (0..300).map(|n| format!("\"vault:other/n{n}\"")).collect();
    let many = with(&format!("handles = [{}]", handles.join(", ")));
    let wider = many.problems().iter();
    let wider: Vec<_> = wider.filter(|one| one.code == Code::WiderLimit).collect();
    let (rest, said) = wider.split_last().expect("a problem for the rest");
    assert_eq!(said.len(), 100);
    for one in said {
        assert!(one.message.contains("add the entry to that list"), "{one}");
    }
    assert!(rest.message.contains("has 300 problems"), "{rest}");
    assert_eq!(inbox::unread(&many), []);
    assert_eq!(inbox::in_force(&many).len(), 1);
    // The premise: a file that does not load is named there.
    let broken = of("\"many\"");
    assert_eq!(inbox::unread(&broken).len(), 1);
}

#[test]
fn a_tier_without_a_dial_on_the_harness_it_runs_on_is_no_dial() {
    let router = "[[rule]]\nname = \"a\"\nmatch = { kind = \"x\" }\ntier = \"deep\"\nharness = \"nowhere\"\n\n\
                  [[rule]]\nname = \"b\"\nmatch = { role = \"reviewer\" }\ntier = \"standard\"\nharness = \"omp\"\nladder = [\"deep\", \"max\"]\n\n\
                  [default]\nharness = \"nowhere-else\"\n\n\
                  [tiers.omp]\nstandard = { model = \"m-1\" }\nmax = { model = \"m-2\" }\n";
    let snapshot = every_of(&[("home/router.toml", router)], &[]);
    let file = "home/router.toml".to_owned();
    assert_eq!(
        placed(&snapshot),
        [
            (file.clone(), 4, 1, Code::NoDial),
            (file.clone(), 12, 11, Code::NoDial),
            (file, 15, 1, Code::NoDial),
        ]
    );
    for problem in snapshot.problems() {
        assert_eq!(problem.severity, Severity::Error);
        for word in ["nowhere", "omp", "deep", "standard"] {
            assert!(!problem.message.contains(word), "{problem}");
        }
    }
    // A rule that names no harness, where no file names a default harness, is not judged.
    let snapshot = every_of(
        &[(
            "home/router.toml",
            "[[rule]]\nname = \"a\"\ntier = \"deep\"\n[tiers.omp]\nmax = { model = \"m-2\" }\n",
        )],
        &[],
    );
    assert_eq!(placed(&snapshot), []);
    // The default harness of the file itself comes before the installation's.
    let project = format!("id = \"{A}\"\nname = \"shop\"\n");
    let files = [
        ("home/router.toml", "[default]\nharness = \"claude-code\"\n"),
        ("shop/.hive/project.toml", project.as_str()),
        (
            "shop/.hive/router.toml",
            "[[rule]]\nname = \"a\"\ntier = \"fast\"\n[default]\nharness = \"omp\"\n[tiers.omp]\nstandard = { model = \"m-1\" }\n",
        ),
    ];
    assert_eq!(
        placed(&every_of(&files, &["shop"])),
        [("shop/.hive/router.toml".to_owned(), 3, 1, Code::NoDial)]
    );
}

#[test]
fn the_dials_of_the_projects_above_count_and_of_each_of_their_checkouts() {
    let lib = format!("id = \"{B}\"\nname = \"lib\"\nparent = \"clients\"\n");
    let app = format!("id = \"{C}\"\nname = \"app\"\nparent = \"clients/lib\"\n");
    let clients = format!("id = \"{A}\"\n");
    let files = |lib_wt_default: &str| {
        vec![
            ("home/projects/clients/project.toml", clients.clone()),
            (
                "home/projects/clients/router.toml",
                "[tiers.omp]\ndeep = { model = \"m-1\" }\nstandard = { model = \"m-1\" }\n"
                    .to_owned(),
            ),
            ("lib/.hive/project.toml", lib.clone()),
            ("lib/.hive/router.toml", "[default]\nharness = \"omp\"\n".to_owned()),
            ("lib-wt/.hive/project.toml", lib.clone()),
            (
                "lib-wt/.hive/router.toml",
                format!("{lib_wt_default}[tiers.omp]\nmax = {{ model = \"m-2\" }}\n"),
            ),
            ("app/.hive/project.toml", app.clone()),
            (
                "app/.hive/router.toml",
                "[[rule]]\nname = \"a\"\nmatch = { role = \"a\" }\ntier = \"deep\"\n\n\
                 [[rule]]\nname = \"b\"\nmatch = { role = \"b\" }\ntier = \"max\"\nharness = \"omp\"\n\n\
                 [[rule]]\nname = \"c\"\nmatch = { role = \"c\" }\ntier = \"fast\"\n"
                    .to_owned(),
            ),
        ]
    };
    let load_with = |lib_wt_default: &str| {
        let written = files(lib_wt_default);
        let borrowed: Vec<(&str, &str)> = written
            .iter()
            .map(|(path, text)| (*path, text.as_str()))
            .collect();
        every_of(&borrowed, &["app", "lib", "lib-wt"])
    };
    // Where both checkouts of the project above name `omp`, the rule of `deep` takes its harness
    // from there and its dial from the project above that, the rule of `max` its dial from the
    // other checkout of the project above, and no file gives `fast` on that harness.
    let both = "[default]\nharness = \"omp\"\n";
    assert_eq!(
        placed(&load_with(both)),
        [("app/.hive/router.toml".to_owned(), 15, 1, Code::NoDial)]
    );
    // Where one checkout of the project above names no default harness, a rule that names none is
    // not judged: under that checkout a level below decides.
    assert_eq!(placed(&load_with("")), []);
    // Where the checkouts of the project above name two default harnesses, a rule that names none
    // is not judged.
    assert_eq!(
        placed(&load_with("[default]\nharness = \"claude-code\"\n")),
        []
    );
    // A file whose project is left out of the tree is not judged.
    let lost = format!("id = \"{A}\"\nname = \"lost\"\nparent = \"nowhere\"\n");
    let snapshot = every_of(
        &[
            ("lost/.hive/project.toml", lost.as_str()),
            (
                "lost/.hive/router.toml",
                "[[rule]]\nname = \"a\"\ntier = \"deep\"\nharness = \"nowhere\"\n",
            ),
        ],
        &["lost"],
    );
    assert_eq!(
        placed(&snapshot),
        [(
            "lost/.hive/project.toml".to_owned(),
            3,
            1,
            Code::UnknownParent
        )]
    );
}

/// A child under a project with two checkouts, of which one names a default and the other names
/// none, or has no router file: the check judges nothing that one checkout would not give.
#[test]
fn a_default_that_one_checkout_above_names_and_another_does_not_is_not_taken() {
    let p = format!("id = \"{A}\"\nname = \"p\"\n");
    let c = format!("id = \"{B}\"\nname = \"c\"\nparent = \"p\"\n");
    let load_with = |p1: &str, p2: Option<&str>, child: &str| {
        let mut files = vec![
            ("home/router.toml", "[default]\nharness = \"claude-code\"\n"),
            ("p1/.hive/project.toml", p.as_str()),
            ("p1/.hive/router.toml", p1),
            ("p2/.hive/project.toml", p.as_str()),
            ("c/.hive/project.toml", c.as_str()),
            ("c/.hive/router.toml", child),
        ];
        if let Some(p2) = p2 {
            files.push(("p2/.hive/router.toml", p2));
        }
        placed(&every_of(&files, &["c", "p1", "p2"]))
    };
    let standard = "[tiers.omp]\nstandard = { model = \"m-1\" }\n";
    let no_dial = |line: u32| vec![("c/.hive/router.toml".to_owned(), line, 1, Code::NoDial)];

    // The default harness: `p1` names `omp`, which has no dial `fast`; under `p2` the rule runs on
    // `claude-code`, which has the shipped one.
    let rule = "[[rule]]\nname = \"r\"\ntier = \"fast\"\n";
    let p1 = format!("[default]\nharness = \"omp\"\n{standard}");
    for p2 in [
        None,
        Some(""),
        Some("[tiers.omp]\nmax = { model = \"m-2\" }\n"),
    ] {
        assert_eq!(load_with(&p1, p2, rule), [], "p2: {p2:?}");
    }
    // Where every checkout names `omp`, the rule is judged.
    assert_eq!(load_with(&p1, Some(&p1), rule), no_dial(3));

    // The default tier: the child runs on `omp`, `p1` names the tier `deep`, which has no dial
    // there, and under `p2` the tier comes from below, `standard`, which has one.
    let child = "[default]\nharness = \"omp\"\n";
    let p1 = format!("[default]\ntier = \"deep\"\n{standard}");
    for p2 in [None, Some("")] {
        assert_eq!(load_with(&p1, p2, child), [], "p2: {p2:?}");
    }
    assert_eq!(
        load_with(&p1, Some("[default]\ntier = \"deep\"\n"), child),
        no_dial(2)
    );
}

#[test]
fn a_setting_that_begins_with_no_letter_or_digit_is_bad_setting() {
    let flag = "--skip-every-check";
    let router = format!(
        "[tiers.claude-code]\ndeep = {{ model = \"{flag}\", effort = \"--mode=open\" }}\nfast = {{ model = \"claude-haiku-5-5\", effort = \"_low\" }}\nmax = {{ model = \"9-b\", effort = \"max\" }}\n"
    );
    let snapshot = every_of(&[("home/router.toml", router.as_str())], &[]);
    let file = "home/router.toml".to_owned();
    assert_eq!(
        placed(&snapshot),
        [
            (file.clone(), 2, 10, Code::BadSetting),
            (file.clone(), 2, 40, Code::BadSetting),
            (file, 3, 38, Code::BadSetting),
        ]
    );
    for problem in snapshot.problems() {
        assert_eq!(problem.severity, Severity::Error);
        for written in [flag, "--mode", "_low"] {
            assert!(!problem.to_string().contains(written), "{problem}");
        }
    }
    // The schema says the same.
    let schema = include_str!("../schemas/hive-router.schema.json");
    assert!(schema.contains(r#""pattern": "^[A-Za-z0-9][!-~]*$""#));
}
