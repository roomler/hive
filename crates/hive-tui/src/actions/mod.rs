//! Steering from the terminal UI (B38, `docs/concepts/cockpit.md`, Panels): stop and pause the
//! session of the marked row, and answer its item of the inbox or put it aside ([`inbox`]).
//!
//! Every action is a command of the API, as on the command line (`hive steer`) and in the
//! browser, and the cockpit sends it through the client of the binary ([`crate::extend`]): this
//! module only says which call a key makes.
//!
//! - `s` stops the session, `POST /v1/sessions/<session>/stop`.
//! - `z` pauses it, `POST /v1/sessions/<session>/interrupt`: the turn is interrupted, and the
//!   session waits for its next prompt, which undoes the pause.
//! - `r` opens the standing rules that the definition files declare, to be read and confirmed as a
//!   whole ([`rules::panel`]). It needs no marked row.
//!
//! The conversation of a session has a field, in which the person writes to it ([`chat`]).
//!
//! None of these keys sends anything by itself. The first two open a question ([`Confirm`]) that names the action, the
//! agent, its run with the path of its project, the session, and its node where the installation has
//! more than one. Enter confirms it, and every other key closes it and does nothing else, so a key
//! held down and a word typed into the wrong window send nothing. The question is drawn whole or takes
//! no answer, so a name that is wider than it goes on in the next line. What became of the command
//! stands on the screen under the same words ([`Ask::what`]).
//!
//! No key sets a budget. What the command line says of one stands in [`budget`].
//!
//! The session of a row is that of an item of NEEDS YOU, or the live one of a card
//! ([`Page::session_of`]). Where no row is marked, or the marked row has no live session, a key
//! says so and does nothing.

pub mod budget;
pub mod chat;
pub mod inbox;

use hive_api::contract::command::Accepted;
use hive_core::id::NodeId;

use crate::cockpit::Undone;
use crate::draw::layout::{cut_path, wrap};
use crate::extend::{Ask, Extension, Panel, PanelStep, Reply, Said};
use crate::load::Asked;
use crate::page::{Held, Page};
use crate::transcript::field::Field;
use crate::transcript::pages::Whose;
use crate::view::Selected;
use crate::view::keys::{Binding, Key};

pub mod rules;
pub mod start;

/// The steering of the cockpit, which `crate::EXTENSIONS` names.
pub struct Steer;

/// The keys of [`Steer`], for the key line.
pub const BINDINGS: &[Binding] = &[
    Binding {
        keys: "a",
        does: "answer",
    },
    Binding {
        keys: "d",
        does: "put aside",
    },
    Binding {
        keys: "s",
        does: "stop",
    },
    Binding {
        keys: "z",
        does: "pause",
    },
    Binding {
        keys: "r",
        does: "rules",
    },
    Binding {
        keys: "n",
        does: "new session",
    },
];

/// What a key says where no row is marked.
pub const CHOOSE: &str = "Choose a row first: a key acts on the marked row.";

/// What a key says on a row with no live session.
pub const NO_SESSION: &str = "The marked row has no live session.";

/// What a key does to a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// It ends, with the processes that it started.
    Stop,
    /// Its turn is interrupted.
    Pause,
}

impl Action {
    /// Its word.
    pub fn word(self) -> &'static str {
        match self {
            Action::Stop => "stop",
            Action::Pause => "pause",
        }
    }

    /// The last segment of its path in the API.
    fn path(self) -> &'static str {
        match self {
            Action::Stop => "stop",
            Action::Pause => "interrupt",
        }
    }

    /// What comes of it.
    fn comes(self) -> &'static str {
        match self {
            Action::Stop => "It stops, with the processes that it started. This cannot be undone.",
            Action::Pause => "Its turn is interrupted, and it waits for its next prompt.",
        }
    }
}

/// The call that does `action` to a session, named by the action, the agent, the run, the end of
/// the session's id, and the node where the installation has more than one. The start of an id is the
/// time that it was made at, which two sessions share that started together; its end is of this one
/// alone.
pub fn ask(action: Action, held: &Held) -> Ask {
    let id = held.session.to_string();
    let end = end_of(&id);
    let node = held.node.as_ref().map(|node| on(node));
    Ask {
        what: format!(
            "{} of {}, {}, session {end}{}",
            action.word(),
            held.who,
            held.run_path,
            node.unwrap_or_default()
        ),
        method: "POST",
        target: format!("/v1/sessions/{id}/{}", action.path()),
        body: Vec::new(),
    }
}

/// The characters of the end of an id that name what it is of.
const SHORT: usize = 8;

