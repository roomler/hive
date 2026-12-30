//! The docs check (step 6, layer `static`): every sketch of a definition on the concept pages and
//! in the examples loads, or is listed with the block that builds its kind.
//!
//! The pages are read from the two folders below, by these paths, so that the scope of CI counts
//! them as pages that this crate reads (`tools/ci/scope.mjs`, `pagesRead`) and a change to one runs
//! this test. A sketch loads where its file, placed below a root of its scope in memory, gives a
//! definition: the checks across files are left out, since a sketch names parents and roles of
//! other sketches. A sketch of a later kind, and one marked as not built yet, is held to the
//! grammar of its format. The list of every sketch and what came of it is held in
//! `tests/sketches.txt` with the snapshot of the test kit, so that a review sees a sketch that
//! changes its state. The list names each sketch by its page and its place among the fences of
//! that page, and not by its line, so that a change of the prose above a sketch leaves it alone.

use std::path::{Path, PathBuf};

use hive_registry::file::{FilePath, Memory, Root, Scope};
use hive_registry::format::{Format, syntax};
use hive_registry::kind::Kinds;
use hive_registry::kinds::every;
use hive_registry::registry::{Origin, load};
use hive_registry::sketch::{Marked, Sketch, SketchPath, sketches};
use hive_testkit::golden::hold::snapshot;

/// The concept pages.
const CONCEPTS: &str = "../../docs/concepts";
/// The examples.
const EXAMPLES: &str = "../../docs/examples";

/// The pages of the two folders, by their path below the repository and their text, in the order
/// of their paths.
fn pages() -> Vec<(String, String)> {
    let crate_folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut pages = Vec::new();
    for (folder, shown) in [(CONCEPTS, "docs/concepts"), (EXAMPLES, "docs/examples")] {
        let folder = crate_folder.join(folder);
        let entries = std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
        for entry in entries {
            let entry = entry.unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".md") {
                continue;
            }
            let text = std::fs::read_to_string(entry.path())
                .unwrap_or_else(|error| panic!("{shown}/{name}: {error}"));
            pages.push((format!("{shown}/{name}"), text.replace("\r\n", "\n")));
        }
    }
    pages.sort();
    assert!(
        pages.len() > 20,
        "the pages of the docs are read from {CONCEPTS} and {EXAMPLES}"
    );
    pages
}

/// What came of one sketch: its line in the list, and what is wrong with it, each as
/// `<page>:<line>:<column>: <message> [<code>]` or `<page>:<line>: <message>`.
struct Judged {
    listed: String,
    wrong: Vec<String>,
}

/// Judges a sketch: loads it where its kind is built, holds it to its grammar where its kind is
/// later, and says where it is neither.
fn judge(kinds: &Kinds, sketch: &Sketch) -> Judged {
    let at = format!("{}:{}", sketch.page, sketch.line);
    match &sketch.marked {
        Marked::File(path) => {
            let kind = kinds
                .patterns()
                .into_iter()
                .find(|(_, pattern)| pattern.fits(path.scope, &path.path))
                .map(|(kind, _)| kind);
            let Some(kind) = kind else {
                return Judged {
                    listed: format!("{} {}: no kind", sketch.language, path.written),
                    wrong: vec![format!("{at}: `{}` is no file of a kind", path.written)],
                };
            };
            if kinds.names().contains(&kind) {
                Judged {
                    listed: format!("{} {}: loads, {kind}", sketch.language, path.written),
                    wrong: load_alone(sketch, path),
                }
            } else {
                let block = kinds
                    .later_kinds()
                    .iter()
                    .find(|later| later.kind == kind)
                    .map_or("", |later| later.block);
                Judged {
                    listed: format!(
                        "{} {}: waits for {block}, {kind}",
                        sketch.language, path.written
                    ),
                    wrong: grammar(sketch, Format::of_path(path.path.as_str())),
                }
            }
        }
        Marked::NotADefinition => Judged {
            listed: format!("{}: not a definition", sketch.language),
            wrong: Vec::new(),
        },
        Marked::NotBuiltYet(block) => Judged {
            listed: format!("{}: not built yet, {block}", sketch.language),
            wrong: grammar(sketch, format_of_language(&sketch.language)),
        },
        Marked::Unmarked => Judged {
            listed: format!("{}: unmarked", sketch.language),
            wrong: vec![format!(
                "{at}: a fence of {} names no file below `.hive/` or `~/.hive/` in its first comment, and is not marked",
                sketch.language
            )],
        },
    }
}

