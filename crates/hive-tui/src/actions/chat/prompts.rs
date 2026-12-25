//! What became of the prompts that the person sent from the field: each stands under the conversation until
//! the conversation holds it, and never beside it.
//!
//! A prompt is sent once. While it is on its way nothing else of the field goes out ([`Prompts::is_sending`]).
//! After that:
//!
//! - **Sent**: the daemon took it. It stands here until an item of the conversation holds it.
//! - **Not sent**: the daemon refused it, or nothing of it went out. Its words go back to the field.
//! - **Not known**: the daemon may have taken it. It stands here with that said, and is sent again by nobody
//!   but the person.
//! - **Never seen**: the session ended before the conversation showed it.
//!
//! The transcript names no prompt by an id that the client knows, so a prompt is found there by its words
//! ([`same`]): in an item of the person, or of nobody named, that is no older than the prompt. An item
//! settles one prompt, the first that waits, so two prompts with the same words need two items.

use hive_api::contract::transcripts::{ItemContent, SaidBy, TranscriptItem};
use hive_core::time::Timestamp;

use crate::cockpit::Undone;

/// Where a prompt stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stands {
    /// It is on its way to the daemon.
    Sending,
    /// The daemon took it.
    Sent,
    /// Nothing of it was done, for this reason.
    NotSent(String),
    /// The daemon may have taken it. This came in the place of its word.
    NotKnown(String),
    /// The daemon took it, and the session ended before the conversation showed it.
    NeverSeen,
}

/// A prompt that the conversation does not show yet.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Prompt {
    /// Its words.
    pub text: String,
    /// When the person sent it.
    pub at: Timestamp,
    /// Where it stands.
    pub stands: Stands,
}

/// The prompts that the conversation does not show yet, the first sent first.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Prompts {
    list: Vec<Prompt>,
    /// The items that settled a prompt, by their ids: none settles a second one.
    settled: Vec<String>,
}

/// Whether two texts are the same prompt: with LF as the ends of lines, and without the blanks around them,
/// which a harness may leave out.
pub fn same(one: &str, other: &str) -> bool {
    let lines = |text: &str| text.replace("\r\n", "\n").replace('\r', "\n");
    lines(one).trim() == lines(other).trim()
}

impl Prompts {
    /// Those that stand under the conversation.
    pub fn list(&self) -> &[Prompt] {
        &self.list
    }

    /// Whether one is on its way to the daemon.
    pub fn is_sending(&self) -> bool {
        self.list.iter().any(|one| one.stands == Stands::Sending)
    }

    /// Adds one that goes to the daemon now.
    pub fn send(&mut self, text: String, at: Timestamp) {
        self.list.push(Prompt {
            text,
            at,
            stands: Stands::Sending,
        });
    }

    /// Takes the end of the call of the one that is on its way.
    pub fn answered(&mut self, answer: &Result<(), Undone>) {
        let mut waiting = self.list.iter_mut();
        if let Some(one) = waiting.find(|one| one.stands == Stands::Sending) {
            one.stands = match answer {
                Ok(()) => Stands::Sent,
                Err(Undone::NotSent(why) | Undone::Refused(_, why) | Undone::Conflict(why)) => {
                    Stands::NotSent(why.clone())
                }
                Err(Undone::NotKnown(why)) => Stands::NotKnown(why.clone()),
            };
        }
    }

    /// Takes the words of the last one that was not sent, and why, for an empty field.
    pub fn take_not_sent(&mut self) -> Option<(String, String)> {
        let is = |one: &Prompt| matches!(one.stands, Stands::NotSent(_));
        let at = self.list.iter().rposition(is)?;
        let one = self.list.remove(at);
        match one.stands {
            Stands::NotSent(why) => Some((one.text, why)),
            _ => None,
        }
    }

    /// Takes back the words of the last one that is not on its way and that the person may want again: one with
    /// no good end.
    pub fn take_back(&mut self) -> Option<String> {
        let at = self.list.iter().rposition(Prompt::has_no_good_end)?;
        Some(self.list.remove(at).text)
    }

    /// Puts away the last one that may be put away. Whether there was one.
    pub fn put_away(&mut self) -> bool {
        let at = self.list.iter().rposition(Prompt::may_be_put_away);
        at.map(|at| self.list.remove(at)).is_some()
    }

