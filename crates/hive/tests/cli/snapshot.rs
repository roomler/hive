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
//!
//! The stored output holds the revision of the API, in what `hive status --json` prints of the
//! answer of `GET /v1/installation`, as the placeholder `$revision` ([`REVISION`]), as the
//! examples of the mock hold `$build` for the version of its build: so a raise of the revision,
//! which every change that adds to the contract makes, changes no stored output, and the snapshot
//! holds the rest of what every command printed as it printed it ([`as_stored`]). A test that
//! reads the stored JSON as the types of the API puts back the revision of this build
//! ([`filled`]). The text of a command shows no revision.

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
use serde_json::Value;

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

/// What the stored output holds in the place of the revision of the API.
pub const REVISION: &str = "$revision";

/// The place of the revision of the API in what `hive status --json` prints: its member
/// `installation` is the answer of `GET /v1/installation`.
const REVISION_AT: &str = "/installation/api/revision";

/// A line with `by` in the place of the revision of the API, where the line is JSON that
/// `serde_json` writes back as it is and holds a revision there that `is` takes, and the line as it
/// is otherwise.
fn replaced(line: &str, is: impl Fn(&Value) -> bool, by: &Value) -> String {
    let Ok(mut value) = serde_json::from_str::<Value>(line) else {
        return line.to_owned();
    };
    if serde_json::to_string(&value).ok().as_deref() != Some(line) {
        return line.to_owned();
    }
    match value.pointer_mut(REVISION_AT) {
        Some(revision) if is(revision) => revision.clone_from(by),
        _ => return line.to_owned(),
    }
    serde_json::to_string(&value).unwrap_or_else(|_| line.to_owned())
}

/// Every line of `text` through `line`, each with its end of line as it was.
fn by_line(text: &str, line: impl Fn(&str) -> String) -> String {
    text.split_inclusive('\n')
        .map(|whole| {
            let body = whole.strip_suffix('\n').unwrap_or(whole);
            let mut changed = line(body);
            changed.push_str(&whole[body.len()..]);
            changed
        })
        .collect()
}

/// What commands printed, as the stored output holds it: a revision of the API that is a whole
/// number becomes the placeholder [`REVISION`], and anything else stays as the command printed
/// it, so that the snapshot finds it.
pub fn as_stored(printed: &str) -> String {
    let placeholder = Value::from(REVISION);
    by_line(printed, |line| {
        replaced(line, |revision| revision.as_u64().is_some(), &placeholder)
    })
}

/// The stored output with the revision `revision` in the place of the placeholder: what a daemon
/// of that revision printed.
pub fn filled(stored: &str, revision: u64) -> String {
    let number = Value::from(revision);
    by_line(stored, |line| {
        replaced(line, |held| held.as_str() == Some(REVISION), &number)
    })
}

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
        if let Err(why) = hold::snapshot(&fixture(name, ending), &as_stored(held)) {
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

/// The stored output of a log, `txt` or `json`.
fn stored(log: &str, ending: &str) -> String {
    let file = fixture(log, ending);
    std::fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("the stored output {} reads: {why}", file.display()))
}

/// The values in the place of the revision of the API in the lines of `text`.
fn revisions_in(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|value| value.pointer(REVISION_AT).cloned())
        .collect()
}

#[test]
fn the_stored_output_holds_the_revision_as_the_placeholder_and_a_daemon_of_any_revision_gives_the_same()
 {
    let build = u64::from(hive_api::contract::REVISION);
    for (log, _) in logs() {
        let json = stored(&log, "json");
        assert_eq!(
            revisions_in(&json),
            [Value::from(REVISION)],
            "{log}.json holds the revision of the API once, as the placeholder"
        );
        for given in [0, 3, 4, build, build + 1, 1_000, u64::from(u32::MAX)] {
            let printed = filled(&json, given);
            assert_eq!(revisions_in(&printed), [Value::from(given)], "{log}");
            assert_eq!(
                as_stored(&printed),
                json,
                "{log}.json is what a daemon of revision {given} printed"
            );
        }
        let text = stored(&log, "txt");
        assert_eq!(
            as_stored(&text),
            text,
            "{log}.txt shows no revision of the API"
        );
    }
}

/// `printed` with `change` made to the JSON of its line of `hive status --json`.
fn with_status(printed: &str, change: impl Fn(&mut Value)) -> String {
    by_line(printed, |line| match serde_json::from_str::<Value>(line) {
        Ok(mut value) if value.pointer(REVISION_AT).is_some() => {
            change(&mut value);
            serde_json::to_string(&value).expect("the JSON writes")
        }
        _ => line.to_owned(),
    })
}

#[test]
fn any_other_difference_from_what_the_commands_printed_fails_the_snapshot_a_revision_of_another_form_among_them()
 {
    let build = u64::from(hive_api::contract::REVISION);
    let json = stored("cache", "json");
    let printed = filled(&json, build);
    assert_eq!(as_stored(&printed), json);
    let set = |at: &'static str, to: Value| {
        move |value: &mut Value| *value.pointer_mut(at).expect("the place is there") = to.clone()
    };
    let number = format!("\"revision\":{build}");
    assert!(printed.contains(&number), "{number}");
    let changes: Vec<(&str, String)> = vec![
        (
            "another major version",
            with_status(&printed, set("/installation/api/major", Value::from(2))),
        ),
        (
            "a revision that is text",
            with_status(&printed, set(REVISION_AT, Value::from(build.to_string()))),
        ),
        (
            "a revision that is no whole number",
            with_status(&printed, set(REVISION_AT, Value::from(4.5))),
        ),
        (
            "a revision below zero",
            with_status(&printed, set(REVISION_AT, Value::from(-1))),
        ),
        (
            "a revision that is null",
            with_status(&printed, set(REVISION_AT, Value::Null)),
        ),
        (
            "a revision written as a fraction",
            printed.replace(&number, &format!("\"revision\":{build}.0")),
        ),
        (
            "a revision written with an exponent",
            printed.replace(&number, &format!("\"revision\":{build}e0")),
        ),
        (
            "a revision written with a space",
            printed.replace(&number, &format!("\"revision\": {build}")),
        ),
        (
            "no revision",
            with_status(&printed, |value| {
                value
                    .pointer_mut("/installation/api")
                    .and_then(Value::as_object_mut)
                    .expect("the API is an object")
                    .remove("revision");
            }),
        ),
        (
            "another build",
            with_status(&printed, set("/installation/build", Value::from("0.0.1"))),
        ),
        (
            "another zone",
            with_status(
                &printed,
                set("/installation/zone", Value::from("Europe/Lisbon")),
            ),
        ),
        (
            "one line fewer",
            printed
                .lines()
                .skip(1)
                .map(|line| format!("{line}\n"))
                .collect(),
        ),
        (
            "another code",
            printed.replacen("-- hive status --json (0)", "-- hive status --json (1)", 1),
        ),
    ];
    for (what, changed) in changes {
        assert_ne!(changed, printed, "{what} changes what was printed");
        assert_ne!(as_stored(&changed), json, "{what} fails the snapshot");
    }
}
