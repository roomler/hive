//! `hive import transcripts <dir>` and `hive import check <dir>`.
//!
//! `transcripts` adds the folder to the list that the daemon follows ([`super::folders`]) and shows
//! the progress of its import: it reads the events `import.progressed` of the log through the API
//! (`GET /v1/events?kind=import.progressed`), and prints, for the transcripts of the folder, how
//! many are read to their end, how many lines were read and how many were skipped. It ends when
//! every transcript that the walk found is read to its end, or at once with `--no-wait`. It may be
//! run again at any time: a second run adds nothing to the list and shows where the import stands.
//! It imports everything under the folder that it is pointed at, whatever its age.
//!
//! `check` reads every transcript under the folder itself, or the one transcript that it is pointed
//! at, with no daemon and no log, and prints for each shape of line and version how many lines the
//! importer read, passed over or did not know, how many are no line at all, and the share of the
//! lines skipped (`hive_claude::transcript::census`). It reads each file in parts, as the follower
//! does, and holds at most one line of [`super::follow::LINE_MOST`] bytes: a longer line is no
//! line, as the follower passes it over. It ends with the code 1 where that share is 0.5 % or more,
//! so a script can hold a corpus to it, and with 2 where the folder cannot be read. It prints
//! shapes and counts, never what a line holds, and a shape in the form that a canary parses: each
//! part of it 1 to 64 characters of `[A-Za-z0-9_.:-]` ([`shape_text`]).
//!
//! `hive import archive <kind> <dir>` shows what the import of an archive of a tool that Hive replaces
//! would take, and writes nothing ([`super::archive::preview`]).
//!
//! `hive import` is a group of the table of the commands ([`COMMAND`]): the command line runs
//! `transcripts`, `check` and `archive` through it, and each reads its own words here ([`run`]).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_claude::transcript::{self, Census, Counting};

use super::follow::{BOUNDS, Bounds, Files};
use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};

/// What the command line prints where it does not know the words after `import`.
pub const USAGE: &str = "usage: hive import transcripts <dir> [--no-wait] | hive import check <dir> | hive import archive <kind> <dir>\n";

/// `hive import` in the table of the commands (`crate::cli::COMMANDS`): a group of `transcripts`,
/// `check` and `archive`, each of which reads its own words in [`run`].
pub const COMMAND: Command = Command {
    name: "import",
    phase: 1,
    block: "B13",
    kind: Kind::Local,
    about: "Reads the transcripts of past sessions into the log.",
    words: &[],
    clashes: &[],
    subcommands: &[TRANSCRIPTS, CHECK, ARCHIVE],
    run: Run::Group,
};

