//! The stored output of every command of a look for every golden log: in text at every checkpoint,
//! and in JSON at the last.
//!
//! For each golden log the mock server of the kit serves the log held, and releases it to each
//! checkpoint in turn. Every command line of [`LINES`] runs against it through the dispatcher of
//! the binary ([`hive::cli::run_with`]), in this process and with the style of a pipe: as text at
//! every checkpoint, and with `--json` at the last checkpoint of the log, where its JSON holds the
//! most. What a log gives stands in two files, `<log>.txt` and `<log>.json` under
//! `crates/hive/fixtures/cli/`, each checkpoint under a line `== after <n> ==` and each command
//! line under a line `-- hive <words> (<code>)`, with what it wrote on its standard error after
//! it, each line marked `! `. The files are held with `hold::snapshot`: a person reads them to see
//! what each command shows, and writes them anew on purpose with `HIVE_SNAPSHOT=write`. The JSON
//! of a command is an answer of the API as the daemon gave it, which the mock's own tests hold at
//! every checkpoint, so one checkpoint of each log is enough to hold what the command prints of
//! it. The logs run side by side, each with its own server and home.
//!
//! The snapshots run against the mock, whose views are the golden views that the daemon of this
//! build answers at every checkpoint of every golden log (`tests/daemon/examples.rs` of block B14).
//! The looks run against the daemon itself in `daemon.rs` and `totals.rs`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use hive::cli::out::Style;
use hive::cli::out::text::{WIDTH, width_of};
use hive::cli::words::{Kind, Streams};
use hive::cli::{COMMANDS, run_with};
use hive_testkit::golden::hold;
use hive_testkit::mock_api::golden::GoldenLog;
use hive_testkit::mock_api::logs as mock_logs;
use hive_testkit::runner::server::{Mock, Server as _};

/// The command lines of the snapshots: every look of the table, and the words that show more of
/// some of them. Each runs as text, and with `--json` but where its words clash with it.
pub const LINES: &[&str] = &[
    "status",
    "inbox",
    "runs",
    "runs --live",
    "tree",
    "tree --mermaid",
    "sessions",
    "events",
    "cost",
    "cost --by tier",
    "cost --by project,role,day",
    "accounts",
    "cache",
];

/// The words that clash with `--json`.
pub const NOT_JSON: &[&str] = &["--mermaid"];

/// The golden logs: the kit's, by name, then the seed log of the mock server.
pub fn logs() -> Vec<(String, PathBuf)> {
    let kit = hive_testkit::golden::logs();
    let mut logs: Vec<(String, PathBuf)> = std::fs::read_dir(&kit)
        .unwrap_or_else(|why| {
            panic!(
                "the folder {} of the golden logs reads: {why}",
                kit.display()
            )
        })
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    logs.sort();
    logs.push(("seed".to_owned(), mock_logs().join("seed")));
    logs
}

/// The checkpoints of every golden log, as the logs hold them: what a test that plays each log at
/// each of its checkpoints plays, whatever logs the kit holds.
pub fn checkpoints_of_the_logs() -> usize {
    logs()
        .iter()
        .map(|(name, folder)| {
            GoldenLog::read(folder)
                .unwrap_or_else(|why| panic!("the golden log {name} reads: {why:?}"))
                .views
                .checkpoints
                .len()
        })
        .sum()
}

/// The folder of the snapshots, and of the completions in a folder of their own.
fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("cli")
}

/// The folder of the completions of the four shells, in the folder of the snapshots.
const COMPLETIONS: &str = "completions";

/// The file that holds the snapshots of a log, `txt` or `json`.
fn fixture(log: &str, ending: &str) -> PathBuf {
    fixtures().join(format!("{log}.{ending}"))
}

/// The mock server on the log in `folder`, held where `hold` says.
pub fn serve(folder: &Path, hold: bool) -> Mock {
    Mock::start(folder.to_path_buf(), |options| {
        options.hold = hold;
        options.request = Duration::from_secs(5);
    })
    .unwrap_or_else(|why| panic!("the mock server starts on {}: {why:?}", folder.display()))
}

/// What a command line did in the home `home`: its code, its standard output and its standard
/// error.
pub fn ran(home: &Path, words: &[&str]) -> (u8, String, String) {
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let code = run_with(
        COMMANDS,
        words,
        Some(home.to_owned()),
        &|| Style::PLAIN,
        &mut Streams {
            input: &mut std::io::empty(),
            output: &mut output,
            errors: &mut errors,
        },
    );
    let number = (0..=u8::MAX)
        .find(|number| ExitCode::from(*number) == code)
        .expect("a code of a byte");
    (
        number,
        String::from_utf8(output).expect("the output is UTF-8"),
        String::from_utf8(errors).expect("the standard error is UTF-8"),
    )
}

