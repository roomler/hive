//! The page that says how to install a release, `docs/install.md`, held to the program, so that a
//! command that the page names is one that a person can run.
//!
//! Each block of commands says what it is in the info string of its fence, after the language:
//! `sh linux unpack`, or `sh every` for a block of every system. Two things hold the page:
//!
//! - on every machine, each command of `hive` on the page is one of the table of the command line,
//!   with each of its words;
//! - in the check of a release ([`super::install`]), on a fresh runner, the archive is unpacked and
//!   the program set up by the lines of the page for the system, and the blocks of every system run
//!   after that, each of which must end with 0.
//!
//! The test of the page beside the scripts of the release (`tools/release/page.test.mjs`) holds the
//! names of the archives, their checksums and the README of an archive.

use std::path::Path;
use std::process::Command as Child;

use hive::cli::COMMANDS;
use hive::cli::words::Command;

/// The page, from the folder of this crate.
const PAGE: &str = "../../docs/install.md";

/// The blocks of commands of the page: the words of the fence after the language, and the lines.
fn blocks() -> Vec<(String, Vec<String>)> {
    let page = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE))
        .unwrap_or_else(|why| panic!("{PAGE}: {why}"));
    let mut blocks = Vec::new();
    let mut open: Option<(String, Vec<String>)> = None;
    for line in page.lines() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(info)) => {
                let words = info.split_once(' ').map_or("", |(_, words)| words);
                open = Some((words.to_owned(), Vec::new()));
            }
            (Some(_), Some(_)) => blocks.extend(open.take()),
            (Some((_, lines)), None) => lines.push(line.to_owned()),
            (None, None) => {}
        }
    }
    blocks
}

/// The lines of the blocks of the page with these words.
pub(super) fn lines(words: &str) -> Vec<String> {
    let found: Vec<String> = blocks()
        .into_iter()
        .filter(|(named, _)| named == words)
        .flat_map(|(_, lines)| lines)
        .collect();
    assert!(!found.is_empty(), "{PAGE} holds a block {words:?}");
    found
}

/// The name of this system on the page.
pub(super) fn system() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// The lines of the page that name the version and the archive, for the version `version`.
pub(super) fn variables(version: &str) -> Vec<String> {
    let named = |line: &str| {
        let (name, _) = line.split_once('=')?;
        let name = name.trim_end().trim_start_matches('$');
        (!name.is_empty() && name.chars().all(char::is_alphanumeric)).then(|| name.to_owned())
    };
    lines(&format!("{} get", system()))
        .into_iter()
        .filter_map(|line| match named(&line)?.as_str() {
            "version" if cfg!(windows) => Some(format!("$version = '{version}'")),
            "version" => Some(format!("version={version}")),
            _ => Some(line),
        })
        .collect()
}

/// A child that runs these lines in the shell that the page names for this system, and ends at the
/// first that fails.
pub(super) fn shell(lines: &[String]) -> Child {
    if cfg!(windows) {
        // A cmdlet that fails ends the run, and so does a program that ends with another code
        // than 0.
        let mut script = vec!["$ErrorActionPreference = 'Stop'".to_owned()];
        for line in lines {
            script.push(line.clone());
            script.push("if ($LASTEXITCODE) { exit $LASTEXITCODE }".to_owned());
        }
        let mut child = Child::new("powershell");
        child
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(script.join("\n"))
            // The modules of another PowerShell do not load in this one.
            .env_remove("PSModulePath");
        child
    } else {
        let mut child = Child::new("sh");
        child.arg("-ec").arg(lines.join("\n"));
        child
    }
}

/// The command of the table that the words name, and the words after its name.
fn command<'w>(words: &'w [&'w str]) -> Option<(&'static Command, &'w [&'w str])> {
    let (name, mut rest) = words.split_first()?;
    let mut found = COMMANDS.iter().find(|command| command.name == *name)?;
    while let Some(under) = rest
        .first()
        .and_then(|name| found.subcommands.iter().find(|under| under.name == *name))
    {
        found = under;
        rest = &rest[1..];
    }
    Some((found, rest))
}

#[test]
fn each_command_of_the_page_is_one_of_the_program_with_each_of_its_words() {
    let mut read = 0;
    for (block, lines) in blocks() {
        for line in lines {
            let words: Vec<&str> = line.split_whitespace().collect();
            let Some(("hive" | "./hive" | ".\\hive.exe", words)) =
                words.split_first().map(|(first, rest)| (*first, rest))
            else {
                continue;
            };
            read += 1;
            let (command, rest) =
                command(words).unwrap_or_else(|| panic!("{block}: the program has no {line}"));
            for word in rest {
                assert!(
                    command.words.iter().any(|known| known.name == *word),
                    "{block}: {line}: hive {} takes no {word}",
                    command.name
                );
            }
        }
    }
    assert!(
        read >= 8,
        "the page names the commands of the program: {read}"
    );
}

#[test]
fn the_lines_of_the_page_run_and_stop_at_the_first_that_fails() {
    let version = variables("9.9.9");
    assert!(version[0].contains("9.9.9"), "{version:?}");
    let print = if cfg!(windows) {
        "Write-Output $archive"
    } else {
        "echo \"$archive\""
    };
    let ran = |lines: &[&str]| {
        let mut all = version.clone();
        all.extend(lines.iter().map(|line| (*line).to_owned()));
        shell(&all).output().expect("the shell runs")
    };
    let named = ran(&[print]);
    let text = String::from_utf8_lossy(&named.stdout).into_owned();
    assert!(named.status.success(), "{named:?}");
    assert!(text.starts_with("hive-9.9.9-"), "{text}");
    let failed = ran(&["cd no-such-folder", print]);
    assert!(!failed.status.success(), "{failed:?}");
    assert!(failed.stdout.is_empty(), "{failed:?}");
}
