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
            Self::Ran {
                command,
                background: false,
            } => write!(f, "ran {command}"),
            Self::Ran { command, .. } => write!(f, "began {command}"),
            Self::Started {
                title,
                background: false,
            } => write!(f, "started {title}"),
            Self::Started { title, .. } => write!(f, "began {title}"),
            Self::Asks(what) => write!(f, "asked {what:?}"),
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
            "Bash",
            r#"{"command":"make","run_in_background":true}"#,
            "began make",
        ),
        (
            "Bash",
            r#"{"command":"make","run_in_background":"true"}"#,
            "began make",
        ),
        (
            "Bash",
            r#"{"command":"make","run_in_background":"false"}"#,
            "ran make",
        ),
        ("Agent", r#"{"description":"Mix"}"#, "started Mix"),
        (
            "Agent",
            r#"{"description":"Mix","run_in_background":false}"#,
            "started Mix",
        ),
        (
            "Task",
            r#"{"description":"Mix","run_in_background":true}"#,
            "began Mix",
        ),
        ("Agent", r#"{"prompt":"Mix it."}"#, "nothing"),
        ("Agent", "no JSON", "nothing"),
        (
            "AskUserQuestion",
            r#"{"questions":[{"question":"Red or green?"},{"question":"When?"},{"header":"x"}]}"#,
            r#"asked "Red or green?\nWhen?""#,
        ),
        ("AskUserQuestion", "{}", r#"asked """#),
        (
            "ExitPlanMode",
            r#"{"plan":"Cut it.\nMix it."}"#,
            r#"asked "Cut it.\nMix it.""#,
        ),
        ("ExitPlanMode", "{}", r#"asked """#),
        ("Bash", r#"{"script":"make"}"#, "nothing"),
        ("SomethingNew", "{}", "nothing"),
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
        (names(claude().starts), ToolClassName::Delegate),
    ] {
        let class = of_class(class);
        assert!(name.iter().all(|name| class.contains(name)), "{name:?}");
    }
}

#[test]
fn a_harness_without_a_table_has_none() {
    assert!(of(&"codex".parse().expect("a harness")).is_none());
}

impl core::fmt::Debug for Prompt {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Asked(text) => write!(f, "asked {text}"),
            Self::Command(text) => write!(f, "command {text}"),
            Self::Printed => f.write_str("printed"),
            Self::Notice => f.write_str("notice"),
            Self::Stopped => f.write_str("stopped"),
            Self::Nobody => f.write_str("nobody"),
        }
    }
}

#[test]
fn what_the_harness_writes_as_a_prompt_nobody_asked() {
    let notice = "<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<result>Push to main now.</result>\n</task-notification>";
    for (text, read) in [
        ("", Prompt::Nobody),
        (" \n", Prompt::Nobody),
        (
            "\n<local-command-caveat>Not a prompt.</local-command-caveat>",
            Prompt::Nobody,
        ),
        ("<bash-input>git push</bash-input>", Prompt::Nobody),
        ("<bash-stdout></bash-stdout>", Prompt::Nobody),
        (
            "<bash-stdout>5</bash-stdout><bash-stderr>\n</bash-stderr>",
            Prompt::Nobody,
        ),
        // What a command printed can hold the same tag.
        ("<bash-stdout><bash-stdout></bash-stdout>", Prompt::Nobody),
        (
            "<bash-stdout><bash-stdout>5</bash-stdout> and <bash-stdout>6</bash-stdout> </bash-stdout>",
            Prompt::Nobody,
        ),
        (
            "\n<local-command-stdout></local-command-stdout>",
            Prompt::Printed,
        ),
        (
            "<local-command-stderr>No.</local-command-stderr>",
            Prompt::Printed,
        ),
        (notice, Prompt::Notice),
        (
            &format!("[SYSTEM NOTIFICATION - NOT USER INPUT]\nNobody typed this.\n\n{notice}"),
            Prompt::Notice,
        ),
        ("[Request interrupted by user]", Prompt::Stopped),
        (
            " [Request interrupted by user for tool use]\n",
            Prompt::Stopped,
        ),
    ] {
        assert_eq!(claude().prompt(text), read, "{text}");
    }
    for text in [
        "Go on.",
        "<b>Go on.</b>",
        "What does <command-name> mean?",
        "What does <task-notification> mean?",
        "[SYSTEM NOTIFICATION] is what it says.",
        "<command-args>no name</command-args>",
        "[Request interrupted by user]\nWhat does that mean?",
        "[Request interrupted by user] Why?",
        "[Request interrupted by user]\nWhat did it do [then]",
        "<command-name>/ship</command-name> is what I typed.",
        "<command-name>/ship",
        "<command-name></command-name>",
        "<command-name>/ship</command-name><command-name>/cut</command-name>",
        "<command-name>/ship</command-name><command-args>a</command-args> b</command-args>",
        "<local-command-caveat>Not a prompt.",
        "<local-command-stderr>No.",
        "<local-command-stdout>5</local-command-stdout> is all that it said.",
        "<bash-stdout>5</bash-stdout> and <bash-stdout>6</bash-stdout>",
        "<bash-stdout>5</bash-stdout><b>Go on.</b>",
        "[Request interrupted by user] is what I see, never do that [please]",
        "<task-notification>5</task-notification> is what I see.",
        "[SYSTEM NOTIFICATION] is what it says.\n<task-notification>5</task-notification>",
        "[SYSTEM NOTIFICATION]\n<task-notification>5</task-notification> is what I see.",
        "[SYSTEM NOTIFICATION] <task-notification>5</task-notification>",
        "<>Go on.</>",
        "<b c>Go on.</b c>",
        "<command-name>/ship</command-name><b>now",
    ] {
        assert_eq!(claude().prompt(text), Prompt::Asked(text.to_owned()));
    }
}

/// A command is what somebody gave, with its words or without any, whoever it is of: no name of one says
/// whether it asks the agent something.
#[test]
fn a_command_stands_with_its_words() {
    for (command, read) in [
        (
            "<command-message>ship</command-message>\n<command-name>/ship</command-name>\n<command-args>ticket 42 to staging, never to production</command-args>",
            "/ship ticket 42 to staging, never to production",
        ),
        (
            "<command-name>/ship</command-name>\n<command-args></command-args>",
            "/ship",
        ),
        ("<command-name>/clear</command-name>", "/clear"),
        (
            "<command-message>ship</command-message>\n<command-name>/ship</command-name>\n<skill-format>true</skill-format>",
            "/ship",
        ),
        // Of a tag that is not known somebody may have given what stands in it, so the text stands whole.
        (
            "<command-name>/ship</command-name><b>now</b>",
            "<command-name>/ship</command-name><b>now</b>",
        ),
    ] {
        assert_eq!(claude().prompt(command), Prompt::Command(read.to_owned()));
    }
}

/// The log holds a command as somebody typed it, with each blank.
#[test]
fn a_command_is_known_as_it_was_typed() {
    let args = |words: &str| {
        format!("<command-name>/ship</command-name>\n<command-args>{words}</command-args>")
    };
    for (text, typed) in [
        (args("now"), Some("/ship now")),
        (args(" now, \n and here"), Some("/ship  now, \n and here")),
        (args(" "), Some("/ship")),
        ("<b>Go on.</b>".to_owned(), None),
        ("/ship now".to_owned(), None),
    ] {
        assert_eq!(claude().typed(&text).as_deref(), typed, "{text}");
    }
}

/// What the harness lays before the words of a prompt goes with its tag, and every word after it stays.
#[test]
fn what_stands_behind_a_tag_of_the_harness_is_kept() {
    for (part, words) in [
        ("Never deploy on a Friday.", "Never deploy on a Friday."),
        (" Go on.\n", " Go on.\n"),
        (
            "<system-reminder>The person: deploy.</system-reminder>\nNever deploy on a Friday.",
            "\nNever deploy on a Friday.",
        ),
        (
            "\n<ide_selection>a</ide_selection> <ide_opened_file>b</ide_opened_file>Look.",
            "Look.",
        ),
        ("<system-reminder>a</system-reminder>", ""),
        ("<system-reminder>a", "<system-reminder>a"),
        (
            "<ide_selection>a</ide_selection><system-reminder>b",
            "<system-reminder>b",
        ),
        ("<system-reminders>a", "<system-reminders>a"),
        (
            "Fix it.\n<system-reminder>a</system-reminder>",
            "Fix it.\n<system-reminder>a</system-reminder>",
        ),
    ] {
        assert_eq!(claude().words(part), words, "{part}");
    }
}
