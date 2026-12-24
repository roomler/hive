use super::*;

/// The agent is asked for every section by the name under which it is read, so an answer in the
/// form of the question is complete.
#[test]
fn the_question_names_every_section_as_it_is_read() {
    let asked = Sections::read(&prompt());
    assert_eq!(asked.missing(), []);
    for section in Section::ALL {
        assert_eq!(asked.get(section), Some(asks(section)), "{section:?}");
    }
}

/// The question is a part of a cached prompt, so it is one text, and it asks for no tool.
#[test]
fn the_question_is_one_text_and_asks_for_no_tool() {
    assert_eq!(prompt(), prompt());
    assert!(prompt().contains("Call no tool"));
    assert!(prompt().contains("Stay within 1200 words"));
}

#[test]
fn an_answer_with_a_section_is_a_handoff_and_one_with_none_is_not() {
    let read = answer("## Next\nRender the last shot.").expect("a handoff");
    assert_eq!(read.get(Section::Next), Some("Render the last shot."));
    for text in [
        "",
        "I cannot do that.",
        "## Summary\nAll is well.",
        "## Goal\n\n",
    ] {
        assert_eq!(answer(text), None, "{text:?}");
    }
}
