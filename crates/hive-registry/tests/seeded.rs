//! The twenty seeded mistakes (step 4, layer `integration`): `hive check` over
//! `fixtures/seeded/` reports each with its file and line.
//!
//! The fixtures are a home and two repositories, `installation/`, `repo-a/` and `repo-b/`. The
//! home is not a folder `home/`, since the scrubber of the test kit reads `home/` and a name after
//! it in a fixture as the home folder of a person. A mistake that a reader finds (`syntax`, `front_matter`, and `unknown_key`, `missing_key` or `wrong_value`
//! from serde) stands alone in its file, since the reading stops there. Mistakes that a kind's
//! checks find may share a file, and no file depends on a file in error, so that no mistake brings
//! another with it. `fixtures/seeded/expected.txt` holds one line a problem, `<file>:<line>
//! <code>`, the file below `fixtures/seeded/` with `/` between its names on every system, and the
//! report holds exactly those twenty, all errors. `fixtures/clean/` holds the same files with
//! their mistakes taken out, and the file that is a mistake as a whole left out.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_registry::check::Report;
use hive_registry::file::Disk;
use hive_registry::file::Root;
use hive_registry::kinds::every;
use hive_registry::problem::Severity;
use hive_registry::registry::load;

/// The value written where a handle belongs in the seeded fixtures.
const NOT_A_HANDLE: &str = "plain-secret-written-here";

/// A folder of the fixtures.
fn fixtures(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

/// The report of a check of a folder of the fixtures: its home and its two repositories.
fn report_of(folder: &Path) -> Report {
    let roots = [
        Root::Home(folder.join("installation")),
        Root::Repository(folder.join("repo-a")),
        Root::Repository(folder.join("repo-b")),
    ];
    Report::of(&load(&every(), &roots, &Disk))
}

/// The problems of a report as `<file>:<line> <code>`, the file below the folder with `/`.
fn lines_of(report: &Report, folder: &Path) -> Vec<String> {
    let folder = folder.display().to_string();
    report
        .problems
        .iter()
        .map(|problem| {
            let file = problem
                .file
                .strip_prefix(&folder)
                .unwrap_or(&problem.file)
                .replace('\\', "/");
            let code = serde_json::to_string(&problem.code).unwrap_or_default();
            format!(
                "{}:{} {}",
                file.trim_start_matches('/'),
                problem.line,
                code.trim_matches('"')
            )
        })
        .collect()
}

#[test]
fn each_seeded_mistake_is_reported_with_its_file_and_line() {
    let folder = fixtures("seeded");
    let expected = std::fs::read_to_string(folder.join("expected.txt"))
        .unwrap_or_else(|error| panic!("expected.txt: {error}"));
    let expected: Vec<&str> = expected.lines().collect();
    assert_eq!(expected.len(), 20, "twenty mistakes are seeded");
    let report = report_of(&folder);
    assert_eq!(
        lines_of(&report, &folder),
        expected,
        "the report of the seeded fixtures, in the order of the snapshot"
    );
    assert_eq!(report.errors, 20);
    assert_eq!(report.warnings, 0);
    assert!(
        report
            .problems
            .iter()
            .all(|problem| problem.severity == Severity::Error)
    );
    assert!(!report.holds());
    // Each problem is said once.
    let distinct: BTreeSet<String> = report.problems.iter().map(ToString::to_string).collect();
    assert_eq!(distinct.len(), 20);
}

#[test]
fn the_report_in_json_holds_the_same_problems() {
    let folder = fixtures("seeded");
    let report = report_of(&folder);
    let json = report.json();
    assert!(!json.contains('\n'), "the JSON is one line");
    let read: serde_json::Value =
        serde_json::from_str(&json).unwrap_or_else(|error| panic!("{error}: {json}"));
    assert_eq!(read["files"], report.files);
    assert_eq!(read["errors"], 20);
    assert_eq!(read["warnings"], 0);
    let problems = read["problems"].as_array().cloned().unwrap_or_default();
    assert_eq!(problems.len(), report.problems.len());
    for (written, problem) in problems.iter().zip(&report.problems) {
        assert_eq!(written["file"], problem.file.as_str());
        assert_eq!(written["line"], problem.line);
        assert_eq!(written["column"], problem.column);
        assert_eq!(written["message"], problem.message.as_str());
        assert_eq!(
            written["code"],
            serde_json::to_value(problem.code).unwrap_or_default()
        );
        assert_eq!(written["severity"], "error");
    }
}

#[test]
fn a_value_where_a_handle_belongs_is_not_repeated() {
    let folder = fixtures("seeded");
    let written = std::fs::read_to_string(
        folder
            .join("installation")
            .join("projects")
            .join("clients")
            .join("project.toml"),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(written.contains(NOT_A_HANDLE), "the value is seeded");
    let report = report_of(&folder);
    assert!(
        lines_of(&report, &folder)
            .iter()
            .any(|line| line.ends_with(" not_a_handle"))
    );
    assert!(
        !report.text().contains(NOT_A_HANDLE),
        "the text of the report repeats a value written where a handle belongs"
    );
    assert!(
        !report.json().contains(NOT_A_HANDLE),
        "the JSON of the report repeats a value written where a handle belongs"
    );
}

/// The files below a folder, by their path below it with `/`.
fn files_below(folder: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in std::fs::read_dir(&next).unwrap_or_else(|error| panic!("{error}")) {
            let path = entry.unwrap_or_else(|error| panic!("{error}")).path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(below) = path.strip_prefix(folder) {
                found.insert(below.display().to_string().replace('\\', "/"));
            }
        }
    }
    found
}

#[test]
fn the_fixtures_without_their_mistakes_pass() {
    let clean = fixtures("clean");
    let report = report_of(&clean);
    assert_eq!(report.problems, [], "{}", report.text());
    assert!(report.holds());
    // The clean fixtures are the seeded ones without their mistakes: the same files, but the
    // personal file that a repository may not hold, and the list of the mistakes.
    let mut seeded = files_below(&fixtures("seeded"));
    seeded.remove("expected.txt");
    seeded.remove("repo-a/.hive/accounts.toml");
    assert_eq!(files_below(&clean), seeded);
    assert_eq!(report.files, report_of(&fixtures("seeded")).files);
}
