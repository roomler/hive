//! The program `hive-nodes-check`, which `just nodes-check` will run: the check across the test
//! landscape ([`super::check`]) from the home.
//!
//! ```text
//! hive-nodes-check [<Bnn> | --phase <n>] [--release <url>] [--landscape <file>]
//!                  [--nodes <name>,<name>] [--side-by-side <n>]
//! ```
//!
//! It checks the nodes against the cells of a block, as `just nodes-check B25`, or of a phase, 1
//! where neither is given, as `just nodes-check --phase 1`, writes the results under the home, and
//! prints the table where the publishing step passed it. A block is `B` and two digits, and one
//! that names no cell passes at once; another word is refused.
//! The release is the latest of the repository where none is given ([`LATEST`]). The forge's
//! latest leaves out a prerelease and a draft, and a candidate is a prerelease, so a check of a
//! candidate names it with `--release`, and where the latest does not read, the program says so
//! ([`release_failure`]). The home
//! is `HIVE_HOME`, or `.hive` in the home folder of the user, and the landscape is
//! `<home>/landscapes/test.toml` where none is given.
//!
//! | Exit | Says |
//! |---|---|
//! | 0 | every node asked passed, at least one ran, and every cell asked of the selftest is green |
//! | 1 | a node failed, was refused or did not reach the release, none ran, a cell asked is not green, or the landscape, the carrier or the release did not read |
//! | 2 | the words do not read |
//! | 3 | the publishing step refused the table |
//!
//! After the table, the last line says which of the cells asked are not green
//! ([`super::table::last_line`]). `--nodes` takes nodes out and no cell, so a check of some nodes
//! alone exits with 1 where they do not make every cell green.

use std::path::PathBuf;

use super::carrier::roomler::Roomler;
use super::carrier::{Carrier, Failure, pause_between_tries};
use super::cells::{self, Cell};
use super::check::{self, Asked, SIDE_BY_SIDE, TABLE, failure_told};
use super::landscape::Landscape;
use super::publish::Names;
use super::release::Release;
use super::table::last_line;

/// What the words of `run` ask.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Words {
    /// `--landscape`.
    pub landscape: Option<PathBuf>,
    /// `--release`, the folder of the web of the release, ending with `/`.
    pub release: String,
    /// The cells of `--phase` or `--block`.
    pub cells: Vec<&'static Cell>,
    /// `--nodes`.
    pub nodes: Option<Vec<String>>,
    /// `--side-by-side`.
    pub side_by_side: usize,
}

/// The words of the program, as the module doc gives them.
pub const USAGE: &str = "hive-nodes-check [<Bnn> | --phase <n>] [--release <url>] [--landscape <file>] [--nodes <name>,<name>] [--side-by-side <n>]";

/// The release that the nodes fetch where the words name none: the latest of the repository.
pub const LATEST: &str = "https://github.com/roomler/hive/releases/latest/download/";

/// The folder of the web of a release named by its tag, as `--release` takes it.
pub const BY_TAG: &str = "https://github.com/roomler/hive/releases/download/<tag>/";

/// What the program says where the release at `base` did not read, for the reason `why`: where
/// `base` is [`LATEST`], also that the latest leaves out a candidate, and how to name one.
pub fn release_failure(base: &str, why: &str) -> String {
    if base == LATEST {
        format!(
            "{why}. No --release was given, so the latest release was read, and the forge's latest leaves out a prerelease and a draft: a candidate is a prerelease, so name it with --release {BY_TAG}"
        )
    } else {
        why.to_owned()
    }
}

