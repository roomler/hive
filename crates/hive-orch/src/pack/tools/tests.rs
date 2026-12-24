use hive_claude::hooks::class::{TABLE, ToolClassName};

use super::*;

fn claude() -> &'static Tools {
    of(&"claude-code".parse().expect("a harness")).expect("Hive knows the tools of Claude Code")
}

impl core::fmt::Debug for Does {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Read(what) => write!(f, "read {what}"),
            Self::Changed(what) => write!(f, "changed {what}"),
            Self::Ran(what) => write!(f, "ran {what}"),
            Self::Made(what) => write!(f, "made {what}"),
            Self::Moved { id, status, title } => write!(f, "moved {id} {status:?} {title:?}"),
            Self::Listed(tasks) => write!(f, "listed {tasks:?}"),
        }
    }
}

fn does(tool: &str, input: &str) -> String {
    claude()
        .does(tool, input)
        .map_or_else(|| "nothing".to_owned(), |does| format!("{does:?}"))
}

#[test]
fn each_tool_does_what_the_harness_says_it_does() {
    for (tool, input, did) in [
        ("Read", r#"{"file_path":"a.rs","limit":3}"#, "read a.rs"),
        (
            "Edit",
            r#"{"file_path":"a.rs","old_string":"x"}"#,
            "changed a.rs",
        ),
        (
            "Write",
            r#"{"content":"x","file_path":"b.rs"}"#,
            "changed b.rs",
        ),
        (
            "NotebookEdit",
            r#"{"notebook_path":"c.ipynb"}"#,
            "changed c.ipynb",
        ),
        ("Bash", r#"{"command":"cargo test"}"#, "ran cargo test"),
        ("PowerShell", r#"{"command":"dir"}"#, "ran dir"),
        (
            "TaskCreate",
            r#"{"subject":"Render","description":"x"}"#,
            "made Render",
        ),
        (
            "TaskUpdate",
            r#"{"taskId":"1","status":"in_progress"}"#,
            "moved 1 Some(Doing) None",
        ),
        (
            "TaskUpdate",
            r#"{"taskId":"1","subject":"Cut"}"#,
            r#"moved 1 None Some("Cut")"#,
        ),
        (
            "TodoWrite",
            r#"{"todos":[{"content":"Render","status":"completed"},{"content":"Cut","status":"pending"},{"status":"pending"}]}"#,
            r#"listed [("Render", Done), ("Cut", Todo)]"#,
        ),
        ("Grep", r#"{"pattern":"x","path":"a"}"#, "nothing"),
        ("Read", r#"{"file":"a.rs"}"#, "nothing"),
        ("Read", r#"{"file_path":7}"#, "nothing"),
        ("Read", r#"{"file_path":" "}"#, "nothing"),
        ("Read", "no JSON", "nothing"),
        ("read", r#"{"file_path":"a.rs"}"#, "nothing"),
    ] {
        assert_eq!(does(tool, input), did, "{tool} {input}");
    }
}

#[test]
fn a_status_that_hive_does_not_know_moves_nothing() {
    for (word, known) in [
        ("pending", Some(TaskStatus::Todo)),
        ("in_progress", Some(TaskStatus::Doing)),
        ("completed", Some(TaskStatus::Done)),
        ("deleted", Some(TaskStatus::Dropped)),
        ("paused", None),
    ] {
        assert_eq!(status(word), known, "{word}");
    }
}

/// The adapter of the harness has the names of its tools by class, for the events. A tool that this
/// table reads as one that changes a file is of that class there, and every tool of that class has
/// its line here, so that a name that the harness adds is seen in both.
#[test]
fn the_tools_are_those_of_the_adapter() {
    let of_class = |class: ToolClassName| {
        let mut names: Vec<&str> = TABLE
            .iter()
            .filter(|(_, other)| *other == class)
            .map(|(name, _)| *name)
            .collect();
        names.sort_unstable();
        names
    };
    let names = |table: &[(&'static str, &str)]| {
        let mut names: Vec<&str> = table.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names
    };
    assert_eq!(names(claude().changes), of_class(ToolClassName::Write));
    for (name, class) in [
        (names(claude().reads), ToolClassName::Read),
        (names(claude().runs), ToolClassName::Execute),
    ] {
        let class = of_class(class);
        assert!(name.iter().all(|name| class.contains(name)), "{name:?}");
    }
}

#[test]
fn a_harness_without_a_table_has_none() {
    assert!(of(&"codex".parse().expect("a harness")).is_none());
}

#[test]
fn what_the_harness_writes_as_a_prompt_nobody_asked() {
    for text in [
        "<command-name>/clear</command-name>",
        "\n<local-command-stdout></local-command-stdout>",
        "[Request interrupted by user for tool use]",
    ] {
        assert!(claude().nobody_asked(text), "{text}");
    }
    for text in ["Go on.", "<b>Go on.</b>", "What does <command-name> mean?"] {
        assert!(!claude().nobody_asked(text), "{text}");
    }
}
