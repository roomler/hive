use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_adapter::{RawInput, Whose};
use hive_core::handle::Handle;
use hive_core::spine::{Generation, RotationCause};
use hive_core::strategy::config;
use hive_rules::sanitizer::Hit;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::handoff::format::{From, Front, NOTHING, Title, write};
use crate::pack::tools;

/// An invented value.
const VALUE: &str = "planted0value0one";

fn handle() -> SecretRef {
    SecretRef::Handle {
        handle: Handle::try_from("vault:acme/reports-db".to_owned())
            .unwrap_or_else(|error| panic!("{error}")),
    }
}

/// A finder of the one value.
struct Planted;

impl Finder for Planted {
    fn find(&self, text: &[u8]) -> Vec<Hit> {
        text.windows(VALUE.len())
            .enumerate()
            .filter(|(_, window)| *window == VALUE.as_bytes())
            .map(|(start, _)| Hit {
                start,
                end: start + VALUE.len(),
                secret: handle(),
            })
            .collect()
    }

    fn longest(&self) -> usize {
        VALUE.len()
    }
}

fn gather() -> Gather {
    Gather::new(tools::of(&"claude-code".parse().expect("a harness")))
}

fn said(by: By, what: What) -> Line {
    Line::Items(vec![Said {
        at: None,
        by,
        request: None,
        what,
    }])
}

fn words(by: By, text: &str) -> Line {
    said(by, What::Words(Raw::new(text)))
}

fn call(id: &str, tool: &str, input: &Value) -> Line {
    let input = input.to_string();
    said(
        By::Agent,
        What::Call {
            call: Some(id.to_owned()),
            tool: Raw::new(tool),
            input: RawInput::new(serde_json::from_str(&input).expect("JSON")),
        },
    )
}

fn result(id: &str, outcome: ToolOutcome, text: &str) -> Line {
    said(
        By::Tool,
        What::Result {
            call: Some(id.to_owned()),
            outcome,
            text: Raw::new(text),
        },
    )
}

/// The sections after these lines.
fn sections(lines: impl IntoIterator<Item = Line>) -> Sections {
    let mut gather = gather();
    for line in lines {
        gather.line(line);
    }
    gather.pack(&Planted).sections
}

fn front(generation: u32) -> Front {
    Front {
        agent: "ep-26/finish-1".to_owned(),
        run: "ep-26".to_owned(),
        generation: Generation::new(generation).expect("a generation"),
        from: From {
            harness: "claude-code".parse().expect("a harness"),
            tier: None,
            account: None,
            node: None,
        },
        cause: RotationCause::Cache,
    }
}

const OK: ToolOutcome = ToolOutcome::Ok;

/// A session from its first prompt to the call that ran when it was killed.
fn session() -> Vec<Line> {
    vec![
        words(By::Unstated, "<command-name>/clear</command-name>"),
        words(By::Person, "Finish the film."),
        call("1", "Read", &json!({"file_path": "notes.md"})),
        result("1", OK, "the notes"),
        call("2", "TaskCreate", &json!({"subject": "Cut the scenes"})),
        call("3", "TaskCreate", &json!({"subject": "Mix the sound"})),
        result("2", OK, "Task #1 created successfully: Cut the scenes"),
        result("3", OK, "Task #2 created successfully: Mix the sound"),
        call(
            "4",
            "TaskUpdate",
            &json!({"taskId": "1", "status": "completed"}),
        ),
        result("4", OK, "Updated task #1 status"),
        call(
            "5",
            "TaskUpdate",
            &json!({"taskId": "2", "status": "in_progress"}),
        ),
        result("5", OK, "Updated task #2 status"),
        call("6", "Edit", &json!({"file_path": "cut.txt"})),
        result("6", OK, "done"),
        call("7", "Write", &json!({"file_path": "never.txt"})),
        result("7", ToolOutcome::Refused, "no"),
        call("8", "Bash", &json!({"command": "make film"})),
        result("8", ToolOutcome::Failed, "no sound"),
        words(By::Agent, "The film is cut, and its sound is not mixed."),
        words(By::Harness, "a reminder of the harness"),
        words(By::Person, "Then mix the sound."),
        call("9", "Bash", &json!({"command": "mix --all"})),
    ]
}

