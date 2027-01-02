use hive_adapter::conversation::Whose;
use hive_orch::handoff::ask::prompt;
use hive_orch::handoff::format::Section;
use hive_orch::pack::gather::Givers;
use hive_orch::pack::tools;
use hive_rules::sanitizer::{Finder, Hit};
use serde_json::json;

use super::*;
use crate::transcript::BOUNDS;
use crate::transcript::file::Bytes;

/// A file in memory.
struct Text(Vec<u8>);

impl Bytes for Text {
    fn length(&self) -> Result<u64, UnreadWhy> {
        Ok(self.0.len() as u64)
    }

    fn read_at(&self, at: u64, most: usize) -> Result<Vec<u8>, UnreadWhy> {
        let at = usize::try_from(at).expect("a place").min(self.0.len());
        let end = self.0.len().min(at + most);
        Ok(self.0[at..end].to_vec())
    }
}

/// A vault that guards nothing.
struct Nothing;

impl Finder for Nothing {
    fn find(&self, _: &[u8]) -> Vec<Hit> {
        Vec::new()
    }

    fn longest(&self) -> usize {
        0
    }
}

fn person(text: &str) -> String {
    json!({
        "type": "user",
        "origin": {"kind": "human"},
        "message": {"role": "user", "content": text},
    })
    .to_string()
}

fn agent(text: &str) -> String {
    json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": [{"type": "text", "text": text}]},
    })
    .to_string()
}

/// The givers of a log that knows no prompt.
const NOBODY: Givers<'static> = Givers {
    first: None,
    of: &|_| None,
};

fn heard(lines: &[String], from: u64, bounds: &Bounds) -> Result<Gather, UnreadWhy> {
    let text = lines
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    let look = Look {
        file: Box::new(Text(text.into_bytes())),
        from,
    };
    let read = |line: &[u8]| Some(hive_claude::conversation::read(line, Whose::Session));
    let tools = tools::of(&hive_claude::adapter::harness());
    hear(&look, &read, tools, None, &NOBODY, bounds)
}

fn answer(lines: &[String]) -> Option<String> {
    let heard = heard(lines, 0, &BOUNDS).expect("the transcript reads");
    heard.answer().map(str::to_owned)
}

/// The answer is what the agent said last after the question, and no word from before it.
#[test]
fn the_answer_is_what_the_agent_said_last_after_the_question() {
    let mut lines = vec![person("Pick the apples."), agent("They are picked.")];
    assert_eq!(answer(&lines), None);
    lines.push(person(&prompt()));
    assert_eq!(answer(&lines), None);
    lines.push(agent("I write it now."));
    lines.push(agent("## Goal\n\nApples."));
    assert_eq!(answer(&lines).as_deref(), Some("## Goal\n\nApples."));
    // Another prompt takes it back: what the agent says then answers that one.
    lines.push(person("Count them."));
    lines.push(agent("Twelve."));
    assert_eq!(answer(&lines), None);
}

/// One walk gives the pack as well. A line that is too long to be held and one that has no end yet are
/// passed over, and lines that another account may have written are not read.
#[test]
fn one_walk_gathers_the_pack() {
    let small = Bounds {
        piece: 64,
        line: 512,
        ..BOUNDS
    };
    let first = person("Another account wrote this.");
    let lines = [
        first.clone(),
        person("Pick the apples."),
        agent(&"long ".repeat(200)),
        agent("They are picked."),
    ];
    let heard = heard(&lines, first.len() as u64 + 1, &small).expect("the transcript reads");
    let pack = heard.pack(&Nothing, &NOBODY);
    let goal = pack.sections.get(Section::Goal).expect("a goal");
    assert!(goal.contains("Pick the apples."), "{goal}");
    let all: Vec<&str> = Section::ALL
        .into_iter()
        .filter_map(|section| pack.sections.get(section))
        .collect();
    let all = all.join("\n");
    assert!(all.contains("They are picked."), "{all}");
    assert!(all.contains("could not be read"), "{all}");
    assert!(
        !all.contains("long") && !all.contains("Another account"),
        "{all}"
    );
}

#[test]
fn a_transcript_that_no_reader_knows_says_so() {
    let look = Look {
        file: Box::new(Text(b"{}\n".to_vec())),
        from: 0,
    };
    let unread = hear(&look, &|_| None, None, None, &NOBODY, &BOUNDS);
    assert_eq!(unread.map(|_| ()), Err(UnreadWhy::NoReader));
}
