//! The recorded transcripts of each tested release, read by the importer.
//!
//! Each folder under `fixtures/transcripts` is one recording: `recording.json` names its harness,
//! its version and its system, and `transcript.jsonl` is the scrubbed transcript of its session.
//! Beside the folder, `<folder>.expected.jsonl` holds the events that the importer gives for it,
//! one in its stored form on each line, read in one pass on the node, at the time and with the
//! randomness of [`scene`], for the person of [`person`]. It lies outside the folder, as every
//! file of a folder that holds `scrubbed.json` is held to the forms that the scrubber writes,
//! which an event does not keep. A recording with no such file gets one from
//! `HIVE_GOLDEN=add cargo test -p hive-claude --test transcripts`, under `cargo test` and never
//! under nextest, and nothing rewrites one that is there: a change of what the importer gives is a
//! change of that file in the diff, by hand.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hive_adapter::suite::{self, Controls, Recording, Take};
use hive_adapter::{Adapter, Cx, Input, Known, Observed, Resume, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_claude::transcript::line::{READ, Shape};
use hive_claude::transcript::probe::{self, Known as Shapes};
use hive_claude::transcript::{UNKNOWN_SHAPE, census};
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, Source, session};
use hive_core::id::{ExternalId, NodeId, PersonId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::strategy::config;
use hive_core::time::Timestamp;
use hive_testkit::scrub::is_word_of_a_harness;
use proptest::prelude::*;
use serde_json::Value;

/// The folders of the recorded transcripts, one for each recording, at any depth under
/// `fixtures/transcripts`: `first-session` of 2.1.332, and the runs of each release under
/// `release-<version>`.
fn recordings() -> Vec<PathBuf> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.join("transcript.jsonl").is_file() {
                found.push(path);
            } else if path.is_dir() {
                walk(&path, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join("transcripts"),
        &mut found,
    );
    found.sort();
    found
}

/// The version of the harness that a recording names in its `recording.json`.
fn version_of(folder: &Path) -> String {
    let recording: Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("recording.json")).unwrap())
            .unwrap();
    recording["version"].as_str().unwrap().to_owned()
}

/// The folders of the releases recorded as one folder for each run, which hold the same scenarios
/// under the same names.
const OF_RUNS: [&str; 2] = ["release-2.1.347", "release-2.1.354"];

/// The recording of this name: a run by the folder of its release and its own, as
/// `release-2.1.347/h3-fork`.
fn named(name: &str) -> PathBuf {
    recordings()
        .into_iter()
        .find(|folder| folder.ends_with(name))
        .unwrap_or_else(|| panic!("no recording {name}"))
}

/// The recorded transcripts, one for each folder of the fixtures.
fn recorded() -> Vec<PathBuf> {
    recordings()
        .into_iter()
        .map(|folder| folder.join("transcript.jsonl"))
        .collect()
}

/// The time at which the expected events are read: 2030-01-01T00:00:00Z.
fn start() -> Timestamp {
    Timestamp::from_unix_millis(1_893_456_000_000).unwrap()
}

fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

/// The person of the home of the expected events, invented.
fn person() -> PersonId {
    PersonId::new(start(), [9; RANDOM_BYTES])
}

/// Hive launched no session, ended none and holds the start of none.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// Reads the parts of a transcript in order, each with the resume of the part before, in one
/// context: the node, the time and the randomness of the expected events, and the person.
fn scene(parts: &[&[u8]]) -> (Observed, Vec<Resume>) {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &Nothing).with_person(Some(person()));
    let adapter = ClaudeCode::observing();
    let source = Source::TranscriptImport;
    let mut all = Observed::default();
    let mut resumes = Vec::new();
    let mut resume: Option<Resume> = None;
    for part in parts {
        let input = match &resume {
            Some(resume) => Input::resumed(&source, part, resume),
            None => Input::new(&source, part),
        };
        let observed = adapter.observe(input, &cx).unwrap();
        all.events.extend(observed.events);
        all.skipped.extend(observed.skipped);
        resumes.extend(observed.resume.clone());
        resume = observed.resume;
    }
    all.resume = resume;
    (all, resumes)
}

/// The lines of a transcript, each with its `\n`.
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|byte| *byte == b'\n').collect()
}