#[test]
fn a_pack_says_what_the_transcript_says() {
    let pack = sections(session());
    let expected = [
        (Section::Goal, Some("Finish the film.")),
        (
            Section::Done,
            Some("Tasks that are done:\n- Cut the scenes"),
        ),
        (
            Section::InFlight,
            Some(
                "Open tasks:\n- Mix the sound (begun)\n\nCalls that had no result when the session stopped:\n- Bash mix --all\n\nThe last words of the agent:\n\nThe film is cut, and its sound is not mixed.",
            ),
        ),
        (Section::Decisions, None),
        (Section::DeadEnds, None),
        (
            Section::Files,
            Some("Changed:\n- cut.txt\n\nRead:\n- notes.md"),
        ),
        (
            Section::Verification,
            Some("The last commands, and how each ended:\n- make film: it failed"),
        ),
        (
            Section::Next,
            Some("What was asked last, the latest at the end:\n\nThen mix the sound."),
        ),
        (Section::OpenQuestions, None),
    ];
    for (section, text) in expected {
        assert_eq!(pack.get(section), text, "{section:?}");
    }
}

/// A transcript can hold a call and its result twice, as where a request was written again.
#[test]
fn a_line_that_comes_twice_counts_once() {
    let twice = session().into_iter().flat_map(|line| match &line {
        Line::Items(items) if matches!(items[0].what, What::Call { .. } | What::Result { .. }) => {
            vec![line.clone(), line]
        }
        _ => vec![line],
    });
    assert_eq!(sections(twice), sections(session()));
}

/// Without a number in the answer, as in a recording that was scrubbed, the tasks are numbered in
/// the order in which they were made.
#[test]
fn a_task_without_a_number_is_the_next_of_the_list() {
    let pack = sections([
        call("1", "TaskCreate", &json!({"subject": "First"})),
        call("2", "TaskCreate", &json!({"subject": "Second"})),
        result("1", OK, "made"),
        result("2", OK, "made"),
        call(
            "3",
            "TaskUpdate",
            &json!({"taskId": "2", "status": "deleted"}),
        ),
        result("3", OK, "moved"),
        call(
            "4",
            "TaskUpdate",
            &json!({"taskId": "1", "status": "completed"}),
        ),
        result("4", ToolOutcome::Failed, "not moved"),
    ]);
    assert_eq!(pack.get(Section::InFlight), Some("Open tasks:\n- First"));
    assert_eq!(pack.get(Section::Done), None);
}

#[test]
fn a_list_that_is_written_whole_takes_the_place_of_the_one_before() {
    let todos = |todos: Value| json!({ "todos": todos });
    let pack = sections([
        call(
            "1",
            "TodoWrite",
            &todos(json!([{"content": "Old", "status": "pending"}])),
        ),
        result("1", OK, ""),
        call(
            "2",
            "TodoWrite",
            &todos(json!([
                {"content": "Render", "status": "completed"},
                {"content": "Cut", "status": "pending"}
            ])),
        ),
        result("2", OK, ""),
    ]);
    assert_eq!(pack.get(Section::InFlight), Some("Open tasks:\n- Cut"));
    assert_eq!(
        pack.get(Section::Done),
        Some("Tasks that are done:\n- Render")
    );
}

