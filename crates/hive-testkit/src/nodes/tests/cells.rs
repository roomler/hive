//! The cells: the table of the code is the table of the page, each block with a line for a real
//! node names its cells, and the kinds and the checks of a node come from its tags.

use std::collections::BTreeSet;

use super::checkout;
use crate::nodes::TEST_TAG;
use crate::nodes::cells::{
    BLOCKS, By, CELLS, Cell, DAILY_ONE, Kind, LOCKED_ONE, NOBODY_ONE, cell, checks_for, of_block,
    of_phase,
};
use crate::nodes::landscape::Tags;

/// The page that holds the table of the cells.
const PAGE: &str = "docs/testing.md";

/// The page, as the checkout holds it.
fn page() -> String {
    std::fs::read_to_string(checkout().join(PAGE)).expect("the testing page reads")
}

/// The cells of a line of a table in Markdown, trimmed, without the bars at its ends.
fn cells_of(line: &str) -> Vec<String> {
    let line = line.trim();
    let inner = line
        .strip_prefix('|')
        .and_then(|line| line.strip_suffix('|'))
        .unwrap_or(line);
    inner
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

/// The lines of the first table after the heading `heading`.
fn table_after<'a>(page: &'a str, heading: &str) -> Vec<&'a str> {
    let after = page
        .split_once(heading)
        .map(|(_, after)| after)
        .unwrap_or_else(|| panic!("the page has the heading {heading:?}"));
    after
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .collect()
}

#[test]
fn the_cells_of_the_page_are_the_cells_of_the_code() {
    let page = page();
    let table = table_after(&page, "### The cells\n");
    let header = cells_of(table.first().expect("the table has a header"));
    let phases: Vec<u8> = header
        .iter()
        .skip(1)
        .map(|title| {
            title
                .split_whitespace()
                .next()
                .and_then(|phase| phase.parse().ok())
                .unwrap_or_else(|| panic!("the column {title:?} starts with its phase"))
        })
        .collect();
    assert_eq!(phases, [1, 2, 3, 4, 5], "a column for each phase, in order");
    let rows = &table[2..];
    assert_eq!(
        rows.len(),
        Kind::ALL.len(),
        "a row of the page for each kind of the code"
    );
    let mut seen = Vec::new();
    for (line, kind) in rows.iter().zip(Kind::ALL) {
        let row = cells_of(line);
        assert!(
            row[0].starts_with(&format!("**{}**", kind.row())),
            "the row {:?} is that of {kind:?}",
            row[0]
        );
        for (says, phase) in row.iter().skip(1).zip(&phases) {
            if says.is_empty() {
                assert!(
                    cell(kind, *phase).is_none(),
                    "the page has no cell of {kind:?} in phase {phase}, and nor has the code"
                );
                continue;
            }
            let Some(cell) = cell(kind, *phase) else {
                panic!(
                    "the page has a cell of {kind:?} in phase {phase} that the code has not: {says:?}"
                );
            };
            assert_eq!(
                cell.says, says,
                "the cell of {kind:?} in phase {phase} says what the page says, word for word"
            );
            seen.push((kind, *phase));
        }
    }
    let all: Vec<(Kind, u8)> = CELLS.iter().map(|cell| (cell.kind, cell.phase)).collect();
    assert_eq!(
        seen, all,
        "every cell of the code is on the page, in the order of its rows and columns"
    );
    let plan = plan_blocks();
    let unique: BTreeSet<(Kind, u8)> = all.iter().copied().collect();
    assert_eq!(unique.len(), all.len(), "each cell once");
    for cell in CELLS {
        match cell.by {
            By::Selftest(checks) => assert!(
                !checks.is_empty() && checks.iter().all(|check| DAILY_ONE.contains(check)),
                "the cell of {:?} in phase {} names checks of the selftest",
                cell.kind,
                cell.phase
            ),
            By::Later(block) => assert!(
                block.len() == 3
                    && block.starts_with('B')
                    && block[1..].bytes().all(|b| b.is_ascii_digit()),
                "a later block is named as B and two digits: {block:?}"
            ),
        }
        if let By::Later(block) = cell.by {
            assert!(
                plan.contains(&format!("id: \"{block}\"")),
                "the later block {block} of the cell of {:?} in phase {} is a block of the plan",
                cell.kind,
                cell.phase
            );
        }
    }
}

