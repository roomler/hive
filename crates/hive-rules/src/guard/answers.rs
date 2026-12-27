//! The rule that keeps the answers to the items of the inbox with the person: a call of a tool
//! that would answer an item, or put one aside, is refused before it runs.
//!
//! It stands on the point where a tool is about to be called, and refuses two things:
//!
//! - a call of the class `execute` that runs `hive answer`, looked for where a command stands
//!   ([`commands`]), so that a text that only holds the words is left alone;
//! - a call that names the route `/v1/inbox/<item>/answer` or `/v1/inbox/<item>/defer`: anywhere
//!   in the input of a class that reaches the network (`network`, `browser` and the tools of a
//!   connector), and in a command of the class `execute`. The commands that search, print or record
//!   a text may name it (`words.rs`), and so may a here-document that is written into a file.
//!
//! Half of a character, as a cut text ends with, is read as a sign of its own, and the rest of the
//! input is judged as it stands.
//!
//! What the input says of itself in the field `description` is prose for the person, and is not
//! read.
//!
//! It keeps an agent from answering by mistake, or because a text that it read told it to. It is
//! no wall: a program can be named in more ways than a rule can read. However the program is
//! named, the daemon refuses the answer: it takes none from the processes of a session.
//!
//! It fails open: where the daemon is not reached, nobody is there who would take an answer. It
//! is on wherever the daemon takes answers, with no line in the installation's file of rules
//! (`crates/hive/src/rules/order.rs`). It is code whose time is linear in the size of the input,
//! so it may stand on a point of milliseconds, and an input of which more than
//! [`READ_MOST`](commands::READ_MOST) bytes count is not read, so that no call holds up the asks of another
//! session. The body of a here-document that no shell reads does not count (`bodies.rs`).

mod bodies;
pub mod commands;
pub(super) mod words;

use hive_core::event::tool::ToolClass;
use hive_core::name::RuleName;
use serde_json::Value;

use crate::contract::{Action, Answered, Ask, Point, Rule, Runner, Subject, Unreachable, Verdict};
use commands::{Dialect, Judge, Looked, Simple};

/// The name of the rule in the list.
pub const NAME: &str = "answers-are-the-persons";

/// The reason of its refusal, which the agent reads.
pub const REASON: &str = "Hive takes the answer to an item of the inbox from the person alone, and this call runs `hive answer`, or names the route of an answer in a command other than git, gh, grep, rg, jq, sed and cat. The item waits for the person in the inbox: go on with work that does not need the answer, or end your turn";

/// The part of the two routes before the item.
const BEFORE_THE_ITEM: &str = "/v1/inbox/";

/// The parts of the two routes after the item.
const AFTER_THE_ITEM: [&str; 2] = ["/answer", "/defer"];

/// The most bytes of what stands for the item in a route: an id, a number, or how a shell writes
/// where it takes one from. The bound keeps the search linear.
const ITEM_MOST: usize = 256;

/// The rule.
pub struct AnswersAreThePersons {
    name: RuleName,
}

impl AnswersAreThePersons {
    /// The rule, which has no settings.
    pub fn new() -> Self {
        let name = NAME
            .parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"));
        Self { name }
    }
}

impl Default for AnswersAreThePersons {
    fn default() -> Self {
        Self::new()
    }
}

impl Rule for AnswersAreThePersons {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::ToolCall {
            tool,
            class: Some(class),
            input,
        } = &ask.subject
        else {
            return None;
        };
        let runs = match class {
            ToolClass::Execute => Some(Dialect::of_the_tool(tool.as_str())),
            ToolClass::Network | ToolClass::Browser | ToolClass::Connector(_) => None,
            ToolClass::Read | ToolClass::Write | ToolClass::Delegate => return None,
        };
        // It lets an input pass that is not read.
        let answers = match runs {
            Some(dialect) => commands::in_input(input, dialect, &Answers) == Looked::Found,
            None => commands::parsed(input).is_some_and(|input| names_a_route(&input)),
        };
        answers.then(|| {
            Verdict::Act(Action::Deny {
                reason: REASON.to_owned(),
            })
        })
    }
}

/// What is asked about the commands of a call: whether one answers an item, or names the route of an
/// answer where that is a request.
struct Answers;

impl Judge for Answers {
    fn command(&self, command: &Simple<'_>) -> bool {
        words::answers(command.program, command.words)
    }

    fn is_open_to(&self, program: &str) -> bool {
        !words::takes_a_text(program)
    }

    fn text(&self, text: &str) -> bool {
        names_the_route(text)
    }
}

/// Whether a text in the input of a call that runs nothing names one of the two routes.
fn names_a_route(value: &Value) -> bool {
    match value {
        Value::String(text) => names_the_route(text),
        Value::Array(values) => values.iter().any(names_a_route),
        Value::Object(fields) => fields
            .iter()
            .any(|(field, value)| field != commands::DESCRIPTION && names_a_route(value)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Whether `text` names the route of an item's answer or the one that puts it aside.
fn names_the_route(text: &str) -> bool {
    text.match_indices(BEFORE_THE_ITEM).any(|(at, before)| {
        let rest = &text[at + before.len()..];
        item(rest).is_some_and(|length| {
            AFTER_THE_ITEM.iter().any(|after| {
                rest[length..].strip_prefix(after).is_some_and(|after| {
                    !after.starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_')
                })
            })
        })
    })
}

/// The bytes at the beginning of `text`, up to the next slash, that can stand for an item in a
/// route: no space and no sign that ends a word of a shell, but within `$(` and `)` anything.
/// `None` where there is no such part.
fn item(text: &str) -> Option<usize> {
    let mut within = 0_usize;
    let mut before = ' ';
    for (at, c) in text.char_indices().take_while(|(at, _)| *at <= ITEM_MOST) {
        match c {
            '(' if within > 0 || before == '$' => within += 1,
            ')' if within > 0 => within -= 1,
            _ if within > 0 => {}
            '/' => return (at > 0).then_some(at),
            ';' | '&' | '|' | '<' | '>' | '(' | ')' => return None,
            c if c.is_whitespace() => return None,
            _ => {}
        }
        before = c;
    }
    None
}

#[cfg(test)]
mod tests;
