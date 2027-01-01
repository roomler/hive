//! The question of the order as a needs-you item of the kind `limit`: its words and its options
//! ([`Question::item`]), and an item of the log as a question that was put to the person
//! ([`asked`]).
//!
//! This is a pure core of the nightly mutation lane (B23).

use hive_core::account::LimitWindow;
use hive_core::needs::NeedsYouKind;
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;

use super::{Answer, Asked, Question};

/// The place of the option to continue among the options of an item that names an account to move to.
const CONTINUE: u32 = 0;

/// The place of the option to wait there.
const WAIT: u32 = 1;

/// The place of the option to wait among the options of an item about a used up order.
const WAIT_FOR_ALL: u32 = 0;

/// The place of the option to stop there.
const STOP: u32 = 1;

/// What an item says, before its words are bodies.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    /// Its kind, with the account that is used up, the window and the account to move to.
    pub kind: NeedsYouKind,
    /// The question.
    pub question: String,
    /// The options: the words of each, and what follows it.
    pub options: Vec<(String, String)>,
    /// The option that Hive recommends.
    pub recommended: Option<u32>,
    /// When the question is void: at the reset of the window, where one is known.
    pub deadline: Option<Timestamp>,
}

impl Question {
    /// The item that asks the question. `name` gives the person's name for an account.
    ///
    /// Hive recommends to wait. A standing rule may take the recommended option for the person, and a
    /// move from one subscription to another is theirs to choose. Where the order has nothing left,
    /// paying is no option of the item: the person says that in the order, with an API account placed
    /// last, and the words of the item tell them so.
    pub fn item(&self, name: &dyn Fn(hive_core::id::AccountId) -> String) -> Item {
        let left = name(self.used_up);
        let window = match &self.window {
            Some(LimitWindow::FiveHour {}) => "five-hour window".to_owned(),
            Some(LimitWindow::Weekly {}) => "weekly window".to_owned(),
            Some(LimitWindow::Reported { name }) => format!("window {name}"),
            None => "budget".to_owned(),
        };
        let (is, ends) = match &self.window {
            Some(_) => ("is used up", "that window resets"),
            None => (
                "leaves too little for this work",
                "the day of that budget ends",
            ),
        };
        // Work may start before the reset where the order has nothing left: a skip ends, or the person adds
        // an account.
        let latest = if self.move_to.is_none() {
            " at the latest"
        } else {
            ""
        };
        let until = match self.until {
            Some(_) => format!("resets{latest}"),
            None => format!("is read with room again{latest}"),
        };
        let waits = match &self.window {
            Some(_) => format!("The work waits until the {window} of {left} {until}."),
            None => format!("The work waits until {ends}, or until you change the budget."),
        };
        let waits = ("wait".to_owned(), waits);
        let (question, options, recommended) = match self.move_to.map(name) {
            Some(next) => (
                format!("The {window} of {left} {is}. Continue on {next}, or wait?"),
                vec![
                    (
                        format!("continue on {next}"),
                        format!(
                            "New sessions start on {next}, and the agents that have to leave {left} move there, until {ends}."
                        ),
                    ),
                    waits,
                ],
                WAIT,
            ),
            None => {
                let first = match self.until {
                    Some(_) => format!("The {window} of {left} resets first."),
                    None => format!("The {window} of {left} is used up, and no reset is known."),
                };
                let stops = (
                    "stop".to_owned(),
                    "The work that has no account ends, and does not start again at the reset. New work that has none ends the same way until then. A session that runs goes on.".to_owned(),
                );
                (
                    format!(
                        "No account that this work may use can take it. {first} Wait for it, or stop? An API account placed last in the order, with a budget, turns waiting into paying."
                    ),
                    vec![waits, stops],
                    WAIT_FOR_ALL,
                )
            }
        };
        let listed = |account| AccountRef::Listed { account };
        Item {
            kind: NeedsYouKind::Limit {
                used_up: Some(listed(self.used_up)),
                move_to: self.move_to.map(listed),
                window: self.window.clone(),
            },
            question,
            options,
            recommended: Some(recommended),
            deadline: self.until,
        }
    }
}

/// The question that an item of the log put to the person, or `None` where it is no item of
/// [`Question::item`]: one of another kind, or one that names no listed account. One that names no
/// window asks about the budget of an account, and only about a step.
///
/// `option` is the place of the option of the answer in force, or `None` while the item is open.
/// An option that the item does not have is no answer. An answer in the person's own words has no
/// option either, so it reads as an item that is still open: the work is held and nobody is asked
/// again, unless the caller takes such an answer for the option to wait. `until` is the end of the period of its
/// window ([`resets`]).
pub fn asked(kind: &NeedsYouKind, option: Option<u32>, until: Option<Timestamp>) -> Option<Asked> {
    let NeedsYouKind::Limit {
        used_up: Some(AccountRef::Listed { account: used_up }),
        move_to,
        window,
    } = kind
    else {
        return None;
    };
    let move_to = match move_to {
        None => None,
        Some(AccountRef::Listed { account }) => Some(*account),
        Some(AccountRef::Fingerprint { .. }) => return None,
    };
    if window.is_none() && move_to.is_none() {
        return None;
    }
    let answer = match (move_to, option) {
        (Some(_), Some(CONTINUE)) => Some(Answer::Continue),
        (Some(_), Some(WAIT)) | (None, Some(WAIT_FOR_ALL)) => Some(Answer::Wait),
        (None, Some(STOP)) => Some(Answer::Stop),
        _ => None,
    };
    Some(Asked {
        question: Question {
            used_up: *used_up,
            window: window.clone(),
            until,
            move_to,
        },
        answer,
    })
}

/// When the period of a window that ran at a time ends, by the readings of the window in the order of
/// their times, each with its time and the reset that it names: the reset in force at that time, as
/// the later readings of the same period move it, or `None` where none of them names one.
///
/// A harness may move the reset that it names by a moment within one period. An answer holds until
/// the window resets, so it goes by the last reset that was named before that reset came.
///
/// A question may be recorded at the reset or after it. The reset that has come is given then too, and
/// the question does not stand: with `None` its answer would hold in the next window, and in each one
/// after that.
pub fn resets(
    at: Timestamp,
    readings: impl IntoIterator<Item = (Timestamp, Option<Timestamp>)>,
) -> Option<Timestamp> {
    let mut until: Option<Timestamp> = None;
    for (read, resets) in readings {
        let over = until.is_some_and(|until| until <= read);
        if over && read > at {
            break;
        }
        if over {
            until = None;
        }
        until = resets.or(until);
    }
    until
}