/// `hive import transcripts`, which reads its words in [`run`]: its line passes them on.
const TRANSCRIPTS: Command = Command {
    name: "transcripts",
    phase: 1,
    block: "B13",
    kind: Kind::Local,
    about: "Adds a folder to the import, and shows how far it is read.",
    words: &[
        Word {
            name: "<dir>",
            value: Value::Path,
            many: false,
            required: true,
            about: "The folder of the transcripts, read whatever their age.",
        },
        Word {
            name: "--no-wait",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Shows where the import stands, and ends at once.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(transcripts_passed),
};

/// `hive import check`, which reads its words in [`run`]: its line passes them on.
const CHECK: Command = Command {
    name: "check",
    phase: 1,
    block: "B13",
    kind: Kind::Local,
    about: "Counts the lines of transcripts by shape, and those skipped.",
    words: &[Word {
        name: "<dir>",
        value: Value::Path,
        many: false,
        required: true,
        about: "A folder of transcripts, or one transcript.",
    }],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(check_passed),
};

/// `hive import archive`, which reads its words in [`run`]: its line passes them on.
const ARCHIVE: Command = Command {
    name: "archive",
    phase: 2,
    block: "B39",
    kind: Kind::Local,
    about: "Shows what an old tool's archive holds, and imports nothing.",
    words: &[
        Word {
            name: "<kind>",
            value: Value::OneOf(&super::archive::preview::KINDS),
            many: false,
            required: true,
            about: "What the folder is the archive of.",
        },
        Word {
            name: "<dir>",
            value: Value::Path,
            many: false,
            required: true,
            about: "The folder of the archive.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(archive_passed),
};

/// `hive import transcripts` with the words after `transcripts`.
fn transcripts_passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    passed("transcripts", home, words, streams)
}

/// `hive import check` with the words after `check`.
fn check_passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    passed("check", home, words, streams)
}

/// `hive import archive` with the words after `archive`.
fn archive_passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    passed("archive", home, words, streams)
}

/// [`run`] with `name`, the command under `import`, before the words after it.
fn passed(name: &str, home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    let words: Vec<&str> = std::iter::once(name).chain(words.iter().copied()).collect();
    run(home, &words, streams.output, streams.errors)
}

/// The share of skipped lines, in millionths, at and above which `check` fails: 0.5 %.
pub const SKIPPED_MOST: u64 = 5_000;

/// Runs `hive import` with the words after it, in the home `home`.
pub fn run(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    match words {
        ["transcripts", folder] => super::progress::transcripts(
            home,
            hive_claude::adapter::HARNESS,
            Path::new(folder),
            true,
            output,
            errors,
        ),
        ["transcripts", folder, "--no-wait"] => super::progress::transcripts(
            home,
            hive_claude::adapter::HARNESS,
            Path::new(folder),
            false,
            output,
            errors,
        ),
        ["check", folder] => check(Path::new(folder), output, errors),
        ["archive", kind, folder] => {
            let homes = super::archive::homes(home);
            super::archive::preview::run(home, &homes, kind, Path::new(folder), output, errors)
        }
        _ => {
            let _ = errors.write_all(USAGE.as_bytes());
            ExitCode::from(2)
        }
    }
}

/// `hive import check <dir>`: the census of every transcript under the folder, or of the one
/// transcript that it names, printed by shape and version, and the code 1 where the share of the
/// lines skipped is [`SKIPPED_MOST`] or more.
fn check(folder: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    let files: Vec<PathBuf> = if folder.is_file() {
        vec![folder.to_path_buf()]
    } else {
        match super::walk::every(folder) {
            Ok(walked) => {
                for unread in walked.unread {
                    let _ = writeln!(errors, "a folder could not be read: {}", unread.display());
                }
                walked.found.into_iter().map(|(path, _)| path).collect()
            }
            Err(error) => {
                let _ = writeln!(errors, "{}: {error}", folder.display());
                return ExitCode::from(2);
            }
        }
    };
    let mut census = Census::default();
    let mut read = 0_u64;
    for path in &files {
        match census_within(&super::follow::System, path, BOUNDS) {
            Ok(one) => {
                census.add(&one);
                read += 1;
            }
            Err(error) => {
                let _ = writeln!(errors, "{}: {error}", path.display());
            }
        }
    }
    let _ = output.write_all(report(read, &census).as_bytes());
    if census.skipped_millionths() >= SKIPPED_MOST {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The census of the transcript at `path`, read in parts of `bounds.part` bytes: what
/// [`transcript::census`] gives of the whole file, but that a line longer than `bounds.line` bytes
/// is no line, and that no more than one such line is held at once.
pub fn census_within(files: &dyn Files, path: &Path, bounds: Bounds) -> io::Result<Census> {
    let bounds = bounds.held();
    let mut counting = Counting::default();
    let mut line: Vec<u8> = Vec::new();
    let mut too_long = false;
    let mut at = 0_u64;
    loop {
        let part = files.read_at(path, at, bounds.part)?;
        at = at.saturating_add(part.len() as u64);
        for piece in part.split_inclusive(|byte| *byte == b'\n') {
            let (bytes, ended) = match piece.strip_suffix(b"\n") {
                Some(bytes) => (bytes, true),
                None => (piece, false),
            };
            if !too_long && line.len().saturating_add(bytes.len()) > bounds.line {
                too_long = true;
                line = Vec::new();
            }
            if !too_long {
                line.extend_from_slice(bytes);
            }
            if ended {
                if too_long {
                    counting.too_long();
                } else {
                    counting.line(&line);
                }
                line.clear();
                too_long = false;
            }
        }
        if part.len() < bounds.part {
            break;
        }
    }
    if too_long {
        counting.too_long();
    } else {
        counting.line(&line);
    }
    Ok(counting.census)
}

/// A part of a shape as `check` prints it, in the form of a part of a shape that a canary parses:
/// every character outside `[A-Za-z0-9_.:-]` is `_`, at most 64 of them are printed, and an empty
/// part is `_`.
pub fn shape_text(part: &str) -> String {
    let text: String = part
        .chars()
        .map(|character| match character {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '_' | '.' | ':' | '-' => character,
            _ => '_',
        })
        .take(64)
        .collect();
    if text.is_empty() {
        "_".to_owned()
    } else {
        text
    }
}

/// What `check` prints of a census of `transcripts` transcripts: a line for each shape and version
/// with what the importer does with it and how many lines, the lines that are no line, and the
/// share skipped. A shape is printed as [`shape_text`] gives each of its parts.
pub fn report(transcripts: u64, census: &Census) -> String {
    let shape = |shape: &transcript::line::Shape| {
        let kind = shape_text(&shape.kind);
        match &shape.subtype {
            Some(subtype) => format!("{kind}/{}", shape_text(subtype)),
            None => kind,
        }
    };
    let version = |version: &Option<hive_adapter::HarnessVersion>| {
        version
            .as_ref()
            .map_or_else(|| String::from("-"), |version| version.as_str().to_owned())
    };
    let mut text = format!("transcripts read: {transcripts}, lines: {}\n", census.lines);
    let rows = census
        .known
        .iter()
        .map(|((one, at), (known, count))| (*known, one, at, count))
        .chain(
            census
                .unknown
                .iter()
                .map(|((one, at), count)| (transcript::probe::Known::Unknown, one, at, count)),
        );
    for (known, one, at, count) in rows {
        let what = match known {
            transcript::probe::Known::Read => "read",
            transcript::probe::Known::Passed => "passed",
            transcript::probe::Known::Unknown => "unknown",
        };
        text.push_str(&format!(
            "{what:<8} {:<32} {:<12} {count}\n",
            shape(one),
            version(at)
        ));
    }
    if census.unreadable > 0 {
        text.push_str(&format!("{:<54} {}\n", "no line", census.unreadable));
    }
    let skipped = census.unreadable + census.unknown.values().sum::<u64>();
    let share = census.skipped_millionths();
    text.push_str(&format!(
        "skipped {skipped} of {} lines: {}.{:02} %",
        census.lines,
        share / 10_000,
        share % 10_000 / 100
    ));
    if share >= SKIPPED_MOST {
        text.push_str(", at or above 0.50 %: give each shape that is not known a ticket");
    }
    text.push('\n');
    text
}

#[cfg(test)]
mod check_tests {
    use super::*;

    /// An invented transcript of 2.1.332: lines of shapes that the importer reads and passes over.
    const KNOWN: &str = concat!(
        r#"{"type":"permission-mode","permissionMode":"default","sessionId":"s-1"}"#,
        "\n",
        r#"{"type":"user","promptId":"p-1","message":{"role":"user","content":"a question"},"sessionId":"s-1","cwd":"/work","timestamp":"2030-01-07T08:00:00.000Z","version":"2.1.332"}"#,
        "\n",
        r#"{"type":"ai-title","aiTitle":"a title","sessionId":"s-1"}"#,
        "\n",
    );

    /// A line of a shape that no release wrote.
    const UNKNOWN: &str = r#"{"type":"system","subtype":"a_new_note","sessionId":"s-1"}"#;

    fn checked(path: &Path) -> (ExitCode, String, String) {
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = run(
            Path::new("home"),
            &["check", path.to_str().unwrap()],
            &mut output,
            &mut errors,
        );
        (
            code,
            String::from_utf8(output).unwrap(),
            String::from_utf8(errors).unwrap(),
        )
    }

    /// A scratch folder of the test, which it removes after.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("hive-check-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_corpus_of_one_unknown_shape_fails_the_check() {
        let scratch = Scratch::new("unknown");
        let known = scratch.0.join("known.jsonl");
        std::fs::write(&known, KNOWN).unwrap();
        let (code, printed, errors) = checked(&known);
        assert_eq!(code, ExitCode::SUCCESS, "{printed}{errors}");
        assert_eq!(
            printed,
            concat!(
                "transcripts read: 1, lines: 3\n",
                "passed   ai-title                         2.1.332      1\n",
                "read     permission-mode                  -            1\n",
                "read     user                             2.1.332      1\n",
                "skipped 0 of 3 lines: 0.00 %\n",
            )
        );
        let one = scratch.0.join("one.jsonl");
        std::fs::write(&one, format!("{KNOWN}{UNKNOWN}\n")).unwrap();
        let (code, printed, _) = checked(&one);
        assert_eq!(code, ExitCode::FAILURE, "{printed}");
        assert!(
            printed.contains("unknown  system/a_new_note                2.1.332      1\n"),
            "{printed}"
        );
        assert!(
            printed.ends_with("skipped 1 of 4 lines: 25.00 %, at or above 0.50 %: give each shape that is not known a ticket\n"),
            "{printed}"
        );
        for text in ["a question", "a title", "/work", "p-1", "s-1"] {
            assert!(!printed.contains(text), "{text} was printed: {printed}");
        }
    }

    /// Whether `text` is a shape in the form that a canary parses (B24's D13):
    /// `^[A-Za-z0-9_.:-]{1,64}(/[A-Za-z0-9_.:-]{1,64})?$`.
    fn in_the_form(text: &str) -> bool {
        let part = |part: &str| {
            (1..=64).contains(&part.chars().count())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
        };
        let mut parts = text.splitn(2, '/');
        parts.next().is_some_and(part) && parts.next().is_none_or(part)
    }

    /// D28, finding 11 of the review. A shape of any characters, of any length, is printed in the
    /// form that a canary parses, and the line of it keeps the columns that the canary splits.
    #[test]
    fn a_shape_of_any_characters_is_printed_in_the_form_of_a_canary() {
        let scratch = Scratch::new("shapes");
        let long = "k".repeat(100);
        let odd = [
            r#"{"type":"a kind with spaces","sessionId":"s-1"}"#.to_owned(),
            r#"{"type":"système","subtype":"a/b\\tc","sessionId":"s-1"}"#.to_owned(),
            format!(r#"{{"type":"{long}","subtype":"","sessionId":"s-1"}}"#),
            r#"{"type":"","sessionId":"s-1"}"#.to_owned(),
        ];
        let path = scratch.0.join("odd.jsonl");
        std::fs::write(&path, format!("{}\n", odd.join("\n"))).unwrap();
        let (_, printed, _) = checked(&path);
        let mut shapes = 0;
        for line in printed.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if let [
                what @ ("read" | "passed" | "unknown"),
                shape,
                version,
                count,
            ] = words[..]
            {
                assert!(in_the_form(shape), "{what} {shape}: {printed}");
                assert!(
                    !version.is_empty() && count.parse::<u64>().is_ok(),
                    "{line}"
                );
                shapes += 1;
            }
        }
        assert!(shapes >= 3, "{printed}");
        assert!(
            printed.contains(&format!("{}/_ ", "k".repeat(64))),
            "{printed}"
        );
        assert!(!printed.contains(&"k".repeat(65)), "{printed}");
        for part in ["", "a kind", "a/b", "système", "\u{0}", &long] {
            assert!(in_the_form(&shape_text(part)), "{part:?}");
        }
        assert!(!in_the_form("a kind") && !in_the_form("") && !in_the_form(&long));
    }

    /// The bytes of a file in memory, which record the most bytes that a read asked for.
    struct Counted {
        bytes: Vec<u8>,
        most: std::cell::Cell<usize>,
    }

    impl Files for Counted {
        fn length(&self, _: &Path) -> io::Result<Option<u64>> {
            Ok(Some(self.bytes.len() as u64))
        }

        fn read_at(&self, _: &Path, from: u64, most: usize) -> io::Result<Vec<u8>> {
            self.most.set(self.most.get().max(most));
            let from = usize::try_from(from)
                .unwrap_or(usize::MAX)
                .min(self.bytes.len());
            let to = from.saturating_add(most).min(self.bytes.len());
            Ok(self.bytes[from..to].to_vec())
        }
    }

    /// D28, finding 10 of the review. The check reads a file in parts and never asks for more than
    /// a part; a line longer than a line may be is no line, as the follower passes it over; and
    /// what it counts of the other lines is what the census of the whole file counts.
    #[test]
    fn the_check_reads_a_file_in_parts_with_a_bound_on_a_line() {
        let bounds = Bounds {
            part: 16,
            lines: usize::MAX,
            line: 300,
            head: 16,
        };
        assert!(KNOWN.lines().all(|line| line.len() < bounds.line));
        let long = format!(r#"{{"type":"user","note":"{}"}}"#, "x".repeat(1000));
        let text = format!("{KNOWN}{long}\n{KNOWN}{long}");
        let files = Counted {
            bytes: text.clone().into_bytes(),
            most: std::cell::Cell::new(0),
        };
        let census = census_within(&files, Path::new("t.jsonl"), bounds).unwrap();
        assert_eq!(files.most.get(), bounds.part);
        let whole = transcript::census(format!("{KNOWN}{KNOWN}").as_bytes());
        assert_eq!(census.lines, whole.lines + 2);
        assert_eq!(census.unreadable, whole.unreadable + 2);
        assert_eq!((census.read, census.passed), (whole.read, whole.passed));
        assert_eq!(census.known, whole.known);
        // Within the bounds of the node, a file gives what its census gives, in parts of any size.
        for part in [1, 7, 64, 4096] {
            let files = Counted {
                bytes: text.clone().into_bytes(),
                most: std::cell::Cell::new(0),
            };
            let wide = Bounds {
                part,
                lines: usize::MAX,
                line: 4096,
                head: 1,
            };
            assert_eq!(
                census_within(&files, Path::new("t.jsonl"), wide).unwrap(),
                transcript::census(text.as_bytes()),
                "{part}"
            );
        }
    }

    #[test]
    fn the_check_fails_at_half_a_percent_and_passes_below() {
        let lines = |known: u64, unknown: u64| Census {
            lines: known + unknown,
            read: known,
            unreadable: unknown,
            ..Census::default()
        };
        assert_eq!(lines(199, 1).skipped_millionths(), SKIPPED_MOST);
        assert!(report(1, &lines(199, 1)).contains("0.50 %, at or above"));
        assert_eq!(lines(200, 1).skipped_millionths(), 4_975);
        assert!(!report(1, &lines(200, 1)).contains("at or above"));
        assert!(report(1, &lines(200, 1)).contains("no line"));
    }

    #[test]
    fn every_recorded_transcript_of_the_adapter_passes_the_check() {
        fn transcripts(folder: &Path, found: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    transcripts(&path, found);
                } else if path
                    .file_name()
                    .is_some_and(|name| name == "transcript.jsonl")
                {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        transcripts(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../hive-claude/fixtures/transcripts"),
            &mut found,
        );
        assert!(found.len() >= 10, "{found:?}");
        for path in found {
            let (code, printed, errors) = checked(&path);
            assert_eq!(
                code,
                ExitCode::SUCCESS,
                "{}: {printed}{errors}",
                path.display()
            );
            assert!(
                printed.contains(": 0.00 %"),
                "{}: {printed}",
                path.display()
            );
        }
    }

    /// D62. `hive import` is a group of the table of the commands: the command line runs `check`
    /// and `transcripts` through it with the words after their names, as [`run`] does, and
    /// `transcripts` with no folder ends with the code 2 and the usage.
    #[test]
    fn hive_import_runs_through_the_table_of_the_commands() {
        use crate::cli::out::Style;

        let scratch = Scratch::new("table");
        let known = scratch.0.join("known.jsonl");
        std::fs::write(&known, KNOWN).unwrap();
        let through = |words: &[&str]| {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = crate::cli::run_with(
                crate::cli::COMMANDS,
                words,
                Some(PathBuf::from("home")),
                &|| Style::PLAIN,
                &mut Streams {
                    input: &mut io::empty(),
                    output: &mut output,
                    errors: &mut errors,
                },
            );
            (
                code,
                String::from_utf8(output).unwrap(),
                String::from_utf8(errors).unwrap(),
            )
        };
        let (code, printed, errors) = checked(&known);
        assert_eq!(code, ExitCode::SUCCESS, "{printed}{errors}");
        assert_eq!(
            through(&["import", "check", known.to_str().unwrap()]),
            (code, printed, errors)
        );
        assert_eq!(
            through(&["import", "transcripts"]),
            (ExitCode::from(2), String::new(), USAGE.to_owned())
        );
    }

    #[test]
    fn a_folder_of_transcripts_is_checked_whole() {
        let scratch = Scratch::new("folder");
        let session = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";
        let project = scratch.0.join("-work-shop");
        let workers = project.join(session).join("subagents");
        std::fs::create_dir_all(&workers).unwrap();
        std::fs::write(project.join(format!("{session}.jsonl")), KNOWN).unwrap();
        std::fs::write(
            workers.join("agent-a3e81c0d29f4b6a71.jsonl"),
            format!("{UNKNOWN}\n"),
        )
        .unwrap();
        std::fs::write(project.join("notes.md"), "no transcript\n").unwrap();
        let (code, printed, errors) = checked(&scratch.0);
        assert_eq!(code, ExitCode::FAILURE, "{printed}{errors}");
        assert!(
            printed.starts_with("transcripts read: 2, lines: 4\n"),
            "{printed}"
        );
        let (code, _, errors) = checked(&scratch.0.join("gone"));
        assert_eq!(code, ExitCode::from(2), "{errors}");
    }
}