/// Reads the words after the name of the program.
pub fn read(words: &[String]) -> Result<Words, String> {
    let mut given: Vec<(&str, &str)> = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let (key, value) = match word.as_str() {
            key @ ("--landscape" | "--release" | "--phase" | "--nodes" | "--side-by-side") => (
                key,
                words.next().ok_or(format!("{key} takes a value"))?.as_str(),
            ),
            other if is_block(other) => ("block", other),
            other => return Err(format!("the word `{other}` is none that the program takes")),
        };
        if given.iter().any(|(had, _)| *had == key) {
            return Err(format!("{key} is given twice"));
        }
        given.push((key, value));
    }
    let value = |key: &str| {
        given
            .iter()
            .find(|(had, _)| *had == key)
            .map(|(_, value)| *value)
    };
    let release = value("--release").unwrap_or(LATEST);
    if !(release.starts_with("http://") || release.starts_with("https://"))
        || !release.ends_with('/')
    {
        return Err("the release is a folder of the web: http or https, ending with /".to_owned());
    }
    let cells: Vec<&'static Cell> = match (value("--phase"), value("block")) {
        (Some(_), Some(_)) => return Err("the words take a block or --phase, not both".to_owned()),
        (None, Some(block)) => cells::of_block(block).unwrap_or_default(),
        (phase, None) => {
            let phase: u8 = phase
                .unwrap_or("1")
                .parse()
                .map_err(|_| "--phase takes a number".to_owned())?;
            cells::of_phase(phase).collect()
        }
    };
    if cells.is_empty() && value("block").is_none() {
        return Err("the phase has no cell".to_owned());
    }
    let side_by_side = match value("--side-by-side").map(str::parse::<usize>) {
        None => SIDE_BY_SIDE,
        Some(Ok(n)) if (1..=SIDE_BY_SIDE).contains(&n) => n,
        Some(_) => return Err(format!("--side-by-side takes 1 to {SIDE_BY_SIDE}")),
    };
    let nodes = value("--nodes").map(|names| {
        names
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    });
    Ok(Words {
        landscape: value("--landscape").map(PathBuf::from),
        release: release.to_owned(),
        cells,
        nodes,
        side_by_side,
    })
}

/// Whether `word` names a block: `B`, in either case, and two digits.
fn is_block(word: &str) -> bool {
    match word.as_bytes() {
        [b, tens, ones] => {
            b.eq_ignore_ascii_case(&b'B') && tens.is_ascii_digit() && ones.is_ascii_digit()
        }
        _ => false,
    }
}

/// The program: the module doc. It gives its exit code.
pub fn main(words: &[String]) -> i32 {
    let words = match read(words) {
        Ok(words) => words,
        Err(why) => {
            eprintln!("hive-nodes-check: {why}\n{USAGE}");
            return 2;
        }
    };
    go(words).unwrap_or_else(|why| {
        eprintln!("hive-nodes-check: {why}");
        1
    })
}

/// The home of Hive: `HIVE_HOME`, or `.hive` in the home folder of the user.
fn home() -> Result<PathBuf, String> {
    if let Some(home) = std::env::var_os("HIVE_HOME").filter(|home| !home.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    ["USERPROFILE", "HOME"]
        .iter()
        .find_map(|key| std::env::var_os(key).filter(|value| !value.is_empty()))
        .map(|folder| PathBuf::from(folder).join(".hive"))
        .ok_or_else(|| "no home folder of the user is known: set HIVE_HOME".to_owned())
}

/// Runs the check that the words ask, and gives the exit code.
fn go(words: Words) -> Result<i32, String> {
    if words.cells.is_empty() {
        println!("the block names no cell: nothing to check");
        return Ok(0);
    }
    let home = home()?;
    let file = words.landscape.unwrap_or_else(|| Landscape::file_of(&home));
    let landscape = Landscape::read(&file).map_err(|why| format!("the landscape: {why}"))?;
    let repository = std::env::current_dir().map_err(|why| why.to_string())?;
    // The names of the landscape and of this computer: the carrier gave no list yet.
    let told = |failure: &Failure| {
        failure_told(
            failure,
            Names::of(&landscape, &[], &repository).ok().as_ref(),
        )
    };
    let carrier = Roomler::of(&landscape.carrier)
        .map_err(|failure| format!("the carrier: {}", told(&failure)))?;
    let devices = carrier
        .devices()
        .map_err(|failure| format!("the carrier did not list its nodes: {}", told(&failure)))?;
    let release =
        Release::fetch(&words.release).map_err(|why| release_failure(&words.release, &why))?;
    let (folder, run) = check::next_folder(&home).map_err(|why| why.to_string())?;
    let asked = Asked {
        landscape: landscape.clone(),
        release,
        cells: words.cells,
        nodes: words.nodes,
        side_by_side: words.side_by_side,
        run,
    };
    let results = check::run_on(&carrier, &devices, &asked, &pause_between_tries)?;
    let devices = carrier
        .devices()
        .map_err(|failure| format!("the carrier's list: {}", told(&failure)))?;
    let names =
        Names::of(&asked.landscape, &devices, &repository).map_err(|why| why.to_string())?;
    let findings =
        check::write(&folder, &results, &asked.cells, &names).map_err(|why| why.to_string())?;
    println!("the results are in {}", folder.display());
    if !findings.is_empty() {
        for finding in &findings {
            eprintln!("the table, line {}: {}", finding.line, finding.rule);
        }
        return Ok(3);
    }
    let table = std::fs::read_to_string(folder.join(TABLE)).map_err(|why| why.to_string())?;
    println!("{table}");
    println!("{}", last_line(&results, &asked.cells));
    Ok(check::exit_code(&results, &asked.cells))
}