/// A session that began with the pack of the one before goes on from it: the goal is the same, the
/// document stands nowhere within the new one, and what no transcript says goes on.
#[test]
fn a_pack_of_a_pack_keeps_the_goal_and_holds_no_document() {
    let mut first = sections(session());
    first.set(Section::Decisions, "The sound is mixed last.");
    first.set(Section::DeadEnds, "The old mixer crashes.");
    let mut before = write(Title::Pack, &front(1), &first);
    for generation in 2..=9 {
        let changed = format!("scene-{generation}.txt");
        let pack = sections([
            words(By::Unstated, &before),
            call("1", "Read", &json!({"file_path": "cut.txt"})),
            result("1", OK, ""),
            call("2", "Edit", &json!({ "file_path": changed })),
            result("2", OK, ""),
        ]);
        for section in [Section::Goal, Section::Decisions, Section::DeadEnds] {
            assert_eq!(
                pack.get(section),
                first.get(section),
                "g{generation} {section:?}"
            );
        }
        let files = pack.get(Section::Files).expect("files");
        assert_eq!(
            files.matches("cut.txt").count(),
            1,
            "g{generation}: {files}"
        );
        assert_eq!(files.matches(EARLIER).count(), 1, "g{generation}: {files}");
        assert_eq!(
            files.matches("notes.md").count(),
            1,
            "g{generation}: {files}"
        );
        assert_eq!(
            pack.get(Section::Next),
            first.get(Section::Next),
            "g{generation}"
        );
        before = write(Title::Pack, &front(generation), &pack);
        assert_eq!(before.matches("# Pack g").count(), 1, "{before}");
    }
    assert!(before.contains("scene-2.txt"), "{before}");
}

/// A prompt after the document is no goal: it is what was asked last.
#[test]
fn a_prompt_after_the_document_is_what_comes_next() {
    let before = write(Title::Handoff, &front(1), &sections(session()));
    let pack = sections([
        words(By::Unstated, &before),
        words(By::Person, "Make a poster."),
    ]);
    assert_eq!(pack.get(Section::Goal), Some("Finish the film."));
    assert_eq!(
        pack.get(Section::Next),
        Some("What was asked last, the latest at the end:\n\nMake a poster.")
    );
}

/// Each text is checked whole and cut afterwards, so a value across the place of a cut stands
/// nowhere in part.
#[test]
fn a_value_is_masked_before_a_text_is_cut() {
    for before in GOAL - MARK - VALUE.len()..=GOAL {
        let goal = format!("{}{VALUE} {}", "x".repeat(before), "y ".repeat(500));
        let mut gather = gather();
        gather.line(words(By::Person, &goal));
        let pack = gather.pack(&Planted);
        let text = pack.sections.get(Section::Goal).expect("a goal");
        assert!(
            !text.contains("planted"),
            "{before}: {}",
            &text[GOAL - 80..]
        );
        assert_eq!(pack.masked, [handle()], "{before}");
        assert!(text.len() <= GOAL, "{before}");
    }
}

#[test]
fn a_value_is_masked_wherever_a_pack_takes_a_text_from() {
    let secret = |text: &str| format!("{text} {VALUE}");
    let mut gather = gather();
    for line in [
        words(By::Person, &secret("Goal.")),
        words(By::Agent, &secret("Words.")),
        words(By::Person, &secret("Next.")),
        said(
            By::Harness,
            What::Compaction {
                trigger: None,
                text: Some(Raw::new(secret("Summary."))),
            },
        ),
        call("1", "Read", &json!({"file_path": secret("read")})),
        result("1", OK, ""),
        call("2", "Write", &json!({"file_path": secret("write")})),
        result("2", OK, ""),
        call("3", "Bash", &json!({"command": secret("run")})),
        result("3", OK, ""),
        call("4", "TaskCreate", &json!({"subject": secret("task")})),
        result("4", OK, ""),
        call("5", "Bash", &json!({"command": secret("wait")})),
    ] {
        gather.line(line);
    }
    let pack = gather.pack(&Planted);
    let written = write(Title::Pack, &front(1), &pack.sections);
    assert!(!written.contains(VALUE), "{written}");
    assert_eq!(
        written.matches("vault:acme/reports-db").count(),
        9,
        "{written}"
    );
    assert_eq!(pack.masked, [handle()]);
}