    /// Finds the prompts among items of the conversation. `page` is whether they are those of a page, among
    /// them older ones, so that one without a time says nothing. Gives whether one was found.
    pub fn items(&mut self, items: &[TranscriptItem], page: bool) -> bool {
        let before = self.list.len();
        for item in items {
            let (ItemContent::Words { text }, SaidBy::Person | SaidBy::Unstated) =
                (&item.content, item.by)
            else {
                continue;
            };
            if self.settled.iter().any(|id| id == item.id.as_str()) {
                continue;
            }
            // One that was not sent, as the daemon says, is not what stands there.
            let is = |one: &Prompt| {
                !matches!(one.stands, Stands::NotSent(_))
                    && item.at.map_or(!page, |at| at >= one.at)
                    && same(&one.text, &text.text)
            };
            if let Some(at) = self.list.iter().position(is) {
                // The daemon has not answered yet where it is on its way. Its end then finds none.
                self.list.remove(at);
                self.settled.push(item.id.as_str().to_owned());
            }
        }
        before != self.list.len()
    }

    /// Hears that the session ended: what was sent and is not shown was never seen. The conversation may still
    /// show it later.
    pub fn ended(&mut self) {
        let sent = self
            .list
            .iter_mut()
            .filter(|one| one.stands == Stands::Sent);
        sent.for_each(|one| one.stands = Stands::NeverSeen);
    }
}

impl Prompt {
    /// Whether its words would be lost with it: it was not sent, or nobody knows that it was, or the session
    /// ended before it showed it.
    pub fn has_no_good_end(&self) -> bool {
        matches!(
            self.stands,
            Stands::NotSent(_) | Stands::NotKnown(_) | Stands::NeverSeen
        )
    }

