//! Reading a line of a transcript for the person who reads the conversation: who said what, in one
//! form for every harness.
//!
//! It is apart from observing ([`crate::Adapter::observe`]), which makes events of a transcript and
//! puts no text into them. What is read here is text and becomes no event: the daemon asks for it
//! line by line while somebody looks at a conversation, and keeps none of it.
//!
//! The text is raw. An agent, a tool or the person wrote it, and it may hold a secret, markup, an
//! escape of a terminal or a mark of direction. So it stands in [`Raw`] and [`RawInput`], which
//! print how long they are and nothing of what they say, and the daemon hands nothing of them on
//! before it put the handle of the vault in the place of each value.

use core::fmt;

use hive_core::event::tool::ToolOutcome;
use hive_core::time::Timestamp;
use serde_json::value::RawValue;

/// Whose transcript a line is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Whose {
    /// The transcript of a session.
    Session,
    /// The transcript of an in-session worker, whose prompts another agent wrote.
    Worker,
}

/// What a line of a transcript is to somebody who reads the conversation.
#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    /// What was said, in the order of the line, one thing at least.
    Items(Vec<Said>),
    /// A record of the harness's own, which nobody said, such as a change of its mode. The adapter
    /// knows it. An empty line is one too.
    Passed,
    /// JSON of a form that this adapter does not know, as from a later version of the harness, in
    /// which it knows nothing that was said. Of a line that it knows in part it gives what it knows,
    /// with a [`What::Unknown`] in the place of each part that it does not.
    Unknown {
        /// The type that the line names, or `None` where it names none. It is the harness's word
        /// and may be any text.
        shape: Option<String>,
    },
    /// The line is no JSON.
    NoJson,
}

/// One thing that was said.
#[derive(Clone, PartialEq, Debug)]
pub struct Said {
    /// When, as the line states it, or `None` where it states no time.
    pub at: Option<Timestamp>,
    /// Who said it, as far as the line says so.
    pub by: By,
    /// The harness's id of the model request that it came from, where the line names one.
    pub request: Option<String>,
    /// What it is.
    pub what: What,
}

/// Who said something, as far as the line says so.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum By {
    /// The person. Only where the line itself says that a human gave it: a prompt that a hook, a
    /// schedule or another agent gave stands in the same form, and reads as the person's nowhere.
    Person,
    /// The agent whose transcript it is.
    Agent,
    /// A tool that the agent called.
    Tool,
    /// The harness.
    Harness,
    /// The agent that started this worker: the first prompt of [`Whose::Worker`].
    Caller,
    /// A prompt whose line does not say who gave it.
    Unstated,
}

/// What was said.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum What {
    /// Words: a prompt, or what the agent says.
    Words(Raw),
    /// A thought of the agent, or `None` where the harness keeps that there was one and not what
    /// it said.
    Thinking(Option<Raw>),
    /// A call of a tool.
    Call {
        /// The harness's id of the call.
        call: Option<String>,
        /// The name of the tool.
        tool: Raw,
        /// The whole input of the call.
        input: RawInput,
    },
    /// The result of a call.
    Result {
        /// The harness's id of the call that it answers.
        call: Option<String>,
        /// How the call ended, as far as the line says it: [`ToolOutcome::Failed`] where it says that
        /// there is no result and not why.
        outcome: ToolOutcome,
        /// What the tool gave back, as text, or what the harness says in its place.
        text: Raw,
    },
    /// An image, of which only this is read.
    Image {
        /// Its media type as the line states it, such as `image/png`.
        media: Option<String>,
        /// How long it is in the line, in bytes of its encoding there.
        bytes: u64,
    },
    /// The harness made the context of the session shorter here.
    Compaction {
        /// What started it, as the harness spells it.
        trigger: Option<String>,
        /// The summary, where this line holds it.
        text: Option<Raw>,
    },
    /// A part of the line that this adapter does not know, beside others that it knows, such as a
    /// block of a new type in the content of a message.
    Unknown {
        /// The type that the part names, or `None` where it names none. It is the harness's word and
        /// may be any text.
        shape: Option<String>,
        /// How long the part is in the line, in bytes of its JSON.
        bytes: u64,
    },
}

/// A text of a transcript as its line holds it, decoded and whole. It is not cut, not cleaned and not
/// sanitised, and its `Debug` prints how long it is and nothing of what it says.
#[derive(Clone, PartialEq, Eq)]
pub struct Raw(String);

impl Raw {
    /// The text `text` of a line.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text, for the one who puts the handles in the place of the values.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Raw {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Raw({} bytes)", self.0.len())
    }
}

/// The input of a call as its line holds it, whole: the text of its JSON, with the names in the order
/// in which the harness wrote them and each number as it is spelled there. So the person reads which
/// file is written before what is written into it, and no number is rounded. It is JSON, so that
/// each string in it can be searched for the values of the vault as the tool reads it, and not as
/// JSON escapes it. Its `Debug` prints how long it is and nothing of what it says.
#[derive(Clone, PartialEq, Eq)]
pub struct RawInput(String);

impl RawInput {
    /// The input `input` of a call, as it stands in the line.
    pub fn new(input: &RawValue) -> Self {
        Self(input.get().to_owned())
    }

    /// The text of its JSON, for the one who puts the handles in the place of the values.
    pub fn json(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for RawInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RawInput({} bytes)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(json: &str) -> RawInput {
        RawInput::new(serde_json::from_str(json).expect("the input is JSON"))
    }

    #[test]
    fn an_input_keeps_the_order_of_its_names_and_the_digits_of_its_numbers() {
        let text = r#"{"path":"a.txt","content":"a","at":12345678901234567890.10,"path":"b"}"#;
        assert_eq!(input(text).json(), text);
    }

    #[test]
    fn no_debug_of_a_line_says_what_was_said() {
        let said = |what| Said {
            at: None,
            by: By::Agent,
            request: None,
            what,
        };
        let words = || Raw::new("invented words");
        let line = Line::Items(vec![
            said(What::Words(words())),
            said(What::Thinking(Some(words()))),
            said(What::Call {
                call: None,
                tool: words(),
                input: input(r#"{"invented":["words",7]}"#),
            }),
            said(What::Result {
                call: None,
                outcome: ToolOutcome::Failed,
                text: words(),
            }),
            said(What::Compaction {
                trigger: None,
                text: Some(words()),
            }),
        ]);
        let printed = format!("{line:?} {line:#?}");
        assert!(!printed.contains("invented"), "{printed}");
        assert!(printed.contains("Raw(14 bytes)"), "{printed}");
        assert_eq!(words().as_str(), "invented words");
    }
}
