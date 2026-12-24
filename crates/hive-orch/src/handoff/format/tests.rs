use hive_core::strategy::config;
use proptest::prelude::*;
use proptest::sample::select;

use super::*;

fn front() -> Front {
    Front {
        agent: "media-ep26/finish-1".to_owned(),
        run: "media-ep26".to_owned(),
        generation: Generation::new(4).expect("g4"),
        from: From {
            harness: "claude-code".parse().expect("a harness"),
            tier: Some(Tier::Standard),
            account: Some("personal-max".to_owned()),
            node: Some("laptop".to_owned()),
        },
        cause: RotationCause::Context,
    }
}

/// The page of rotation, and the example of a handoff on it.
fn example() -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/concepts/rotation.md");
    let page = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n");
    page.split("```markdown\n")
        .nth(1)
        .and_then(|example| example.split("```").next())
        .expect("the page of rotation shows a handoff")
        .to_owned()
}

/// The front matter, the title and the headings are those of the page, in its order. The blank lines
/// between them are no part of the format.
#[test]
fn a_handoff_is_written_as_the_page_shows_it() {
    let written = write(Title::Handoff, &front(), &Sections::default());
    let lines: Vec<&str> = written
        .lines()
        .filter(|line| !line.is_empty() && *line != NOTHING)
        .collect();
    let page = example();
    let shown: Vec<&str> = page.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines, shown);
}

#[test]
fn a_pack_says_that_it_is_one_and_what_no_event_says_is_left_out() {
    let front = Front {
        generation: Generation::FIRST,
        from: From {
            tier: None,
            account: None,
            node: None,
            ..front().from
        },
        cause: RotationCause::Loss,
        ..front()
    };
    let written = write(Title::Pack, &front, &Sections::default());
    assert!(
        written.starts_with(
            "---\nagent: media-ep26/finish-1\nrun: media-ep26\ngeneration: 1\nfrom: { harness: claude-code }\ncause: loss\n---\n# Pack g1 to g2\n\n## Goal\n\nNothing was recorded.\n"
        ),
        "{written}"
    );
}

/// A name that YAML would read as something else, or that would end the front matter or its line,
/// stands in quotes on one line.
#[test]
fn a_name_never_breaks_the_front_matter() {
    for (name, spelled) in [
        ("laptop", "laptop"),
        ("no", "\"no\""),
        ("Null", "\"Null\""),
        ("12", "\"12\""),
        ("", "\"\""),
        ("a b", "\"a b\""),
        ("a: b", "\"a: b\""),
        ("a, node: b }", "\"a, node: b }\""),
        ("---\n# x", "\"---\\n# x\""),
        ("say \"hi\"", "\"say \\\"hi\\\"\""),
    ] {
        assert_eq!(value(name), spelled, "{name:?}");
    }
}

/// The events stand: whatever the front matter of a document says, what is read of it is the same.
#[test]
fn the_front_matter_is_never_read_back() {
    let mut sections = Sections::default();
    sections.set(Section::Goal, "Finish the film.");
    let written = write(Title::Handoff, &front(), &sections);
    let read = Sections::read(&written);
    assert_eq!(read.get(Section::Goal), Some("Finish the film."));
    let changed = written
        .replace("cause: context", "cause: loss\ngoal: another")
        .replace("generation: 4", "generation: 9")
        .replace("# Handoff g4 to g5", "# Pack g8 to g9");
    assert_ne!(changed, written);
    assert_eq!(Sections::read(&changed), read);
    let (_, body) = written.split_once("# Handoff").expect("a title");
    assert_eq!(Sections::read(body), read);
}

/// The headings as agents write them.
#[test]
fn a_heading_is_read_however_it_is_written() {
    for line in [
        "## In flight",
        "# IN FLIGHT",
        "### 3. In flight:",
        "##  in flight ##",
        "  ## In flight  ",
    ] {
        assert_eq!(Section::of_line(line), Some(Section::InFlight), "{line:?}");
    }
    assert_eq!(Section::of_line("## Next steps"), Some(Section::Next));
    for line in [
        "In flight",
        "##In flight",
        "## In flight of the bird",
        "    ## In flight",
        "- ## In flight",
        "##",
        "",
    ] {
        assert_eq!(Section::of_line(line), None, "{line:?}");
    }
}

#[test]
fn what_an_agent_writes_is_read_section_by_section() {
    let read = Sections::read(
        "Here is the handoff.\n\n## Goal\n\nFinish the film.\n\n### Why\n\nIt is late.\n\n## Files\n\n    a.rs\n- b.rs\n\n## Verification\n\n```sh\n## Next\ncargo test\n```\n\n## Next\n\n## Goal\n\nAnd its poster.\n",
    );
    assert_eq!(
        read.get(Section::Goal),
        Some("Finish the film.\n\n### Why\n\nIt is late.\n\nAnd its poster."),
        "a heading that is none of the nine stays, and a section that comes twice is one"
    );
    assert_eq!(read.get(Section::Files), Some("    a.rs\n- b.rs"));
    assert_eq!(
        read.get(Section::Verification),
        Some("```sh\n## Next\ncargo test\n```"),
        "a line in a fence is no heading"
    );
    assert_eq!(read.get(Section::Next), None, "an empty section is none");
    assert_eq!(
        read.missing(),
        [
            Section::Done,
            Section::InFlight,
            Section::Decisions,
            Section::DeadEnds,
            Section::Next,
            Section::OpenQuestions,
        ]
    );
}

