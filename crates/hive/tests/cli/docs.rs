//! The commands and the codes of the binary are those of `docs/architecture.md`, section 7, part
//! "The command line".
//!
//! The table of the commands has a row for every command that the pages name, of any phase. A row
//! says whether the command is in the binary. Where the binary holds a command, its row says yes
//! with the phase, the block and the line of the binary's table. Where a row says no, the binary
//! holds no such command, and for a command of phase 1 its module is still the stub that B01 put
//! in its place: once a block has built the module of its command, the command is in the binary,
//! and its row says so. The line is drawn at the module, since the repository holds no other mark
//! of a block that landed: `crates/hive/src/cli/<command>/mod.rs`, or for a mode of the binary
//! `crates/hive/src/<command>/mod.rs`, which says "Not built yet." until its block fills it.
//!
//! The pages are named by their paths from the folder of this crate, each in one string, so that
//! the scope of the checks (`tools/ci/scope.mjs`) finds what the tests of this crate read: the
//! architecture and the pages of the concepts, where the commands are described. The plan, which
//! names commands as well, stays a page that a change may touch without the tests of a crate.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive::cli::COMMANDS;
use hive::cli::code::Code;
use hive::cli::words::Kind;

use super::hive;

/// The page of the architecture, from the folder of this crate.
const ARCHITECTURE: &str = "../../docs/architecture.md";

/// The module of the codes, from the folder of this crate, whose doc holds the table of the codes.
const CODES: &str = "src/cli/code.rs";

/// The folder of the pages of the concepts, from the folder of this crate.
const CONCEPTS: &str = "../../docs/concepts";

/// A path from the folder of this crate.
fn at(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

/// The text of a file, by its path from the folder of this crate.
fn file(path: &str) -> String {
    std::fs::read_to_string(at(path)).unwrap_or_else(|why| panic!("{path}: {why}"))
}

/// The cells of each row of the table of the page whose head row is `head`, without the head and
/// its rule.
fn table(page: &str, head: &str) -> Vec<Vec<String>> {
    let mut lines = page.lines().skip_while(|line| *line != head);
    assert!(lines.next().is_some(), "the page holds the table {head}");
    lines
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().to_owned())
                .collect()
        })
        .collect()
}

/// One row of the table of the commands.
#[derive(Debug)]
struct Row {
    name: String,
    phase: String,
    block: String,
    in_binary: bool,
    shows: String,
}

/// The rows of the table of the commands.
fn rows() -> Vec<Row> {
    table(
        &file(ARCHITECTURE),
        "| Command | Phase | Block | In the binary | Shows |",
    )
    .into_iter()
    .map(|cells| {
        let [command, phase, block, in_binary, shows] = &cells[..] else {
            panic!("a row of five cells: {cells:?}");
        };
        let name = command
            .strip_prefix("`hive ")
            .and_then(|rest| rest.strip_suffix('`'))
            .unwrap_or_else(|| panic!("a command is written `hive <name>`: {command}"));
        assert!(
            ["yes", "no"].contains(&in_binary.as_str()),
            "hive {name}: In the binary is yes or no, not {in_binary}"
        );
        Row {
            name: name.to_owned(),
            phase: phase.clone(),
            block: block.clone(),
            in_binary: in_binary == "yes",
            shows: shows.clone(),
        }
    })
    .collect()
}

/// Whether the module of a command, or of a mode of the binary, has been built by its block.
fn built(name: &str) -> bool {
    let src = at("src");
    [src.join("cli").join(name), src.join(name)]
        .iter()
        .map(|folder| folder.join("mod.rs"))
        .filter_map(|module| std::fs::read_to_string(module).ok())
        .any(|text| !text.contains("Not built yet."))
}

