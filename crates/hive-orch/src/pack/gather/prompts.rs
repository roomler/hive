//! The prompts of a session: who gave each, and how far the agent is with it.
//!
//! Who gave a prompt comes from its line and from the log, and never from its words. Of one that neither
//! names the pack says that nobody knows who gave it. Where the two do not agree the log stands, since it
//! knows what Hive itself sent. A line that names a human says that the prompt came by the terminal, and so
//! does the brief that an agent or a schedule gave to a session that was launched in one.

use hive_adapter::{By, Raw};
use hive_core::actor::Actor;

use super::show::Words;

/// How many prompts are kept after the first. What is dropped beyond that is what the agent finished with,
/// the oldest first, and of a turn that was given more than these the oldest of them.
const KEPT: usize = 100;

/// Who gave a prompt.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Giver {
    /// The person.
    Person,
    /// Another agent.
    Agent,
    /// A schedule or a rule of Hive's.
    Hive,
    /// Nobody says who.
    Unknown,
}

impl Giver {
    const ALL: [Self; 4] = [Self::Person, Self::Agent, Self::Hive, Self::Unknown];

    pub(super) const fn says(self) -> &'static str {
        match self {
            Self::Person => "The person",
            Self::Agent => "Another agent (not the person)",
            Self::Hive => "A schedule or a rule of Hive (not the person)",
            Self::Unknown => "Nobody knows who (not taken for the person)",
        }
    }
}

impl From<&Actor> for Giver {
    fn from(actor: &Actor) -> Self {
        match actor {
            Actor::Person { .. } => Self::Person,
            Actor::Agent { .. } => Self::Agent,
            Actor::Schedule { .. } | Actor::Rule { .. } => Self::Hive,
        }
    }
}

/// Who gave the prompts that Hive sent, as the log says it. It stands before what a line says.
#[derive(Clone, Copy)]
pub struct Givers<'a> {
    /// Who gave the first prompt of the transcript, which is the brief of the launch: whoever asked for it.
    /// `None` where Hive did not launch the session or launched it with no brief, so that the line says it.
    /// [`Giver::Unknown`] where the transcript begins with the lines of another session, as that of a fork
    /// does, whose first prompt may be the brief of anybody.
    pub first: Option<Giver>,
    /// Who gave the prompt of this text, the brief of the launch among them. `None` where the log holds none
    /// of it, and [`Giver::Unknown`] where it holds it from more than one of them. It is asked for a text as
    /// the line of the transcript holds it, for a command as somebody types it, and for each without the
    /// blanks around it.
    pub of: &'a dyn Fn(&str) -> Option<Giver>,
}

impl Givers<'_> {
    /// Who gave this text, as the log says it.
    pub(super) fn gave(&self, text: &str) -> Option<Giver> {
        let bare = text.trim();
        (self.of)(text).or_else(|| (bare != text).then(|| (self.of)(bare)).flatten())
    }
}

/// How far the agent is with a prompt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum State {
    /// It has not finished with it.
    Open,
    /// The turn of it was stopped.
    Stopped,
    /// It finished a turn on it.
    Answered,
}

impl State {
    const ALL: [Self; 3] = [Self::Open, Self::Stopped, Self::Answered];

    const fn says(self) -> &'static str {
        match self {
            Self::Open => "not finished",
            Self::Stopped => "stopped, so do not go on with it unasked",
            Self::Answered => "answered already",
        }
    }
}

/// The line above a prompt.
pub(super) fn label(giver: Giver, state: State) -> String {
    format!("{}, {}:", giver.says(), state.says())
}

/// Who gave a prompt and how far the agent is with it, from the label with which a text of Hive's begins, and
/// what follows the label.
pub(super) fn labelled(text: &str) -> Option<(Giver, State, &str)> {
    Giver::ALL.into_iter().find_map(|giver| {
        State::ALL.into_iter().find_map(|state| {
            let rest = text.strip_prefix(&label(giver, state))?;
            Some((giver, state, rest.trim_start()))
        })
    })
}

