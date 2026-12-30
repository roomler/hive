//! What was brought last of each question ([`Lasts`]): the memory of a picture.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use hive_core::time::Timestamp;

use super::asked::{Answer, Brought, NotRead, Question, Why};
use super::{FORGOTTEN_AFTER, Known, PLACES_KEPT, VERIFY_EVERY};

/// The answers, each under its question.
#[derive(Default)]
pub(super) struct Lasts {
    /// The number of the last pass.
    pub(super) pass: u64,
    of: HashMap<Question, Last>,
}

/// What was brought last of one question.
struct Last {
    place: u64,
    /// The last answer, and when its question was asked.
    answer: Option<(Answer, Timestamp)>,
    /// Why the disk gave none to the last question, where it answered others of that place. Of a place that gives no
    /// answer it says why, as long as there was none.
    why: Option<Why>,
    /// The number of the question.
    asked: u64,
    /// The pass in which it was brought.
    pass: u64,
    /// The last pass that asked for it.
    used: u64,
    /// The last pass in which anybody asked for it.
    touched: u64,
}

impl Lasts {
    /// Takes what became of one question of a place, where no later one was brought before. Where the place gives no
    /// answer to whoever asks so, what is known stands as it is. Where nobody knows it already, the newest word says why.
    pub(super) fn takes(&mut self, place: u64, brought: Brought) {
        let Brought {
            question,
            asked,
            at,
            outcome,
            answers,
        } = brought;
        let last = match self.of.entry(question) {
            Entry::Occupied(last) => last.into_mut(),
            Entry::Vacant(last) => last.insert(Last {
                place,
                answer: None,
                why: None,
                asked: 0,
                pass: 0,
                used: 0,
                touched: self.pass,
            }),
        };
        if last.asked > asked {
            return;
        }
        last.place = place;
        last.asked = asked;
        last.pass = self.pass;
        match outcome {
            Ok(answer) => {
                last.answer = Some((answer, at));
                last.why = None;
            }
            Err(why) if answers || last.answer.is_none() || last.why.is_some() => {
                last.why = Some(why);
            }
            Err(_) => {}
        }
    }

    /// The place of a question that was brought before.
    pub(super) fn place_of(&self, question: &Question) -> Option<u64> {
        self.of.get(question).map(|last| last.place)
    }

    /// Notes that the pass `pass` asked for it.
    pub(super) fn is_used(&mut self, question: &Question, pass: u64) {
        if let Some(last) = self.of.get_mut(question) {
            last.used = pass;
            last.touched = last.touched.max(pass);
        }
    }

    /// Whether it was brought in the pass `pass`, or later.
    pub(super) fn is_of(&self, question: &Question, pass: u64) -> bool {
        self.of.get(question).is_some_and(|last| last.pass >= pass)
    }

    /// Whether it was brought in the pass of now. Whoever asks notes that somebody did.
    pub(super) fn is_of_this_pass(&mut self, question: &Question) -> bool {
        let pass = self.pass;
        self.of.get_mut(question).is_some_and(|last| {
            last.touched = pass;
            last.pass == pass
        })
    }

    /// What is known of a question, where `is_silent` says whether its place gives no answer now: the last answer, however
    /// old it is. Where the place answered since and this one question gave none, something else may be there now, so
    /// nobody knows it any more, also where the place goes silent after that.
    pub(super) fn says(
        &self,
        question: &Question,
        is_silent: impl Fn(u64) -> bool,
    ) -> Result<Known<Answer>, NotRead> {
        let not_read = |why| NotRead {
            at: question.path().to_owned(),
            why,
        };
        let last = self.of.get(question).ok_or_else(|| not_read(None))?;
        match (&last.answer, &last.why) {
            (Some((given, asked)), None) => Ok(Known {
                given: given.clone(),
                brought: *asked,
                is_silent: is_silent(last.place),
            }),
            (_, why) => Err(not_read(why.clone())),
        }
    }

    /// What the pass that begins has brought ahead, each with its place: what the pass before asked, and what the last
    /// full reading of every file asked where the next one is due.
    pub(super) fn is_wanted(&self) -> impl Iterator<Item = (u64, &Question)> {
        let pass = self.pass;
        let is_wanted = move |(question, last): &(&Question, &Last)| {
            last.used > 0
                && (question.is_of_each_pass() && last.used + 1 == pass
                    || !question.is_of_the_ingest() && last.used + VERIFY_EVERY == pass)
        };
        let wanted = self.of.iter().filter(is_wanted);
        wanted.map(|(question, last)| (last.place, question))
    }

    /// Forgets what nobody asks for. The answers of the places of which `is_silent` says that they give none now stay.
    pub(super) fn forgets(&mut self, is_silent: impl Fn(u64) -> bool) {
        let pass = self.pass;
        self.of.retain(|question, last| {
            last.touched + FORGOTTEN_AFTER > pass
                || last.answer.is_some() && (question.is_of_the_ingest() || is_silent(last.place))
        });
        let of_places = (self.of.iter())
            .filter(|(question, last)| question.is_of_the_ingest() && !is_silent(last.place));
        let mut touched: Vec<u64> = of_places.map(|(_, last)| last.touched).collect();
        if touched.len() > PLACES_KEPT {
            touched.sort_unstable();
            let oldest = touched[touched.len() - PLACES_KEPT];
            self.of.retain(|question, last| {
                !question.is_of_the_ingest() || last.touched >= oldest || is_silent(last.place)
            });
        }
    }

    /// The places of which something is kept.
    pub(super) fn places(&self) -> impl Iterator<Item = u64> {
        self.of.values().map(|last| last.place)
    }

    /// How many answers are kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.of.len()
    }
}