#[test]
fn the_commands_of_the_binary_are_those_of_the_architecture() {
    let rows = rows();
    let mut names = BTreeSet::new();
    for row in &rows {
        assert!(names.insert(&row.name), "hive {} has one row", row.name);
    }
    for command in COMMANDS {
        if command.kind == Kind::Hidden {
            assert!(
                rows.iter().all(|row| row.name != command.name),
                "hive {} is hidden: it has no row",
                command.name
            );
            continue;
        }
        let row = rows
            .iter()
            .find(|row| row.name == command.name)
            .unwrap_or_else(|| panic!("hive {} of the binary has no row", command.name));
        assert!(
            row.in_binary,
            "hive {} is in the binary: its row says yes",
            command.name
        );
        assert_eq!(
            (row.phase.as_str(), row.block.as_str(), row.shows.as_str()),
            (
                command.phase.to_string().as_str(),
                command.block,
                command.about
            ),
            "hive {}: its row gives the phase, the block and the line of the binary",
            command.name
        );
    }
    for row in &rows {
        let in_binary = COMMANDS
            .iter()
            .any(|command| command.name == row.name && command.kind != Kind::Hidden);
        assert_eq!(
            row.in_binary, in_binary,
            "hive {}: the row says it is in the binary ({}), and the binary says {in_binary}",
            row.name, row.in_binary
        );
        if !row.in_binary && row.phase == "1" {
            assert!(
                !built(&row.name),
                "{} has built the module of hive {}, a command of phase 1: its line goes into cli::COMMANDS, and its row says yes",
                row.block,
                row.name
            );
        }
    }
    // The binary itself lists the listed commands (`Kind::listed`), in the order of its table.
    let home = hive_testkit::runner::home::Home::new("cli").expect("a home of the test");
    let ran = hive()
        .arg("help")
        .env("HIVE_HOME", home.folder())
        .output()
        .expect("the binary runs");
    let help = String::from_utf8_lossy(&ran.stdout);
    let listed: Vec<&str> = help
        .lines()
        .skip_while(|line| *line != "commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .filter(|line| !line.starts_with("   "))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    let expected: Vec<&str> = COMMANDS
        .iter()
        .filter(|command| command.kind.listed())
        .map(|command| command.name)
        .collect();
    assert_eq!(listed, expected, "hive help:\n{help}");
}

#[test]
fn every_hive_command_the_docs_name_is_a_row() {
    let rows = rows();
    let mut pages = vec![at(ARCHITECTURE)];
    let mut folders = vec![at(CONCEPTS)];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder of the docs") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ending| ending == "md") {
                pages.push(path);
            }
        }
    }
    let mut missing = BTreeSet::new();
    for page in pages {
        let text = std::fs::read_to_string(&page).expect("a page");
        for (at, _) in text.match_indices("`hive ") {
            let name: String = text[at + "`hive ".len()..]
                .chars()
                .take_while(|character| character.is_ascii_lowercase() || *character == '-')
                .collect();
            if !name.is_empty() && !rows.iter().any(|row| row.name == name) {
                let shown = page.file_name().unwrap_or_default().display().to_string();
                missing.insert(format!("hive {name} in {shown}"));
            }
        }
    }
    assert_eq!(
        missing,
        BTreeSet::new(),
        "every command that the docs name is a row of the table of the commands"
    );
}

#[test]
fn the_codes_of_the_docs_are_those_of_the_binary() {
    let rows = table(
        &file(ARCHITECTURE),
        "| Code | Name | A command ends with it where |",
    );
    let documented: Vec<(String, String)> = rows
        .iter()
        .map(|cells| (cells[0].clone(), cells[1].clone()))
        .collect();
    let binary: Vec<(String, String)> = Code::ALL
        .iter()
        .map(|code| (code.number().to_string(), code.name().to_owned()))
        .collect();
    assert_eq!(documented, binary);
    // The module doc of the codes holds the same table, each meaning word for word.
    let module: String = file(CODES)
        .lines()
        .filter_map(|line| line.strip_prefix("//!"))
        .map(|line| format!("{}\n", line.strip_prefix(' ').unwrap_or(line)))
        .collect();
    assert_eq!(
        table(&module, "| Code | Name | A command ends with it where |"),
        rows,
        "the module doc of {CODES} and the page say one meaning for each code"
    );
}