#[test]
fn every_line_of_the_recordings_has_a_shape_that_the_probe_knows() {
    let transcripts = recorded();
    assert!(!transcripts.is_empty(), "the fixtures hold a transcript");
    for path in transcripts {
        let text = std::fs::read_to_string(&path).unwrap();
        for (at, line) in text.lines().enumerate() {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let shape = Shape {
                kind: value["type"].as_str().unwrap_or_default().to_owned(),
                subtype: value["subtype"].as_str().map(str::to_owned),
            };
            assert_ne!(
                probe::known(&shape, None),
                Shapes::Unknown,
                "line {at} of {}: {shape:?}",
                path.display()
            );
        }
        let census = census(text.as_bytes());
        assert_eq!(census.skipped_millionths(), 0, "{census:?}");
        assert_eq!(census.lines, census.read + census.passed);
    }
}

/// The three kinds of line that release 2.1.354 adds are passed over, since what an event would take
/// from them stands on another line of the same transcript: the call, its tool and its input on the
/// line of the call, the words of the refusal on the line of its result, and the file on the line
/// of the call that wrote it. The keys of each kind are held whole, with those that say what no
/// other line says: the time at which a call started or was declined, that of the person's answer,
/// and the copy of a file that the harness keeps. That a call started at all is said by its
/// `call-started` alone where it has no result, as that of the run ended from outside. A line that says more has a key that is not
/// listed here, and fails.
#[test]
fn the_lines_that_2_1_354_adds_repeat_what_other_lines_say() {
    const STARTED: &[&str] = &[
        "input",
        "lastRowUuid",
        "name",
        "promptUuid",
        "sessionId",
        "timestamp",
        "toolUseId",
        "type",
    ];
    const DECLINED: &[&str] = &["call", "sessionId", "type"];
    const DECLINED_CALL: &[&str] = &[
        "at",
        "fromHost",
        "id",
        "input",
        "madeElsewhere",
        "markers",
        "message",
        "name",
    ];
    // Of a refusal that the person answered with a prompt, the line is written a second time.
    const ANSWERED_CALL: &[&str] = &[
        "at",
        "fromHost",
        "id",
        "input",
        "madeElsewhere",
        "markers",
        "message",
        "name",
        "personPostedAtMs",
        "personSentAt",
        "personWroteAt",
    ];
    const DELTA: &[&str] = &[
        "backup",
        "messageId",
        "snapshotMessageId",
        "timestamp",
        "trackingPath",
        "type",
    ];
    const BACKUP: &[&str] = &["backupFileName", "backupTime", "realParentDir", "version"];
    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for path in recorded() {
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let blocks = |kind: &'static str| {
            lines
                .iter()
                .filter_map(|line| Some((line, line["message"]["content"].as_array()?)))
                .flat_map(|(line, blocks)| blocks.iter().map(move |block| (line, block)))
                .filter(move |(line, block)| {
                    matches!(line["type"].as_str(), Some("assistant" | "user"))
                        && block["type"] == kind
                })
        };
        for (at, line) in lines.iter().enumerate() {
            let place = format!("line {} of {}", at + 1, path.display());
            // The line of the call holds the call that this line names, with its tool and input.
            let holds_the_call = |id: &Value, name: &Value, input: &Value| {
                let (_, call) = blocks("tool_use")
                    .find(|(_, call)| call["id"] == *id)
                    .unwrap_or_else(|| panic!("{place}: no line holds the call"));
                assert_eq!((&call["name"], &call["input"]), (name, input), "{place}");
            };
            match line["type"].as_str().unwrap_or_default() {
                "call-started" => {
                    assert_eq!(keys(line), STARTED, "{place}");
                    holds_the_call(&line["toolUseId"], &line["name"], &line["input"]);
                    for named in ["promptUuid", "lastRowUuid"] {
                        assert!(
                            lines.iter().any(|one| one["uuid"] == line[named]),
                            "{place}: {named} names no line"
                        );
                    }
                    *seen.entry("call-started").or_default() += 1;
                }
                "declined-call" => {
                    let call = &line["call"];
                    assert_eq!(keys(line), DECLINED, "{place}");
                    let answered = call.get("personWroteAt").is_some();
                    let whole = if answered {
                        ANSWERED_CALL
                    } else {
                        DECLINED_CALL
                    };
                    assert_eq!(keys(call), whole, "{place}");
                    holds_the_call(&call["id"], &call["name"], &call["input"]);
                    let (_, result) = blocks("tool_result")
                        .find(|(_, result)| result["tool_use_id"] == call["id"])
                        .unwrap_or_else(|| panic!("{place}: no line holds the result"));
                    assert_eq!(result["is_error"], true, "{place}");
                    assert_eq!(result["content"], call["message"], "{place}");
                    // Words of the harness that no recorded line set.
                    assert_eq!(call["fromHost"], false, "{place}");
                    assert_eq!(call["madeElsewhere"], false, "{place}");
                    assert_eq!(call["markers"], Value::Array(Vec::new()), "{place}");
                    *seen.entry("declined-call").or_default() += 1;
                }
                "file-history-delta" => {
                    assert_eq!(keys(line), DELTA, "{place}");
                    assert_eq!(keys(&line["backup"]), BACKUP, "{place}");
                    let writes = blocks("tool_use").any(|(of, call)| {
                        of["uuid"] == line["messageId"]
                            && call["input"]["file_path"]
                                .as_str()
                                .zip(line["trackingPath"].as_str())
                                .is_some_and(|(file, tracked)| file.ends_with(tracked))
                    });
                    assert!(writes, "{place}: no call writes the file");
                    assert!(
                        lines.iter().any(|one| {
                            one["type"] == "file-history-snapshot"
                                && one["messageId"] == line["snapshotMessageId"]
                        }),
                        "{place}: no snapshot has the id"
                    );
                    *seen.entry("file-history-delta").or_default() += 1;
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        seen,
        BTreeMap::from([
            ("call-started", 14),
            ("declined-call", 4),
            ("file-history-delta", 1),
        ]),
        "the recorded lines of the three kinds"
    );
}

/// Whether the test may write the expected events of a recording where they are missing: with
/// `HIVE_GOLDEN=add`, and never under nextest, which runs every test in a process of its own.
fn adding(golden: Option<OsString>, nextest: Option<OsString>) -> bool {
    let adding = golden.is_some_and(|value| value == "add");
    assert!(
        !(adding && nextest.is_some()),
        "HIVE_GOLDEN=add runs under cargo test and not under nextest. Nothing was written"
    );
    adding
}

/// The events of a transcript in their stored form, one on each line.
fn stored(observed: &Observed) -> String {
    observed
        .events
        .iter()
        .map(|event| serde_json::to_string(event).unwrap() + "\n")
        .collect()
}

#[test]
fn the_recordings_of_every_version_import_to_their_expected_events() {
    let add = adding(std::env::var_os("HIVE_GOLDEN"), std::env::var_os("NEXTEST"));
    for folder in recordings() {
        let transcript = std::fs::read(folder.join("transcript.jsonl")).unwrap();
        let (observed, _) = scene(&[&transcript]);
        assert!(
            observed.skipped.is_empty(),
            "{}: {:?}",
            folder.display(),
            observed.skipped
        );
        let given = stored(&observed);
        let name = folder.file_name().unwrap().to_string_lossy();
        let expected = folder.with_file_name(format!("{name}.expected.jsonl"));
        if !expected.is_file() {
            assert!(
                add,
                "{} is missing: read the events below, and write them with HIVE_GOLDEN=add cargo test -p hive-claude --test transcripts\n{given}",
                expected.display()
            );
            std::fs::write(&expected, &given).unwrap();
        }
        let held = std::fs::read_to_string(&expected)
            .unwrap()
            .replace("\r\n", "\n");
        assert_eq!(
            given,
            held,
            "{}: the importer gives other events than {} holds",
            folder.display(),
            expected.display()
        );
    }
}

#[test]
fn the_expected_events_of_the_first_recording_are_those_of_its_lines() {
    let folder = recordings()
        .into_iter()
        .find(|folder| folder.ends_with("first-session"))
        .unwrap();
    let transcript = std::fs::read(folder.join("transcript.jsonl")).unwrap();
    let (observed, _) = scene(&[&transcript]);
    let count = |kind: &str| {
        observed
            .events
            .iter()
            .filter(|event| event.data.name() == kind)
            .count()
    };
    // The recording: one session, four prompts, of which the person typed one, seven requests,
    // each with its report, five results whose permission was decided, one mode, and two workers
    // that run on in the background, started and not ended.
    for (kind, many) in [
        ("agent.started", 2),
        ("agent.finished", 0),
        ("session.started", 1),
        ("turn.started", 4),
        ("turn.reported", 1),
        ("model_request.completed", 7),
        ("model_request.reported", 7),
        ("permission.decided", 5),
        ("permission.mode_set", 1),
    ] {
        assert_eq!(count(kind), many, "{kind}");
    }
    assert_eq!(observed.events.len(), 28);
}

/// The inputs of the hooks of the first recording at a point, in their order.
fn hook_inputs(point: &str) -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("hooks")
        .join("first-session")
        .join("hooks.jsonl");
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|line| line["point"] == point)
        .map(|line| line["input"].clone())
        .collect()
}