/// The format of the language of a fence.
fn format_of_language(language: &str) -> Option<Format> {
    match language {
        "toml" => Some(Format::Toml),
        "yaml" => Some(Format::Yaml),
        "markdown" => Some(Format::Markdown),
        _ => None,
    }
}

/// A sketch of a later kind held to the grammar of its format.
fn grammar(sketch: &Sketch, format: Option<Format>) -> Vec<String> {
    let Some(format) = format else {
        return vec![format!(
            "{}:{}: the file has no format of a definition",
            sketch.page, sketch.line
        )];
    };
    match syntax(format, &sketch.text) {
        Ok(_) => Vec::new(),
        Err(unread) => vec![format!(
            "{}:{}:{}: {} [{}]",
            sketch.page,
            sketch.line + unread.at.line,
            unread.at.column,
            unread.message,
            code_word(&unread.code)
        )],
    }
}

/// A code as a problem writes it.
fn code_word(code: &impl serde::Serialize) -> String {
    serde_json::to_string(code)
        .unwrap_or_default()
        .trim_matches('"')
        .to_owned()
}

/// Loads a sketch of a built kind alone, below a root of its scope in memory: the home for a
/// file of the installation, a repository's `.hive/` for one of a project, and the folder of a
/// kept project below the home for one that names it. What is wrong is every problem of the
/// sketch's file where it gave no definition.
fn load_alone(sketch: &Sketch, path: &SketchPath) -> Vec<String> {
    let home = PathBuf::from("home");
    let (root, folder) = match (path.scope, &path.kept) {
        (Scope::Installation, _) => (Root::Home(home.clone()), home.clone()),
        (Scope::Project, Some(kept)) => {
            let root = Root::Kept {
                home: home.clone(),
                path: FilePath::new(kept).unwrap_or_else(|| panic!("{kept:?} is a path")),
            };
            let folder = root.folder();
            (root, folder)
        }
        (Scope::Project, None) => {
            let checkout = PathBuf::from("repository");
            (Root::Repository(checkout.clone()), checkout.join(".hive"))
        }
    };
    let memory = Memory::new();
    memory.write(&path.path.under(&folder), sketch.text.as_bytes());
    let snapshot = load(&every(), &[Root::Home(home), root.clone()], &memory);
    let origin = Origin::Root(root);
    if snapshot.version(&origin, &path.path).is_some() {
        return Vec::new();
    }
    let shown = path.path.under(&folder).display().to_string();
    let wrong: Vec<String> = snapshot
        .problems()
        .iter()
        .filter(|problem| problem.file == shown)
        .map(|problem| {
            format!(
                "{}:{}:{}: {} [{}]",
                sketch.page,
                sketch.line + problem.line,
                problem.column,
                problem.message,
                code_word(&problem.code)
            )
        })
        .collect();
    if wrong.is_empty() {
        vec![format!(
            "{}:{}: the sketch gave no definition",
            sketch.page, sketch.line
        )]
    } else {
        wrong
    }
}

/// Every sketch of the docs, judged, with its page and its place among the fences of the page.
fn judged() -> Vec<(String, usize, Sketch, Judged)> {
    let kinds = every();
    let mut all = Vec::new();
    for (page, text) in pages() {
        for (index, sketch) in sketches(&page, &text).into_iter().enumerate() {
            let judged = judge(&kinds, &sketch);
            all.push((page.clone(), index + 1, sketch, judged));
        }
    }
    all
}