/// What names the giver of a prompt.
#[derive(Clone, Copy)]
pub(super) enum Named {
    /// Its line in the transcript, as far as it does.
    Line {
        /// What the line says.
        by: By,
        /// Whether it is the first prompt of the session, which came with the launch.
        first: bool,
    },
    /// The pack that the session went on from.
    Pack(Giver),
}

/// A prompt.
#[derive(Clone)]
pub(super) struct Asked {
    pub(super) by: Named,
    pub(super) words: Words,
    /// What the log may know it by, where that is not the words as they are shown: the whole text of its line
    /// before the others.
    pub(super) sent: Vec<Raw>,
    pub(super) state: State,
    /// Whether it is of the turn that runs, or that ran last.
    pub(super) now: bool,
}

impl Asked {
    /// Who gave it.
    pub(super) fn giver(&self, givers: &Givers<'_>) -> Giver {
        let (by, first) = match self.by {
            Named::Pack(giver) => return giver,
            Named::Line { by, first } => (by, first),
        };
        let shown = match &self.words {
            Words::Raw(raw) => Some(raw),
            _ => None,
        };
        let mut texts = self.sent.iter().chain(shown);
        let told = texts.find_map(|text| givers.gave(text.as_str()));
        let told = told.or(givers.first.filter(|_| first));
        match by {
            By::Caller => Giver::Agent,
            By::Person => told.unwrap_or(Giver::Person),
            _ => told.unwrap_or(Giver::Unknown),
        }
    }
}

/// The prompts of a session.
#[derive(Clone, Default)]
pub(super) struct Prompts {
    /// The first one, which is what the work is for.
    pub(super) goal: Option<Asked>,
    /// Those after it, the latest at the end. The open ones are of one turn, so they are the latest.
    pub(super) later: Vec<Asked>,
    /// How many came before those and are not kept.
    pub(super) more: u64,
    /// Whether the agent has not finished with the document that the session began with.
    document: bool,
}

impl Prompts {
    /// Adds a prompt after the first.
    pub(super) fn push(&mut self, asked: Asked) {
        self.later.push(asked);
        if self.later.len() > KEPT {
            // The last word of the person stays, as far as the lines name it. Of a prompt that Hive sent the
            // log alone knows whose it is, and it is asked once the pack is made.
            let theirs = |asked: &Asked| {
                matches!(
                    asked.by,
                    Named::Line { by: By::Person, .. } | Named::Pack(Giver::Person)
                )
            };
            let last = self.later.iter().rposition(theirs);
            self.later.remove(usize::from(last == Some(0)));
            self.more += 1;
        }
    }

    /// Begins with a document, whose open prompts are of the first turn, as the document is where the work
    /// was `open` in it.
    pub(super) fn goes_on(&mut self, open: bool) {
        self.document = open;
        for asked in self.goal.iter_mut().chain(&mut self.later) {
            asked.now = asked.state == State::Open;
        }
    }

    /// Says how far the agent is with the prompts of the turn.
    pub(super) fn stand(&mut self, state: State) {
        for asked in self.goal.iter_mut().chain(&mut self.later) {
            if asked.now {
                asked.state = state;
            }
        }
        self.document &= state == State::Open;
    }

    /// The turn is over, and what comes next is of another.
    pub(super) fn turn(&mut self) {
        for asked in self.goal.iter_mut().chain(&mut self.later) {
            asked.now = false;
        }
    }

    /// Whether the agent has not finished with one of them.
    pub(super) fn open(&self) -> bool {
        let mut states = self.goal.iter().chain(&self.later).map(|asked| asked.state);
        states.any(|state| state == State::Open) || self.document
    }
}

/// A prompt of a pack.
pub(super) fn of_a_pack(giver: Giver, state: State, words: Words) -> Asked {
    Asked {
        by: Named::Pack(giver),
        words,
        sent: Vec::new(),
        state,
        now: false,
    }
}