/// The hooks and the transcript of the first recording are of one session: each worker that the
/// hook `SubagentStart` starts, the import of the transcript starts under the id of the hook's
/// event, as the same agent, with the same start, so that the store keeps one start of one agent
/// whichever source comes first, and an import that fills the gap of a missed hook gives the agent
/// that the hook gives. Only the time differs: the hook states none, and the import takes that of
/// the call that started the worker.
#[test]
fn a_hook_start_and_an_imported_start_of_one_worker_are_one_event_of_one_agent() {
    let transcript = std::fs::read(named("first-session").join("transcript.jsonl")).unwrap();
    let (imported, _) = scene(&[&transcript]);
    let imported: Vec<_> = imported
        .events
        .iter()
        .filter(|event| event.data.name() == "agent.started")
        .collect();
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &Nothing);
    let hooked: Vec<_> = hook_inputs("SubagentStart")
        .iter()
        .flat_map(|input| {
            let bytes = serde_json::to_vec(input).unwrap();
            ClaudeCode::observing()
                .observe(Input::new(&Source::Hook, &bytes), &cx)
                .unwrap()
                .events
        })
        .collect();
    assert_eq!(hooked.len(), 2, "the recording starts two workers by hook");
    assert_eq!(imported.len(), hooked.len(), "and the import starts both");
    for (hook, import) in hooked.iter().zip(&imported) {
        assert_eq!(hook.data.name(), "agent.started");
        assert_eq!(
            (hook.id, hook.run, hook.agent, hook.session, &hook.data),
            (
                import.id,
                import.run,
                import.agent,
                import.session,
                &import.data
            ),
            "the hook and the import start one worker as one event"
        );
        assert!(
            import.at > start(),
            "the import states the time of the call"
        );
    }
}