#[test]
fn every_sketch_loads_or_waits_for_its_block() {
    let all = judged();
    let wrong: Vec<&String> = all
        .iter()
        .filter(|(_, _, sketch, _)| sketch.marked != Marked::Unmarked)
        .flat_map(|(_, _, _, judged)| &judged.wrong)
        .collect();
    assert!(
        wrong.is_empty(),
        "sketches of the docs that do not load, or do not keep the grammar of their format: correct the sketch on its page\n{}",
        wrong
            .iter()
            .map(|line| line.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    let mut list = String::new();
    for (page, index, _, judged) in &all {
        list.push_str(&format!("{page} #{index} {}\n", judged.listed));
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("sketches.txt");
    if let Err(not_held) = snapshot(&file, &list) {
        panic!(
            "{not_held}: the list of the sketches of the docs changed; write it again with HIVE_SNAPSHOT=write and review it"
        );
    }
}

/// The sketches of the project files stand below each other, so the page must not show a limit that the
/// check would refuse.
#[test]
fn no_sketch_of_a_project_file_widens_a_limit_of_another() {
    let memory = Memory::new();
    let (home, repository) = (PathBuf::from("home"), PathBuf::from("repository"));
    let page = pages().into_iter();
    let of_projects = page.filter(|(page, _)| page == "docs/concepts/project.md");
    let mut laid = 0;
    for sketch in of_projects.flat_map(|(page, text)| sketches(&page, &text)) {
        let Marked::File(path) = &sketch.marked else {
            continue;
        };
        if path.path.as_str() != "project.toml" {
            continue;
        }
        let folder = match &path.kept {
            Some(kept) => home.join("projects").join(kept),
            None => repository.join(".hive"),
        };
        memory.write(&path.path.under(&folder), sketch.text.as_bytes());
        laid += 1;
    }
    assert_eq!(laid, 2, "the project of a repository and the one above it");
    let above = home.join("projects").join("clients").join("project.toml");
    memory.write(&above, b"id = \"019a3c00-0000-7000-8000-000000000001\"\n");
    let roots = [Root::Home(home), Root::Repository(repository)];
    let snapshot = load(&every(), &roots, &memory);
    assert_eq!(snapshot.problems(), &[]);
}

#[test]
fn every_fence_of_a_definition_language_names_a_file_or_is_marked() {
    let unmarked: Vec<String> = judged()
        .into_iter()
        .filter(|(_, _, sketch, _)| sketch.marked == Marked::Unmarked)
        .flat_map(|(_, _, _, judged)| judged.wrong)
        .collect();
    assert!(
        unmarked.is_empty(),
        "fences of toml, yaml or markdown that name no file and carry no mark: name the file in the first comment, or write `<!-- sketch: not a definition -->` or `<!-- sketch: not built yet, Bnn -->` above the fence\n{}",
        unmarked.join("\n")
    );
}

#[test]
fn a_sketch_that_no_longer_loads_fails_with_its_page_and_line() {
    let page = "# A page of the test\n\nSome prose.\n\n```toml\n# .hive/router.toml\n[[rule]]\nname = \"reviewers\"\nmatch = { role = \"reviewer\" }\ntier = \"deep\"\ncolour = \"blue\"\n```\n\n```yaml\n# .hive/swarms/feature.yaml\nname: [feature\n```\n";
    let kinds = every();
    let found = sketches("docs/concepts/test.md", page);
    assert_eq!(found.len(), 2);

    // The unknown key stands on line 11 of the page: the fence on line 5, and line 6 of the text.
    let router = judge(&kinds, &found[0]);
    assert_eq!(router.listed, "toml .hive/router.toml: loads, router");
    assert_eq!(router.wrong.len(), 1, "{:?}", router.wrong);
    assert!(
        router.wrong[0].starts_with("docs/concepts/test.md:11:1: ")
            && router.wrong[0].ends_with(" [unknown_key]"),
        "{:?}",
        router.wrong
    );

    // A sketch of a later kind is held to its grammar, at its page and line too, and one of a
    // built kind as well: the file does not read, whichever of the two its kind is.
    let swarm = judge(&kinds, &found[1]);
    let state = kinds
        .later_kinds()
        .iter()
        .find(|later| later.kind == "swarm")
        .map_or("loads".to_owned(), |later| {
            format!("waits for {}", later.block)
        });
    assert_eq!(
        swarm.listed,
        format!("yaml .hive/swarms/feature.yaml: {state}, swarm")
    );
    assert_eq!(swarm.wrong.len(), 1, "{:?}", swarm.wrong);
    assert!(
        swarm.wrong[0].starts_with("docs/concepts/test.md:16:")
            && swarm.wrong[0].ends_with(" [syntax]"),
        "{:?}",
        swarm.wrong
    );
}