/// One command line in the snapshot: its head, its output, and its standard error marked.
fn section(words: &[&str], (code, output, errors): &(u8, String, String)) -> String {
    let mut text = format!("-- hive {} ({code})\n", words.join(" "));
    text.push_str(output);
    for line in errors.lines() {
        text.push_str("! ");
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// What is wrong with the text that a command printed: a line past 80 columns, a line that ends
/// with a space or a carriage return, or a character that moves a terminal.
fn faults_of_text(words: &[&str], output: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for line in output.lines() {
        if width_of(line) > WIDTH {
            faults.push(format!(
                "hive {}: {} columns: {line:?}",
                words.join(" "),
                width_of(line)
            ));
        }
        if line.trim_end() != line || line.chars().any(char::is_control) {
            faults.push(format!("hive {}: {line:?}", words.join(" ")));
        }
    }
    faults
}

#[test]
fn every_look_of_the_table_has_a_line_of_the_snapshots() {
    for command in COMMANDS.iter().filter(|command| command.kind == Kind::Look) {
        assert!(
            LINES
                .iter()
                .any(|line| line.split_whitespace().next() == Some(command.name)),
            "hive {} has no snapshot",
            command.name
        );
    }
}

/// The snapshots of one log, held: what failed, and at how many checkpoints they were taken.
fn snapshots_of(name: &str, folder: &Path) -> (Vec<String>, usize) {
    let log = GoldenLog::read(folder)
        .unwrap_or_else(|why| panic!("the golden log {name} reads: {why:?}"));
    let server = serve(folder, true);
    let mut failures = Vec::new();
    let (mut text, mut json) = (String::new(), String::new());
    let checkpoints = &log.views.checkpoints;
    let mut taken = 0;
    for (at, checkpoint) in checkpoints.iter().enumerate() {
        taken += 1;
        server.api.release(checkpoint.after);
        let head = format!("== after {} ==\n", checkpoint.after);
        text.push_str(&head);
        for line in LINES {
            let words: Vec<&str> = line.split_whitespace().collect();
            let shown = ran(server.home(), &words);
            failures.extend(faults_of_text(&words, &shown.1));
            text.push_str(&section(&words, &shown));
        }
        if at + 1 < checkpoints.len() {
            continue;
        }
        json.push_str(&head);
        for line in LINES {
            let mut words: Vec<&str> = line.split_whitespace().collect();
            if words.iter().any(|word| NOT_JSON.contains(word)) {
                continue;
            }
            words.push("--json");
            let printed = ran(server.home(), &words);
            for line in printed.1.lines() {
                if !line.is_ascii() || serde_json::from_str::<serde_json::Value>(line).is_err() {
                    failures.push(format!(
                        "hive {}: {line:?} is no line of ASCII JSON",
                        words.join(" ")
                    ));
                }
            }
            json.push_str(&section(&words, &printed));
        }
    }
    drop(server);
    for (ending, held) in [("txt", &text), ("json", &json)] {
        if let Err(why) = hold::snapshot(&fixture(name, ending), held) {
            failures.push(why.to_string());
        }
    }
    (failures, taken)
}

#[test]
fn every_command_has_a_snapshot_of_text_and_json_for_every_golden_log() {
    let logs = logs();
    let held: Vec<(Vec<String>, usize)> = std::thread::scope(|scope| {
        let runs: Vec<_> = logs
            .iter()
            .map(|(name, folder)| scope.spawn(move || snapshots_of(name, folder)))
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("the snapshots of a log are taken"))
            .collect()
    });
    let failures: Vec<String> = held
        .iter()
        .flat_map(|(failures, _)| failures.clone())
        .collect();
    let checkpoints: usize = held.iter().map(|(_, checkpoints)| checkpoints).sum();
    assert!(
        failures.is_empty(),
        "{} snapshots or lines of the command line differ from what they should be:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(
        checkpoints,
        checkpoints_of_the_logs(),
        "the snapshots are taken at every checkpoint of every log of the kit and of the seed log"
    );
}

#[test]
fn every_log_of_the_kit_has_its_snapshots_and_no_snapshot_names_another() {
    let logs: Vec<String> = logs().into_iter().map(|(name, _)| name).collect();
    let folder = fixtures();
    let mut found = Vec::new();
    let mut strays = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap_or_else(|why| {
        panic!(
            "the folder {} of the snapshots reads: {why}",
            folder.display()
        )
    }) {
        let entry = entry.expect("an entry of the folder of the snapshots reads");
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == COMPLETIONS && entry.path().is_dir() {
            continue;
        }
        let named = ["txt", "json"].into_iter().find_map(|ending| {
            name.strip_suffix(&format!(".{ending}"))
                .filter(|log| logs.iter().any(|known| known == log))
                .map(|log| (log.to_owned(), ending))
        });
        match named {
            Some(snapshot) => found.push(snapshot),
            None => strays.push(name),
        }
    }
    assert!(
        strays.is_empty(),
        "every file of {} is <log>.txt or <log>.json of a golden log: {strays:?}",
        folder.display()
    );
    let missing: Vec<String> = logs
        .iter()
        .flat_map(|log| ["txt", "json"].map(|ending| (log.clone(), ending)))
        .filter(|snapshot| !found.contains(snapshot))
        .map(|(log, ending)| format!("{log}.{ending}"))
        .collect();
    assert!(
        missing.is_empty(),
        "every log of the kit and the seed log has its snapshots in {}, which misses {missing:?}: HIVE_SNAPSHOT=write writes them",
        folder.display()
    );
}