/// The events of a recording, read in one pass, by kind.
fn kinds_of(name: &str) -> (Observed, BTreeMap<&'static str, usize>) {
    let transcript = std::fs::read(named(name).join("transcript.jsonl")).unwrap();
    let (observed, _) = scene(&[&transcript]);
    let mut kinds = BTreeMap::new();
    for event in &observed.events {
        *kinds.entry(event.data.name()).or_default() += 1;
    }
    (observed, kinds)
}

/// The lineage that each report on the start of a recording's session names, in the order of
/// the reports.
fn lineages(observed: &Observed) -> Vec<Option<Vec<session::Derivation>>> {
    observed
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::SessionReported(session::Reported {
                on: session::ReportOn::Started { derived_from, .. },
                ..
            }) => Some(derived_from.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_fork_writes_no_copied_request_and_names_the_session_it_came_from() {
    for release in OF_RUNS {
        let (origin, _) = kinds_of(&format!("{release}/h2-resume"));
        let (fork, kinds) = kinds_of(&format!("{release}/h3-fork"));
        // The fork's file holds three requests of the origin, copied, and one of its own.
        assert_eq!(kinds["model_request.completed"], 1, "{kinds:?}");
        assert!(!kinds.contains_key("permission.decided"), "{kinds:?}");
        let requests = |observed: &Observed| -> Vec<ExternalId> {
            observed
                .events
                .iter()
                .filter_map(|event| match &event.data {
                    Data::ModelRequestCompleted(completed) => completed.harness_id.clone(),
                    _ => None,
                })
                .collect()
        };
        let (mine, theirs) = (requests(&fork), requests(&origin));
        assert!(
            mine.iter().all(|request| !theirs.contains(request)),
            "{mine:?} {theirs:?}"
        );
        let first = lines(
            &std::fs::read(named(&format!("{release}/h2-resume")).join("transcript.jsonl"))
                .unwrap(),
        )
        .iter()
        .find_map(|line| {
            serde_json::from_slice::<Value>(line).unwrap()["sessionId"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap();
        assert_eq!(
            lineages(&fork),
            [Some(vec![session::Derivation {
                how: session::DerivedHow::Forked,
                session: ExternalId::from_reported(&first).unwrap(),
            }])]
        );
        // A resume under the session's own id names no lineage.
        assert!(lineages(&origin).is_empty());
    }
}

/// The time of the first line of a recording that the session wrote itself and that states one:
/// a line that a fork copied names the session it came from in `requestSessionId`.
fn own_first_time(name: &str) -> Timestamp {
    lines(&std::fs::read(named(name).join("transcript.jsonl")).unwrap())
        .iter()
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .filter(|line| {
            line["requestSessionId"]
                .as_str()
                .is_none_or(|request| Some(request) == line["sessionId"].as_str())
        })
        .find_map(|line| line["timestamp"].as_str()?.parse::<Timestamp>().ok())
        .unwrap()
}

/// D25, proof H2-5 of the review. A fork starts at the time of the first line of its own file
/// that states one, never at a line that it copied from the session it came from, and no mode of
/// it is set before its start.
#[test]
fn a_fork_starts_at_its_own_first_line_and_sets_no_mode_before_it() {
    for release in OF_RUNS {
        let (fork, _) = kinds_of(&format!("{release}/h3-fork"));
        let own = own_first_time(&format!("{release}/h3-fork"));
        let at_of = |kind: &str| -> Vec<Timestamp> {
            fork.events
                .iter()
                .filter(|event| event.data.name() == kind)
                .map(|event| event.at)
                .collect()
        };
        assert_eq!(at_of("session.started"), [own]);
        assert_eq!(
            at_of("session.reported"),
            [own],
            "the lineage, on the start"
        );
        let modes = at_of("permission.mode_set");
        assert!(!modes.is_empty());
        assert!(modes.iter().all(|at| *at >= own), "{modes:?} before {own}");
        // A session that copied nothing starts at its first line that states a time too.
        let (origin, _) = kinds_of(&format!("{release}/h2-resume"));
        let started = origin
            .events
            .iter()
            .find(|event| event.data.name() == "session.started")
            .unwrap();
        assert_eq!(started.at, own_first_time(&format!("{release}/h2-resume")));
    }
}

/// Hive holds the start of every session, as it does once the hooks of a session wrote it.
struct Started;

impl Known for Started {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        true
    }
}

/// D26, proof H2-7 of the review. The lineage of a fork, which the transcript alone names, is
/// written where another source wrote the start as well, as the hooks do for a session that runs.
#[test]
fn a_fork_names_its_origin_whoever_wrote_its_start() {
    for release in OF_RUNS {
        let transcript =
            std::fs::read(named(&format!("{release}/h3-fork")).join("transcript.jsonl")).unwrap();
        let clock = SimulatedClock::new(start());
        let entropy = SeededEntropy::new(7);
        let source = Source::TranscriptImport;
        let cx = Cx::new(node(), &clock, &entropy, &Started);
        let live = ClaudeCode::observing()
            .observe(Input::new(&source, &transcript), &cx)
            .unwrap();
        let (imported, _) = kinds_of(&format!("{release}/h3-fork"));
        assert!(
            !live
                .events
                .iter()
                .any(|event| event.data.name() == "session.started"),
            "the start is the other source's"
        );
        assert_eq!(lineages(&live), lineages(&imported));
        assert_eq!(lineages(&live).len(), 1);
    }
}

/// D28, proof H2-6 of the review. A count of a usage that is null, as the API documents a count
/// that it does not give, reads as the absent count, and the request is written with nothing
/// skipped.
#[test]
fn a_null_count_of_the_cache_is_the_absent_one() {
    let line = br#"{"type":"assistant","sessionId":"00000000-0000-4000-8000-000000000001","cwd":"/work","timestamp":"2030-01-07T08:00:02.033Z","version":"2.1.347","requestId":"req_1","message":{"model":"model-a","content":[],"usage":{"input_tokens":2,"output_tokens":50,"cache_read_input_tokens":null,"cache_creation_input_tokens":null,"service_tier":"standard"}}}
"#;
    let (observed, _) = scene(&[line]);
    assert!(observed.skipped.is_empty(), "{:?}", observed.skipped);
    let completed: Vec<_> = observed
        .events
        .iter()
        .filter_map(|event| match &event.data {
            Data::ModelRequestCompleted(completed) => Some(completed),
            _ => None,
        })
        .collect();
    assert_eq!(
        completed.len(),
        1,
        "the request of 2 and 50 tokens is written"
    );
}

#[test]
fn a_clear_starts_its_session_afresh_and_a_compaction_names_none() {
    for release in OF_RUNS {
        let (sitting, kinds) = kinds_of(&format!("{release}/i1-sitting"));
        assert!(
            lineages(&sitting).is_empty(),
            "a compaction names the session itself"
        );
        assert!(kinds["permission.mode_set"] >= 2, "{kinds:?}");
        let (clear, _) = kinds_of(&format!("{release}/i1-sitting-clear"));
        let before = sitting
            .events
            .iter()
            .find_map(|event| match &event.data {
                Data::SessionStarted(started) => started.harness_id.clone(),
                _ => None,
            })
            .unwrap();
        // The line of the clear names the session before it, by the clear and by its compaction.
        let derivation = lines(
            &std::fs::read(named(&format!("{release}/i1-sitting-clear")).join("transcript.jsonl"))
                .unwrap(),
        )
        .iter()
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .find(|line| line["type"] == "derived-from")
        .unwrap();
        assert!(
            derivation["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|origin| origin["via"] == "clear" && origin["id"] == before.as_str()),
            "{derivation}"
        );
        // A clear starts the session afresh: its start is reported with no earlier session, as the
        // hooks report it, and the session that the clear left is not named.
        assert_eq!(lineages(&clear), [Some(Vec::new())]);
    }
}

#[test]
fn the_file_of_a_worker_names_the_worker_and_starts_it_alone() {
    for release in OF_RUNS {
        let (worker, kinds) = kinds_of(&format!("{release}/i1-sitting-worker"));
        assert!(kinds["model_request.completed"] >= 1, "{kinds:?}");
        for kind in [
            "session.started",
            "turn.started",
            "permission.mode_set",
            "session.reported",
        ] {
            assert!(!kinds.contains_key(kind), "{kind}: {kinds:?}");
        }
        let (sitting, _) = kinds_of(&format!("{release}/i1-sitting"));
        let main = sitting.events[0].agent;
        assert!(
            worker
                .events
                .iter()
                .all(|event| event.agent != main && event.agent.is_some())
        );
        let session = sitting.events[0].session;
        // The worker's own file and the file of its session, whose call names it, write one start of
        // the worker, under the session's agent: alike but for their times, of which the call's is
        // the earlier, so the store holds that one.
        let started = |observed: &Observed| {
            let found: Vec<_> = observed
                .events
                .iter()
                .filter(|event| matches!(event.data, Data::AgentStarted(_)))
                .cloned()
                .collect();
            assert_eq!(found.len(), 1, "one start of the worker");
            found[0].clone()
        };
        let (own, called) = (started(&worker), started(&sitting));
        assert_eq!(
            (own.id, own.agent, &own.data),
            (called.id, called.agent, &called.data)
        );
        assert!(called.at < own.at, "{} then {}", called.at, own.at);
        assert_eq!(own.agent, worker.events[1].agent);
        let Data::AgentStarted(data) = &own.data else {
            unreachable!()
        };
        assert_eq!(data.parent, main);
        assert!(
            worker
                .events
                .iter()
                .filter(|event| event.id != own.id)
                .all(|event| event.session == session)
        );
    }
}

#[test]
fn the_rules_of_each_recording_name_every_key_that_the_importer_reads() {
    for folder in recordings() {
        let scrubbed: Value =
            serde_json::from_str(&std::fs::read_to_string(folder.join("scrubbed.json")).unwrap())
                .unwrap();
        let rules: BTreeMap<&str, &str> = scrubbed["rules"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|rule| Some((rule[0].as_str()?, rule[1].as_str()?)))
            .collect();
        // The keys that a release first wrote after the first recording: the recording of 2.1.332
        // was scrubbed before them.
        let later = [
            "agentId",
            "attributionAgent",
            "requestSessionId",
            "sessions[].type",
            "sessions[].id",
            "sessions[].via",
            "toolUseResult.agentType",
        ];
        for (key, class) in READ {
            if version_of(&folder) == "2.1.332" && later.contains(key) {
                continue;
            }
            assert_eq!(
                rules.get(key),
                Some(class),
                "{}: the rules name {key} with another class, or not at all",
                folder.display()
            );
        }
    }
}

#[test]
fn the_shapes_of_the_probe_are_words_that_the_scrubber_keeps() {
    for (kind, subtype, _) in probe::SHAPES {
        assert!(is_word_of_a_harness(kind), "{kind}");
        assert!(subtype.is_none_or(is_word_of_a_harness), "{subtype:?}");
    }
    let releases: Vec<String> = recordings()
        .iter()
        .map(|folder| version_of(folder))
        .collect();
    for release in probe::RELEASES {
        assert!(
            releases.iter().any(|one| one == release),
            "no recording of {release}"
        );
    }
}

#[test]
fn a_shape_that_no_release_wrote_is_skipped_and_counted() {
    for folder in recordings() {
        let path = folder.join("transcript.jsonl");
        let version = version_of(&folder);
        let transcript = std::fs::read(&path).unwrap();
        let (plain, _) = scene(&[&transcript]);
        // After the first line that names the version.
        let after = lines(&transcript)
            .iter()
            .position(|line| {
                serde_json::from_slice::<Value>(line).unwrap()["version"].as_str()
                    == Some(version.as_str())
            })
            .unwrap();
        let mut more = Vec::new();
        for (at, line) in lines(&transcript).into_iter().enumerate() {
            more.extend_from_slice(line);
            if at == after {
                more.extend_from_slice(
                    br#"{"type":"system","subtype":"a_new_note","sessionId":"s","timestamp":"2030-01-07T08:00:00.000Z"}"#,
                );
                more.push(b'\n');
                more.extend_from_slice(br#"{"type":"a-new-record","data":{"text":"a note"}}"#);
                more.push(b'\n');
            }
        }
        let (observed, _) = scene(&[&more]);
        assert_eq!(observed.skipped, vec![UNKNOWN_SHAPE, UNKNOWN_SHAPE]);
        assert_eq!(observed.events, plain.events, "{}", path.display());
        let census = census(&more);
        let shapes: Vec<(&str, Option<&str>, Option<&str>)> = census
            .unknown
            .keys()
            .map(|(shape, version)| {
                (
                    shape.kind.as_str(),
                    shape.subtype.as_deref(),
                    version.as_ref().map(|version| version.as_str()),
                )
            })
            .collect();
        assert_eq!(
            shapes,
            [
                ("a-new-record", None, Some(version.as_str())),
                ("system", Some("a_new_note"), Some(version.as_str()))
            ]
        );
        assert!(census.skipped_millionths() > 0);
    }
}

/// Whether a path of a key, its keys joined by `.` and a list marked `[]`, is that of a rule of
/// the scrubber, in which `*` stands for any key.
fn matches(rule: &str, path: &str) -> bool {
    let (rule, path): (Vec<&str>, Vec<&str>) =
        (rule.split('.').collect(), path.split('.').collect());
    rule.len() == path.len()
        && rule.iter().zip(&path).all(|(one, other)| {
            one == other
                || one
                    .strip_prefix('*')
                    .is_some_and(|rest| other.ends_with(rest))
        })
}

/// The texts of a line at the paths that the scrubber's rules class as text or as a path: what the
/// person, the model and the tools wrote, the titles, and the folders. Those of 6 characters and
/// more, so that a scrubbed word does not meet a word of an event by chance.
fn texts(value: &Value, path: &str, rules: &[String], found: &mut Vec<String>) {
    match value {
        Value::String(text) if text.len() >= 6 && rules.iter().any(|rule| matches(rule, path)) => {
            found.push(text.clone());
        }
        Value::Array(values) => {
            for value in values {
                texts(value, &format!("{path}[]"), rules, found);
            }
        }
        Value::Object(fields) => {
            for (key, value) in fields {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                texts(value, &path, rules, found);
            }
        }
        _ => {}
    }
}

#[test]
fn no_text_of_a_line_enters_an_event() {
    for path in recorded() {
        let transcript = std::fs::read_to_string(&path).unwrap();
        let scrubbed = path.with_file_name("scrubbed.json");
        let scrubbed: Value =
            serde_json::from_str(&std::fs::read_to_string(scrubbed).unwrap()).unwrap();
        let rules: Vec<String> = scrubbed["rules"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|rule| matches!(rule[1].as_str(), Some("text" | "path")))
            .filter_map(|rule| rule[0].as_str().map(str::to_owned))
            .collect();
        let mut found = Vec::new();
        for line in transcript.lines() {
            texts(&serde_json::from_str(line).unwrap(), "", &rules, &mut found);
        }
        assert!(found.len() > 10, "{}: {}", path.display(), found.len());
        let (observed, _) = scene(&[transcript.as_bytes()]);
        let events = stored(&observed);
        for text in found {
            let written = serde_json::to_string(&text).unwrap();
            let written = written.trim_matches('"');
            assert!(
                !events.contains(written),
                "{}: the text {text:?} entered an event",
                path.display()
            );
        }
    }
}

/// The places of a machine that a transcript holds, each as it is written there: the folder of
/// each line, and each name of 4 characters or more in it.
fn places(transcript: &[u8]) -> Vec<String> {
    let mut places: Vec<String> = Vec::new();
    for line in lines(transcript) {
        let value: Value = serde_json::from_slice(line).unwrap();
        if let Some(cwd) = value["cwd"].as_str() {
            let written = serde_json::to_string(cwd).unwrap();
            places.push(written.trim_matches('"').to_owned());
            places.extend(
                cwd.split(['\\', '/', ':'])
                    .filter(|part| part.len() >= 4)
                    .map(str::to_owned),
            );
        }
    }
    places.sort();
    places.dedup();
    places
}

/// The recording of the suite of the adapter for a recorded transcript: the transcript alone,
/// whatever the take, with its places.
fn recording(path: &Path) -> impl Fn(&Take) -> Recording {
    let transcript = std::fs::read(path).unwrap();
    move |_: &Take| {
        Recording::new(Vec::new(), Some(transcript.clone())).with_places(places(&transcript))
    }
}

/// The suite's rule, over each recorded transcript: no resume names a place of a machine that the
/// transcript holds, as it is written, in hexadecimal or in base 64.
#[test]
fn a_resume_names_no_place_of_a_machine() {
    for path in recorded() {
        assert!(!places(&std::fs::read(&path).unwrap()).is_empty());
        suite::a_resume_names_no_place_of_a_machine(
            ClaudeCode::observing,
            recording(&path),
            || Controls::No,
        );
    }
}

/// The suite's rule, over each recorded transcript, in the scenes that the suite draws: the
/// transcript cut into parts at any lines gives the events and the skipped readings of one pass.
#[test]
fn an_import_resumed_at_any_line_gives_what_one_pass_gives() {
    for path in recorded() {
        suite::an_import_resumed_at_any_line_gives_what_one_pass_gives(
            ClaudeCode::observing,
            recording(&path),
            || Controls::No,
        );
    }
}

proptest! {
    #![proptest_config(config())]

    /// A recorded transcript cut into parts at any lines, each part read with the resume of the
    /// part before, gives the events and the skipped readings of one pass.
    #[test]
    fn a_transcript_cut_at_any_lines_gives_the_events_of_one_pass(
        cuts in proptest::collection::vec(any::<bool>(), 64),
    ) {
        for path in recorded() {
            let transcript = std::fs::read(&path).unwrap();
            let (whole, _) = scene(&[&transcript]);
            let mut parts: Vec<Vec<u8>> = vec![Vec::new()];
            for (at, line) in lines(&transcript).into_iter().enumerate() {
                if let Some(part) = parts.last_mut() {
                    part.extend_from_slice(line);
                }
                if cuts[at % cuts.len()] {
                    parts.push(Vec::new());
                }
            }
            let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
            let (cut, _) = scene(&parts);
            prop_assert_eq!(&cut.events, &whole.events, "{}", path.display());
            prop_assert_eq!(&cut.skipped, &whole.skipped);
            prop_assert_eq!(&cut.resume, &whole.resume);
        }
    }
}

#[test]
fn the_expected_events_are_written_only_with_the_word_and_never_under_nextest() {
    let set = |value: &str| Some(OsString::from(value));
    assert!(!adding(None, None));
    assert!(!adding(set("1"), None));
    assert!(adding(set("add"), None));
    assert!(!adding(None, set("1")));
    let refused = std::panic::catch_unwind(|| adding(set("add"), set("1")));
    assert!(refused.is_err());
}