/// The source files of the blocks of the plan, as one text.
fn plan_blocks() -> String {
    let folder = checkout().join("plan").join("blocks");
    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the blocks of the plan read")
        .map(|entry| entry.expect("an entry of the blocks reads").path())
        .filter(|path| path.extension().is_some_and(|ending| ending == "mjs"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "the plan has blocks");
    files
        .iter()
        .map(|path| std::fs::read_to_string(path).expect("a block file reads"))
        .collect()
}

/// The words of a line for a real node that ask for a kind of node, each with that kind.
const ASKED: &[(&str, Kind)] = &[
    ("locked-down", Kind::LockedDown),
    ("locked down", Kind::LockedDown),
    ("endpoint protection", Kind::LockedDown),
    ("of each system", Kind::Unmanaged),
];

/// The blocks of the generated table of the lines ticked on a real node, each with its phase.
fn node_lines(page: &str) -> Vec<(u8, String)> {
    node_rows(page)
        .into_iter()
        .map(|(phase, block, _)| (phase, block))
        .collect()
}

/// The rows of the generated table of the lines ticked on a real node: the phase, the block and
/// the line.
fn node_rows(page: &str) -> Vec<(u8, String, String)> {
    let part = page
        .split_once("<!-- generated:nodeChecks -->")
        .and_then(|(_, after)| after.split_once("<!-- /generated:nodeChecks -->"))
        .map(|(part, _)| part)
        .expect("the page has the generated table nodeChecks");
    part.lines()
        .filter(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            let row = cells_of(line);
            let phase = row[0].parse().expect("the first column is the phase");
            let block = row[1]
                .strip_prefix('[')
                .and_then(|rest| rest.split_once(']'))
                .map(|(block, _)| block.to_owned())
                .unwrap_or_else(|| panic!("the second column names a block: {:?}", row[1]));
            (phase, block, row[2].to_lowercase())
        })
        .collect()
}

/// A block that names cells names the cell of each kind of node that its line asks for, so that
/// none is lost from [`BLOCKS`] while the line still asks for it.
#[test]
fn the_cells_of_a_block_hold_the_kinds_that_its_line_asks_for() {
    let rows = node_rows(&page());
    for (block, named) in BLOCKS {
        let (phase, _, line) = rows
            .iter()
            .find(|(_, row, _)| row == block)
            .unwrap_or_else(|| panic!("{block} names cells and has no line for a real node"));
        for (words, kind) in ASKED {
            if line.contains(words) {
                assert!(
                    named.contains(&(*kind, *phase)),
                    "the line of {block} asks for {words:?}, and {block} does not name the cell of {kind:?} in phase {phase}"
                );
            }
        }
    }
}

#[test]
fn every_block_with_a_node_line_names_its_cells() {
    let lines = node_lines(&page());
    assert!(
        lines.iter().any(|(_, block)| block == "B25"),
        "the table holds this block's own line"
    );
    let checked: BTreeSet<u8> = CELLS
        .iter()
        .filter(|cell| matches!(cell.by, By::Selftest(_)))
        .map(|cell| cell.phase)
        .collect();
    assert!(
        checked.contains(&1),
        "the selftest checks the cells of phase 1"
    );
    for (phase, block) in &lines {
        if !checked.contains(phase) {
            continue;
        }
        let cells = of_block(block).unwrap_or_else(|| {
            panic!("{block} has a line for a real node in phase {phase}, and names no cell")
        });
        assert!(!cells.is_empty(), "{block} names at least one cell");
        assert!(
            cells.iter().all(|cell| cell.phase == *phase),
            "{block} names cells of its own phase {phase}"
        );
    }
    for (block, named) in BLOCKS {
        let phase = lines
            .iter()
            .find(|(_, line)| line == block)
            .map(|(phase, _)| *phase)
            .unwrap_or_else(|| panic!("{block} names cells and has no line for a real node"));
        for (kind, at) in *named {
            assert_eq!(*at, phase, "{block} names a cell of its own phase");
            assert!(
                cell(*kind, *at).is_some(),
                "{block} names the cell of {kind:?} in phase {at}, which the page has"
            );
        }
        assert_eq!(
            of_block(block).map(|cells| cells.len()),
            Some(named.len()),
            "every cell that {block} names is a cell"
        );
    }
    assert_eq!(
        of_block("b25"),
        of_block("B25"),
        "a block is named in any case"
    );
    assert!(
        of_block("B99").is_none(),
        "a block without cells names none"
    );
}