    /// Whether the person may put it away: it is not on its way, and its words are not lost by that, as they
    /// would be where it was not sent.
    pub fn may_be_put_away(&self) -> bool {
        !matches!(self.stands, Stands::Sending | Stands::NotSent(_))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(second: u32) -> Timestamp {
        let text = format!("2026-12-06T10:00:{second:02}.000Z");
        text.parse().expect("a time")
    }

    fn item(id: u32, by: &str, second: Option<u32>, text: &str) -> TranscriptItem {
        serde_json::from_value(json!({
            "id": format!("{id}.0"), "at": second.map(at), "by": by, "request": null,
            "content": { "kind": "words", "text": {
                "text": text, "bytes": text.len(), "cut": false, "masked": 0,
            } },
        }))
        .expect("an item")
    }

    /// One that the daemon took at the second 10.
    fn sent(text: &str) -> Prompts {
        let mut prompts = Prompts::default();
        prompts.send(text.to_owned(), at(10));
        assert!(prompts.is_sending());
        prompts.answered(&Ok(()));
        assert!(!prompts.is_sending());
        prompts
    }

    #[test]
    fn a_prompt_stands_until_an_item_of_the_person_holds_it_and_then_no_more() {
        for by in ["person", "unstated"] {
            let mut prompts = sent("Go on.\nNow.");
            assert_eq!(prompts.list()[0].stands, Stands::Sent);
            assert!(!prompts.items(&[item(1, by, Some(11), "Go on.")], false));
            assert!(!prompts.items(&[item(2, "agent", Some(11), "Go on.\nNow.")], false));
            assert!(prompts.items(&[item(3, by, Some(11), "Go on.\r\nNow.\n")], false));
            assert_eq!(prompts.list(), []);
        }
    }

    #[test]
    fn an_older_item_with_the_same_words_is_not_the_prompt() {
        let mut prompts = sent("Go on.");
        assert!(!prompts.items(&[item(1, "person", Some(9), "Go on.")], true));
        assert!(!prompts.items(&[item(1, "person", Some(9), "Go on.")], false));
        assert!(!prompts.items(&[item(2, "person", None, "Go on.")], true));
        assert!(prompts.items(&[item(3, "person", None, "Go on.")], false));
    }

    #[test]
    fn two_prompts_with_the_same_words_need_two_items() {
        let mut prompts = sent("Go on.");
        prompts.send("Go on.".to_owned(), at(12));
        prompts.answered(&Ok(()));
        let first = item(1, "person", Some(13), "Go on.");
        assert!(prompts.items(&[first.clone(), first.clone()], false));
        assert_eq!(prompts.list().len(), 1);
        assert!(!prompts.items(&[first], true), "a page gives it again");
        assert!(prompts.items(&[item(2, "person", Some(14), "Go on.")], false));
        assert_eq!(prompts.list(), []);
    }

    #[test]
    fn an_item_that_comes_before_the_answer_of_the_daemon_settles_it_too() {
        let mut prompts = Prompts::default();
        prompts.send("Go on.".to_owned(), at(10));
        assert!(prompts.items(&[item(1, "person", Some(10), "Go on.")], false));
        prompts.answered(&Err(Undone::NotKnown("nothing came".to_owned())));
        assert_eq!(prompts.list(), []);
    }

    #[test]
    fn each_end_of_a_call_is_told_and_no_words_are_lost() {
        let why = || "why".to_owned();
        for (end, stands) in [
            (Undone::NotSent(why()), Stands::NotSent(why())),
            (Undone::Refused(422, why()), Stands::NotSent(why())),
            (Undone::Conflict(why()), Stands::NotSent(why())),
            (Undone::NotKnown(why()), Stands::NotKnown(why())),
        ] {
            let mut prompts = Prompts::default();
            prompts.send("Go on.".to_owned(), at(10));
            prompts.answered(&Err(end));
            assert_eq!(prompts.list()[0].stands, stands);
            let mut other = prompts.clone();
            let taken = matches!(stands, Stands::NotSent(_)).then(|| ("Go on.".to_owned(), why()));
            assert_eq!(other.take_not_sent(), taken);
            assert_eq!(prompts.take_back().as_deref(), Some("Go on."));
            assert_eq!(prompts.list(), []);
        }
    }

    #[test]
    fn one_whose_end_is_not_known_goes_once_the_conversation_shows_it() {
        let mut prompts = Prompts::default();
        prompts.send("Go on.".to_owned(), at(10));
        prompts.answered(&Err(Undone::NotKnown("nothing came".to_owned())));
        assert!(prompts.items(&[item(1, "person", Some(11), "Go on.")], false));
        // One that was refused is another one than what stands there.
        prompts.send("Go on.".to_owned(), at(12));
        prompts.answered(&Err(Undone::Refused(422, "off".to_owned())));
        assert!(!prompts.items(&[item(2, "person", Some(13), "Go on.")], false));
    }

    #[test]
    fn a_session_that_ended_never_showed_what_was_sent_until_it_does() {
        let mut prompts = sent("Go on.");
        assert!(
            prompts.take_back().is_none(),
            "a prompt that was sent is not taken back"
        );
        prompts.ended();
        assert_eq!(prompts.list()[0].stands, Stands::NeverSeen);
        assert!(prompts.items(&[item(1, "person", Some(11), "Go on.")], false));
        let mut prompts = sent("Go on.");
        prompts.ended();
        assert_eq!(prompts.take_back().as_deref(), Some("Go on."));
    }

    #[test]
    fn one_on_its_way_is_not_put_away() {
        let mut prompts = Prompts::default();
        prompts.send("Go on.".to_owned(), at(10));
        assert!(!prompts.put_away());
        prompts.answered(&Ok(()));
        assert!(prompts.put_away());
        assert!(!prompts.put_away());
    }

    #[test]
    fn the_last_is_put_away_and_none_that_was_not_sent() {
        let mut prompts = Prompts::default();
        let ends = [
            Ok(()),
            Err(Undone::NotKnown("no answer".to_owned())),
            Err(Undone::Refused(422, "no".to_owned())),
        ];
        for (text, end) in ["one", "two", "three"].into_iter().zip(ends) {
            prompts.send(text.to_owned(), at(10));
            prompts.answered(&end);
        }
        let stands = |prompts: &Prompts| {
            let texts = prompts.list().iter().map(|one| one.text.clone());
            texts.collect::<Vec<_>>()
        };
        assert!(prompts.put_away());
        assert_eq!(stands(&prompts), ["one", "three"]);
        assert!(prompts.put_away() && !prompts.put_away());
        assert_eq!(prompts.take_back().as_deref(), Some("three"));
    }
}