#[test]
fn no_debug_of_a_pack_says_what_was_said() {
    let mut gather = gather();
    for line in session() {
        gather.line(line);
    }
    let printed = format!("{gather:?} {:?}", gather.pack(&Planted));
    for word in ["film", "sound", "notes", "cut", "make"] {
        assert!(!printed.contains(word), "{word}: {printed}");
    }
}

/// The recorded transcripts, each with its lines.
fn recorded() -> Vec<(PathBuf, String)> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        let entries = std::fs::read_dir(folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()));
        for entry in entries {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(&path, found);
            } else if path
                .file_name()
                .is_some_and(|name| name == "transcript.jsonl")
            {
                found.push(path);
            }
        }
    }
    let folder =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hive-claude/fixtures/transcripts");
    let mut found = Vec::new();
    walk(&folder, &mut found);
    found.sort();
    found
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            (path, text)
        })
        .collect()
}

/// What a transcript says of files and tasks, read from its JSON with nothing of the pack or of the
/// adapter: the paths changed and read, and the statuses of the tasks as the harness records them
/// beside each result.
#[derive(Default)]
struct Told {
    calls: BTreeMap<String, (String, Value)>,
    changed: BTreeSet<String>,
    read: BTreeSet<String>,
    tasks: BTreeMap<String, String>,
}

impl Told {
    fn line(&mut self, line: &str) {
        let line: Value = serde_json::from_str(line).expect("a line of JSON");
        let blocks = line["message"]["content"].as_array();
        for block in blocks.into_iter().flatten() {
            let text = |key: &str| block[key].as_str().unwrap_or_default().to_owned();
            if block["type"] == "tool_use" {
                self.calls
                    .insert(text("id"), (text("name"), block["input"].clone()));
            }
            if block["type"] != "tool_result" || block["is_error"] == true {
                continue;
            }
            let Some((name, input)) = self.calls.get(&text("tool_use_id")) else {
                continue;
            };
            let path = || input["file_path"].as_str().unwrap_or_default().to_owned();
            match name.as_str() {
                "Read" => {
                    self.read.insert(path());
                }
                "Write" | "Edit" => {
                    self.changed.insert(path());
                }
                _ => {}
            }
        }
        let beside = &line["toolUseResult"];
        if let Some(id) = beside["task"]["id"].as_str() {
            self.tasks.insert(id.to_owned(), "pending".to_owned());
        }
        if let (Some(id), Some(to)) = (
            beside["taskId"].as_str(),
            beside["statusChange"]["to"].as_str(),
        ) {
            self.tasks.insert(id.to_owned(), to.to_owned());
        }
    }

    fn of_status(&self, statuses: &[&str]) -> usize {
        self.tasks
            .values()
            .filter(|status| statuses.contains(&status.as_str()))
            .count()
    }
}

/// The entries of a list of a pack under its label.
fn entries(text: Option<&str>, label: &str) -> Vec<String> {
    let Some((_, list)) = text.and_then(|text| text.split_once(label)) else {
        return Vec::new();
    };
    list.trim_start_matches('\n')
        .lines()
        .take_while(|line| line.starts_with("- "))
        .map(|line| line[2..].to_owned())
        .collect()
}

