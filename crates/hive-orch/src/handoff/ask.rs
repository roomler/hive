//! The one turn in which an agent writes its handoff: what it is asked, and what is taken from its
//! answer.
//!
//! The agent answers with the text itself and calls no tool, so the turn takes one request, needs
//! no permission and writes no file: an idle session is asked with nobody there. What the agent
//! says last in that turn is its handoff.
//!
//! A second turn would cost the context again, so nothing is asked twice. A section that the answer
//! leaves out is filled from a pack of the same session ([`Sections::filled_from`]), and the
//! handoff is complete all the same. An answer with none of the sections is no handoff ([`answer`]
//! gives `None`), and the work goes on from a pack.

use super::format::{Section, Sections};

/// The words that a handoff is asked to stay within. The next generation reads the handoff with
/// each of its requests, so its length is paid many times.
pub const WORDS: u32 = 1_200;

/// The questions with which earlier builds asked, each by the reference of its text as a body. A question that
/// the log or a transcript holds from such a build stays one: it is no word of the person, and an agent that
/// answered it without a handoff is not asked once more. Whoever changes the text of [`prompt`] adds the
/// reference of the one before, which a test of `rotation/kept.rs` names.
pub const EARLIER: [&str; 0] = [];

/// What the agent is asked for its handoff. An idle session is asked as well and may go on after it, so
/// the words do not say that the session ends.
pub fn prompt() -> String {
    let mut text = format!(
        "The work may go on in a fresh session, which knows nothing of this one but the handoff \
         that you write now. Answer with the handoff alone. Call no tool for it, and change \
         nothing.\n\n\
         Write in full sentences for a reader who was not here. Name each file by its path, each \
         command as it was run, and each number as it was measured. Say what is certain and what \
         is assumed. Leave out what the files themselves say. Stay within {WORDS} words.\n\n\
         Use these headings, in this order and with these names, and write \"None.\" under one \
         that has nothing:\n"
    );
    for section in Section::ALL {
        text.push_str("\n## ");
        text.push_str(section.heading());
        text.push('\n');
        text.push_str(asks(section));
        text.push('\n');
    }
    text
}

/// What a section is asked to hold.
const fn asks(section: Section) -> &'static str {
    match section {
        Section::Goal => {
            "What the work is for, in the words of whoever asked, and when it is done."
        }
        Section::Done => "What is finished, and what shows it.",
        Section::InFlight => "What is begun and not finished, and where it stands exactly.",
        Section::Decisions => "What was decided, by whom, and why.",
        Section::DeadEnds => {
            "What was tried and does not work, and why, so that nobody tries it again."
        }
        Section::Files => "The files that matter, each with one line on why.",
        Section::Verification => "How the work is checked, and what the last check said.",
        Section::Next => "The next steps in their order, the first of them ready to be done.",
        Section::OpenQuestions => "What nobody has answered yet, and who can.",
    }
}

/// The handoff in the answer of the agent, or `None` where the answer has none of the sections.
pub fn answer(text: &str) -> Option<Sections> {
    let sections = Sections::read(text);
    (sections.missing().len() < Section::ALL.len()).then_some(sections)
}

#[cfg(test)]
mod tests;