#[test]
fn an_answer_in_a_fence_as_a_whole_is_read_inside_it() {
    for (open, close) in [("```markdown", "```"), ("~~~~", "~~~~"), ("```", "")] {
        let read = Sections::read(&format!(
            "Here it is:\n{open}\n## Goal\nFinish.\n## Next\nThe end.\n{close}\nThat is all."
        ));
        assert_eq!(read.get(Section::Goal), Some("Finish."), "{open}");
        let next = read.get(Section::Next).expect("the section Next");
        assert!(next.starts_with("The end."), "{open}: {next:?}");
        assert!(!next.contains(&open[..3]), "{open}: {next:?}");
    }
    assert_eq!(Sections::read("```\nno section\n```"), Sections::default());
}

/// A text that Hive puts into a section, such as the last words of an agent, holds headings and
/// open fences of its own.
#[test]
fn a_text_never_reaches_out_of_its_section() {
    let mut sections = Sections::default();
    sections.set(Section::Done, "## Next\nSay goodbye.\n```rust\nfn cut(");
    sections.set(Section::Next, "Go on.");
    let read = Sections::read(&write(Title::Pack, &front(), &sections));
    assert_eq!(
        read.get(Section::Done),
        Some("**Next**\nSay goodbye.\n```rust\nfn cut(\n```")
    );
    assert_eq!(read.get(Section::Next), Some("Go on."));
}

/// The next generation tells the document that it began with from a prompt.
#[test]
fn a_document_is_told_from_any_other_text() {
    let written = write(Title::Pack, &front(), &Sections::default());
    assert!(is_document(&written));
    assert!(is_document(&written.replace("# Pack g4", "# Handoff g4")));
    for other in [
        written.replace("# Pack g4 to g5", "# Notes"),
        written.replace("## Dead ends", "Dead ends"),
        "# Pack g4 to g5".to_owned(),
        String::new(),
    ] {
        assert!(!is_document(&other), "{other}");
    }
}

#[test]
fn a_gap_is_filled_and_nothing_that_the_agent_wrote_is_replaced() {
    let mut own = Sections::default();
    own.set(Section::Goal, "The agent's goal.");
    let mut pack = Sections::default();
    pack.set(Section::Goal, "The goal of the pack.");
    pack.set(Section::Files, "a.rs");
    let filled = own.filled_from(&pack);
    assert_eq!(filled.get(Section::Goal), Some("The agent's goal."));
    assert_eq!(filled.get(Section::Files), Some("a.rs"));
}

#[test]
fn no_debug_of_the_sections_says_what_they_say() {
    let mut sections = Sections::default();
    sections.set(Section::Goal, "invented words");
    let printed = format!("{sections:?}");
    assert!(!printed.contains("invented"), "{printed}");
    assert!(printed.contains("Goal: 14"), "{printed}");
}

/// Texts of lines that a format like this one could trip over.
fn text() -> impl Strategy<Value = String> {
    let line = select(vec![
        "",
        " ",
        "words",
        "    code",
        "---",
        "# Pack g1 to g2",
        "## Goal",
        "### 2. Next:",
        "##",
        "```",
        "```rust",
        "````",
        "~~~",
        "~~~ x",
        "`` ` ``",
        "``` a ``` b",
        "- item",
        "**Next**",
        "\u{2028}",
        "a\u{b}b",
    ]);
    proptest::collection::vec(line, 0..9).prop_map(|lines| lines.join("\n"))
}

proptest! {
    #![proptest_config(config())]

    /// Whatever stands in the sections, the document that is written reads as the same sections.
    #[test]
    fn what_is_written_reads_as_it_was(texts in proptest::collection::vec(text(), 9)) {
        let mut sections = Sections::default();
        for (section, text) in Section::ALL.into_iter().zip(&texts) {
            sections.set(section, text);
        }
        let read = Sections::read(&write(Title::Handoff, &front(), &sections));
        for section in Section::ALL {
            prop_assert_eq!(read.get(section), sections.get(section));
        }
    }

    /// Whatever an agent answers, the sections read of it hold no section within another, so that
    /// writing them again changes nothing.
    #[test]
    fn an_answer_settles_at_once(answer in text(), more in text()) {
        let read = Sections::read(&format!("## Goal\n{answer}\n## Files\n{more}"));
        let written = write(Title::Handoff, &front(), &read);
        prop_assert_eq!(Sections::read(&written), read);
        prop_assert!(is_document(&written));
    }
}