/// A pack of each recorded transcript, at each of its lines, holds the files touched and the open
/// tasks, as the transcript says them read another way.
#[test]
fn a_pack_of_each_recorded_transcript_holds_its_files_and_its_open_tasks() {
    let recorded = recorded();
    let mut releases = BTreeSet::new();
    let (mut most_open, mut most_changed) = (0, 0);
    for (path, text) in &recorded {
        let mut gather = gather();
        let mut told = Told::default();
        for (at, line) in text.lines().enumerate() {
            let place = format!("{}, line {}", path.display(), at + 1);
            told.line(line);
            if let Some(version) = serde_json::from_str::<Value>(line)
                .ok()
                .and_then(|line| Some(line["version"].as_str()?.to_owned()))
            {
                releases.insert(version);
            }
            gather.line(hive_claude::conversation::read(
                line.as_bytes(),
                Whose::Session,
            ));
            let pack = gather.pack(&Planted).sections;
            let files = pack.get(Section::Files);
            let set = |label| entries(files, label).into_iter().collect::<BTreeSet<_>>();
            assert_eq!(set("Changed:"), told.changed, "{place}");
            let only_read: BTreeSet<_> = told.read.difference(&told.changed).cloned().collect();
            assert_eq!(set("Read:"), only_read, "{place}");
            let open = entries(pack.get(Section::InFlight), "Open tasks:");
            assert_eq!(
                open.len(),
                told.of_status(&["pending", "in_progress"]),
                "{place}"
            );
            let begun = open.iter().filter(|task| task.ends_with("(begun)"));
            assert_eq!(begun.count(), told.of_status(&["in_progress"]), "{place}");
            let done = entries(pack.get(Section::Done), "Tasks that are done:");
            assert_eq!(done.len(), told.of_status(&["completed"]), "{place}");
            most_open = most_open.max(open.len());
            most_changed = most_changed.max(told.changed.len());
        }
        let written = write(Title::Pack, &front(1), &gather.pack(&Planted).sections);
        assert!(written.len() <= MOST, "{}", path.display());
        assert!(
            !written.contains("## Goal\n\nNothing"),
            "{}: {NOTHING}",
            path.display()
        );
    }
    // The recordings say something of each, so that the test compares more than nothing.
    assert_eq!((most_open, most_changed), (3, 1));
    for release in hive_claude::transcript::probe::RELEASES {
        assert!(
            releases.contains(*release),
            "no transcript of {release}: {releases:?}"
        );
    }
}

/// Any line that a session could give, with texts of every length.
fn line() -> impl Strategy<Value = Line> {
    let long =
        |most: usize| (0..most, "[a-z#`\\n é]{1,12}").prop_map(|(times, text)| text.repeat(times));
    let id = || (0_u8..12).prop_map(|id| id.to_string());
    let outcome = prop_oneof![
        Just(ToolOutcome::Ok),
        Just(ToolOutcome::Failed),
        Just(ToolOutcome::Interrupted)
    ];
    prop_oneof![
        long(1_500).prop_map(|text| words(By::Person, &text)),
        long(1_500).prop_map(|text| words(By::Agent, &text)),
        long(1_500).prop_map(|text| said(
            By::Harness,
            What::Compaction {
                trigger: None,
                text: Some(Raw::new(text)),
            }
        )),
        (id(), long(60), 0_usize..5).prop_map(|(id, text, which)| match which {
            0 => call(&id, "Read", &json!({ "file_path": text })),
            1 => call(&id, "Edit", &json!({ "file_path": text })),
            2 => call(&id, "Bash", &json!({ "command": text })),
            3 => call(&id, "TaskCreate", &json!({ "subject": text })),
            _ => call(
                &id,
                "TaskUpdate",
                &json!({ "taskId": id, "status": "completed" })
            ),
        }),
        (id(), outcome, long(20)).prop_map(|(id, outcome, text)| result(&id, outcome, &text)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..config() })]

    /// Whatever a session said, its pack keeps within its bound, reads as its sections, and so does
    /// the pack of a session that began with it, whose goal is the same.
    #[test]
    fn a_pack_keeps_its_bound_over_generations(
        sessions in proptest::collection::vec(proptest::collection::vec(line(), 0..60), 1..5),
    ) {
        let mut before: Option<(String, Sections)> = None;
        for (generation, lines) in (1..).zip(sessions) {
            let first = before.iter().map(|(text, _)| words(By::Unstated, text));
            let pack = sections(first.chain(lines));
            let written = write(Title::Pack, &front(generation), &pack);
            prop_assert!(written.len() <= MOST, "{} bytes", written.len());
            prop_assert_eq!(&Sections::read(&written), &pack);
            if let Some((_, earlier)) = &before
                && let Some(goal) = earlier.get(Section::Goal)
            {
                prop_assert_eq!(pack.get(Section::Goal), Some(goal));
            }
            before = Some((written, pack));
        }
    }
}