/// The tags of a node, read as the landscape reads them.
fn tags(words: &[&str]) -> Tags {
    let mut all = vec![TEST_TAG.to_owned()];
    all.extend(words.iter().map(|word| (*word).to_owned()));
    Tags::read(&all).unwrap_or_else(|why| panic!("the tags {words:?} read: {why}"))
}

#[test]
fn the_kinds_of_a_node_come_from_its_tags() {
    let node = |system: &str, session: &str, network: &str, managed: &str, used: &str| {
        Kind::of(&tags(&[
            &format!("system:{system}"),
            "arch:x86_64",
            &format!("session:{session}"),
            &format!("network:{network}"),
            &format!("managed:{managed}"),
            &format!("use:{used}"),
        ]))
    };
    assert_eq!(
        node("macos", "desktop", "open", "no", "daily"),
        [Kind::Unmanaged],
        "a laptop of the person's own"
    );
    assert_eq!(
        node("windows", "desktop", "proxy", "yes", "daily"),
        [Kind::LockedDown],
        "a managed laptop behind a proxy"
    );
    assert_eq!(
        node("windows", "desktop", "vpn", "yes", "daily"),
        [Kind::LockedDown, Kind::BehindVpn],
        "a node may be of two kinds"
    );
    assert_eq!(
        node("linux", "none", "open", "no", "daily"),
        [Kind::NobodyLoggedIn],
        "a server with no desktop"
    );
    assert_eq!(
        node("wsl", "desktop", "open", "no", "daily"),
        [Kind::Unmanaged],
        "a distribution of WSL is a node of its own"
    );
    assert_eq!(
        node("linux", "desktop", "open", "no", "throwaway"),
        [Kind::Throwaway],
        "a throwaway machine is not a node in daily use"
    );
    assert_eq!(
        node("linux", "none", "vpn", "no", "throwaway"),
        [Kind::BehindVpn, Kind::NobodyLoggedIn, Kind::Throwaway]
    );
    assert_eq!(
        node("linux", "none", "open", "yes", "daily"),
        [Kind::NobodyLoggedIn],
        "a managed server is no locked-down laptop"
    );
}

#[test]
fn the_checks_of_a_node_are_each_once_in_order() {
    let phase_one: Vec<&Cell> = of_phase(1).collect();
    assert_eq!(phase_one.len(), 4, "phase 1 has four cells");
    assert_eq!(
        checks_for(&[Kind::Unmanaged], &phase_one),
        DAILY_ONE,
        "a node in daily use runs every check"
    );
    assert_eq!(checks_for(&[Kind::LockedDown], &phase_one), LOCKED_ONE);
    assert_eq!(checks_for(&[Kind::NobodyLoggedIn], &phase_one), NOBODY_ONE);
    assert_eq!(
        checks_for(&[Kind::LockedDown, Kind::NobodyLoggedIn], &phase_one),
        ["setup", "doctor", "session", "hooks", "undo"],
        "the checks of two kinds are each once, in the selftest's order"
    );
    assert_eq!(
        checks_for(&[Kind::Unmanaged, Kind::LockedDown], &phase_one),
        DAILY_ONE
    );
    assert!(
        checks_for(&[Kind::Throwaway], &phase_one).is_empty(),
        "a cell that a later block checks runs nothing yet"
    );
    assert!(
        checks_for(&[Kind::BehindVpn], &phase_one).is_empty(),
        "a kind without a cell of the phase runs nothing"
    );
    let b12 = of_block("B12").expect("B12 names its cells");
    assert_eq!(
        checks_for(&Kind::ALL, &b12),
        LOCKED_ONE,
        "a block runs the checks of its own cells alone"
    );
    let later: Vec<&Cell> = of_phase(2).collect();
    assert!(
        checks_for(&Kind::ALL, &later).is_empty(),
        "no check of the selftest is a cell of phase 2 yet"
    );
    for checks in [DAILY_ONE, LOCKED_ONE, NOBODY_ONE] {
        let mut sorted: Vec<usize> = checks
            .iter()
            .map(|check| {
                DAILY_ONE
                    .iter()
                    .position(|known| known == check)
                    .unwrap_or_else(|| panic!("{check} is a check of the selftest"))
            })
            .collect();
        let given = sorted.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            given, sorted,
            "{checks:?} are each once, in the selftest's order"
        );
        assert_eq!(
            checks.first(),
            Some(&"setup"),
            "every cell starts with setup"
        );
        assert_eq!(checks.last(), Some(&"undo"), "and ends with undo");
    }
}
