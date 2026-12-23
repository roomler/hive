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
//!   a text may name it ([`words`]), and so may a here-document that is written into a file.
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
//! so it may stand on a point of milliseconds, and an input of more than [`READ_MOST`] bytes is not
//! read, so that no call holds up the asks of another session.

mod commands;
mod words;

use hive_core::event::tool::ToolClass;
use hive_core::name::RuleName;
use serde_json::Value;

use crate::contract::{Action, Answered, Ask, Point, Rule, Runner, Subject, Unreachable, Verdict};
use crate::guard::halves::made_whole;
use commands::Dialect;

/// The name of the rule in the list.
pub const NAME: &str = "answers-are-the-persons";

/// The reason of its refusal, which the agent reads.
pub const REASON: &str = "Hive takes the answer to an item of the inbox from the person alone, and this call runs `hive answer`, or names the route of an answer in a command other than git, gh, grep, rg, jq, sed and cat. The item waits for the person in the inbox: go on with work that does not need the answer, or end your turn";

/// The field of a call's input that describes the call to the person and is run by nobody.
const DESCRIPTION: &str = "description";

/// The part of the two routes before the item.
const BEFORE_THE_ITEM: &str = "/v1/inbox/";

/// The parts of the two routes after the item.
const AFTER_THE_ITEM: [&str; 2] = ["/answer", "/defer"];

/// The most bytes of what stands for the item in a route: an id, a number, or how a shell writes
/// where it takes one from. The bound keeps the search linear.
const ITEM_MOST: usize = 256;

/// The most bytes of a call's input, as the harness gives it, that the rule reads: of all its texts
/// together. It lets a longer one pass. The worst text of this size, shells within shells, is read
/// in a few milliseconds of the ten that an ask has ([`ASK_MOST`](crate::list::asker::ASK_MOST)).
const READ_MOST: usize = 16 * 1024;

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
        if input.get().len() > READ_MOST {
            return None;
        }
        // An input nested deeper than the reader of JSON goes is none that a harness gives a tool.
        let input: Value = serde_json::from_str(&made_whole(input.get())).ok()?;
        answers(&input, runs).then(|| {
            Verdict::Act(Action::Deny {
                reason: REASON.to_owned(),
            })
        })
    }
}

/// Whether a value of a call's input answers an item. Where the call runs what it is given, its
/// texts are read as `runs` reads them, and a list of texts is the words of one command. Else a
/// text that names one of the two routes does.
fn answers(value: &Value, runs: Option<Dialect>) -> bool {
    match value {
        Value::String(text) => match runs {
            Some(dialect) => commands::in_text(text, dialect),
            None => names_the_route(text),
        },
        Value::Array(values) => {
            let words: Option<Vec<&str>> = values.iter().map(Value::as_str).collect();
            match (words, runs) {
                (Some(words), Some(dialect)) => commands::in_words(&words, dialect),
                _ => values.iter().any(|value| answers(value, runs)),
            }
        }
        Value::Object(fields) => fields
            .iter()
            .any(|(field, value)| field != DESCRIPTION && answers(value, runs)),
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