/// The end of an id.
fn end_of(id: &str) -> &str {
    &id[id.len().saturating_sub(SHORT)..]
}

/// The node in the words of a command: its name, or the end of its id where it has none, so that the
/// words fit the line that they stand on.
fn on(node: &str) -> String {
    let node = node.parse::<NodeId>().map_or(node, |_| end_of(node));
    format!(", node {node}")
}

impl Extension for Steer {
    fn recorded(&self, what: &str, accepted: &Accepted) {
        start::recorded(what, accepted);
    }

    fn reads(&self) -> Option<String> {
        start::reads()
    }

    fn read(&self, answer: Result<Vec<u8>, Asked>) -> Option<Said> {
        start::read(answer)
    }

    fn has_failed(&self, said: &Said) -> bool {
        start::has_failed(said)
    }

    fn answered(&self, what: &str, answer: &Result<(), Undone>) -> Option<String> {
        start::answered(what, answer)
    }

    fn holds_words(&self) -> Option<&'static str> {
        start::holds_words()
    }

    fn bindings(&self) -> &'static [Binding] {
        BINDINGS
    }

    fn on_key(&self, key: Key, selected: Option<&Selected>, page: &Page) -> Option<Reply> {
        let action = match key {
            Key::Char('s') => Action::Stop,
            Key::Char('z') => Action::Pause,
            Key::Char('a' | 'd') => {
                return Some(match selected {
                    Some(selected) if key == Key::Char('a') => inbox::answer(selected, page),
                    Some(selected) => inbox::aside(selected, page),
                    None => Reply::Say(CHOOSE.to_owned()),
                });
            }
            Key::Char('r') => return Some(Reply::Open(Box::new(rules::panel::Rules::new()))),
            Key::Char('n') => {
                return Some(Reply::Open(Box::new(start::Start::new(selected, page))));
            }
            _ => return None,
        };
        let Some(selected) = selected else {
            return Some(Reply::Say(CHOOSE.to_owned()));
        };
        let Some(held) = page.session_of(selected) else {
            return Some(Reply::Say(NO_SESSION.to_owned()));
        };
        Some(Reply::Open(Box::new(Confirm::of(action, held))))
    }

    fn field(&self, whose: Whose) -> Option<Box<dyn Field>> {
        Some(Box::new(chat::Chat::new(whose)))
    }
}

/// The columns of a label in a question, with the gap after it.
const LABEL: u16 = 9;

/// `text` behind `label`, in lines of `room` columns after it.
fn labelled(label: &str, text: &str, room: u16) -> Vec<String> {
    let labels = core::iter::once(label).chain(core::iter::repeat(""));
    let line = |(label, text): (&str, String)| format!("{label:<0$}{text}", usize::from(LABEL));
    labels.zip(wrap(text, room)).map(line).collect()
}

/// What the question says where another key came before the keys had rested.
pub const LEFT: &str = "Another key came, so nothing is sent. Any key leaves it.";

/// The question before an action.
pub struct Confirm {
    /// What it does.
    pub action: Action,
    /// To which session.
    pub held: Held,
    /// Whether another key came before the keys had rested. It would have left the question, so the
    /// question takes no Enter after it.
    left: bool,
}

impl Confirm {
    /// The question before `action` on `held`.
    pub fn of(action: Action, held: Held) -> Self {
        Self {
            action,
            held,
            left: false,
        }
    }
}

impl Panel for Confirm {
    fn title(&self) -> String {
        format!("{} {}?", self.action.word(), self.held.who)
    }

    fn lines(&self, width: u16) -> Vec<String> {
        let room = width.saturating_sub(LABEL);
        let run = cut_path(&self.held.run_path, room);
        let session = self.held.session.to_string();
        let mut lines = labelled("agent", &self.held.who, room);
        lines.extend(labelled("run", &run, room));
        lines.extend(labelled("session", &session, room));
        if let Some(node) = &self.held.node {
            lines.extend(labelled("node", node, room));
        }
        lines.push(String::new());
        lines.extend(wrap(self.action.comes(), width));
        lines.push(String::new());
        lines.push(if self.left {
            LEFT.to_owned()
        } else {
            format!(
                "enter  {} it    any other key  leave it",
                self.action.word()
            )
        });
        lines
    }

    fn on_key(&mut self, key: Key) -> PanelStep {
        match key {
            Key::Enter if !self.left => PanelStep::Ask(ask(self.action, &self.held)),
            _ => PanelStep::Close,
        }
    }

    fn passed(&mut self, key: Key) -> bool {
        key != Key::Enter && !core::mem::replace(&mut self.left, true)
    }
}

#[cfg(test)]
pub(crate) mod tests;
