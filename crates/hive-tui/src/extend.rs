//! How the parts of other blocks reach the cockpit: keys, panels over the page, and calls of the
//! API. Steering (B38) and launching (B50) build theirs in their own folders, `actions/` and
//! `launch/`, and each adds one line to [`crate::EXTENSIONS`].
//!
//! Every action is a call of the API with an actor, as on every surface: an extension never writes
//! anything itself. It answers a key with a call ([`Reply::Ask`]) or with a panel ([`Panel`]) that
//! takes keys until it closes or asks. The cockpit makes the call through the client of the
//! binary, and loads again when it is answered. A panel draws as lines of text, so an extension
//! needs no type of the library that draws.
//!
//! A key acts on what the person marked and on nothing else. The row that an extension is given is
//! the one under the mark, which stays with its item while the page changes, and none where the
//! item left ([`crate::view::View::keep`]): the extension then says that a row is to be chosen
//! ([`Reply::Say`]). A panel takes no key until the keys rest for a moment after it opened
//! ([`crate::cockpit::SETTLE_MS`]), and a paste reaches it as text alone ([`Panel::on_paste`]), so
//! neither the rest of a paste nor a key pressed too often answers its question. What became of a
//! call stands on the screen under the words that name it ([`Ask::what`]), until the next key.
//!
//! A panel that shows more than the page holds names a route ([`Panel::reads`]), which the cockpit asks
//! with `GET` alone, and it is handed the answer ([`Panel::read`]). A panel that has to hear how its call
//! ended stays open while the call is under way ([`PanelStep::Send`]), and an extension hears it with the
//! panel closed too ([`Extension::answered`]).
//!
//! The daemon answers a command with the event that records it, and the extension hears of that before it hears
//! how the call ended ([`Extension::recorded`]). What became of the call since is in the log, so an extension
//! may read for it as a panel does ([`Extension::reads`], [`Extension::read`]), one route at a time and behind
//! what a panel reads. The field of a conversation has the same three.
//!
//! An extension may give a conversation a field, in which the person writes to its session
//! ([`Extension::field`]). A panel that the field opens closes to the conversation.
//!
//! What a question says is on the screen whole before the panel takes a key. A panel that moves its
//! lines ([`Panel::moves`]) gives that up, and has to hold back its answers itself until each line
//! was in sight ([`Panel::drawn`]): one that forgets it takes an answer to words that were on no
//! frame, and nothing of the cockpit stops it.

use hive_api::contract::command::Accepted;
use hive_core::time::Timestamp;

use crate::cockpit::Undone;
use crate::load::Asked;
use crate::page::Page;
use crate::transcript::field::Field;
use crate::transcript::pages::Whose;
use crate::view::Selected;
use crate::view::keys::{Binding, Key};

/// A part of another block in the cockpit.
pub trait Extension: Sync {
    /// The keys that it binds, for the key line. A key that the view binds never reaches it.
    fn bindings(&self) -> &'static [Binding];

    /// What a key does on the selected row, or `None` where it does not take the key.
    fn on_key(&self, key: Key, selected: Option<&Selected>, page: &Page) -> Option<Reply>;

    /// The field that it gives a conversation that opens, or `None` for none. The first extension that gives
    /// one has the place under that conversation ([`crate::transcript::field`]).
    fn field(&self, whose: Whose) -> Option<Box<dyn Field>> {
        let _ = whose;
        None
    }

    /// Hears what the daemon recorded of a call that it took, by the name of the call ([`Ask::what`]): the event that
    /// holds it, and the place of the log right after it. It comes before [`Extension::answered`], and not at all
    /// for a call that is no command. Every extension hears of every call.
    fn recorded(&self, what: &str, accepted: &Accepted) {
        let _ = (what, accepted);
    }

    /// The route that the extension wants to read now, a path with its query, or `None` for none. The cockpit asks
    /// for it with `GET`, so it is one that changes nothing, one at a time and behind what a panel reads. It calls
    /// this after a call ended, after items of the open conversation, after the page changed and after each
    /// [`Extension::read`], so an extension names its route once for each time that it wants it read. After a
    /// `read` another route goes at once, and one that was asked for since the last of the other times waits for
    /// the next of them.
    fn reads(&self) -> Option<String> {
        None
    }

    /// Takes the body of the answer to its last read, or why there is none. Gives what is said of it, as of a
    /// call, or `None` for nothing.
    fn read(&self, answer: Result<Vec<u8>, Asked>) -> Option<Said> {
        let _ = answer;
        None
    }

    /// Hears how a call ended, by its name ([`Ask::what`]), before the panel that sent it does and also where
    /// that panel was closed. Every extension hears of every call, and answers for its own alone. Gives what
    /// is said under that name in place of the words of the panel and of the cockpit, or `None` for those.
    fn answered(&self, what: &str, answer: &Result<(), Undone>) -> Option<String> {
        let _ = (what, answer);
        None
    }

    /// Whether `said`, which it gave for what it read, says that what the call was for failed after the daemon took it.
    /// The sentence then stands in the place of what was said under that name before, and as that of a refusal does:
    /// the person has to see to it.
    fn has_failed(&self, said: &Said) -> bool {
        let _ = said;
        false
    }

    /// Where it keeps words that the person wrote and that were not sent, as it follows "What you wrote", or
    /// `None` where it keeps none. They are lost when Hive leaves, and a person who quits is told so once.
    fn holds_words(&self) -> Option<&'static str> {
        None
    }
}

/// What an extension has to say of what it read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Said {
    /// The name under which it is said, as that of the call that it is about.
    pub what: String,
    /// The sentence.
    pub said: String,
}

/// What an extension does with a key.
pub enum Reply {
    /// It calls the API.
    Ask(Ask),
    /// It opens a panel over the page.
    Open(Box<dyn Panel>),
    /// It does nothing, and says why in a sentence, as that a row is to be chosen first.
    Say(String),
}

/// A panel of an extension over the page, as a question with its options, or the exact command
/// that attaches to a session.
pub trait Panel: Send {
    /// The title of its frame.
    fn title(&self) -> String;

    /// Its lines at this width. A line longer than the width is cut, and lines that find no room are
    /// left out and counted. A panel takes no key but Esc and Ctrl+C while a line of it is cut or
    /// left out, so it wraps what may be long. One that moves its lines takes its keys while lines are
    /// left out ([`Panel::moves`]).
    fn lines(&self, width: u16) -> Vec<String>;

    /// Whether the panel moves its own lines through its window, as a long text under `j` and `k`.
    /// Such a panel takes a key before every line of it was on a frame. It has to hold back its answers
    /// itself until the person was shown all that they answer, and to say at which frame that was
    /// ([`Panel::drawn`]). One that does not takes an answer to words that were never in sight.
    fn moves(&self) -> bool {
        false
    }

    /// Hears after each frame how many of its lines were in sight, for a panel that takes an answer
    /// only once the person was shown what it answers. Gives whether this frame completed that, and the
    /// ones before it did not: the keys then rest from this frame on, as after the panel opened, so that
    /// no key that was read before the last line stood on the screen answers it. A frame in which the
    /// outcome of a call stands over the panel is not heard. The drawing changes nothing of the page, so
    /// a panel keeps what it learns in a cell.
    fn drawn(&self, sight: Sight) -> bool {
        let _ = sight;
        false
    }

    /// Hears that the page under it changed, so that a panel that asks about an item of the page sees
    /// that the item left or is another one now. Gives whether what it asks changed with it: it then
    /// takes no key until the keys rest, as after it opened.
    fn hears(&mut self, page: &Page) -> bool {
        let _ = page;
        false
    }

    /// The route that the panel wants to read now, a path with its query, or `None` for none. The
    /// cockpit asks for it with `GET`, so it is one that changes nothing. It calls this after the panel
    /// opened, after each [`Panel::hears`], after a conflict ([`Panel::conflicts`]) and after each
    /// [`Panel::read`], so a panel names its route once for each time that it wants it read.
    fn reads(&mut self) -> Option<String> {
        None
    }

    /// Takes the body of the answer to the last read, or why there is none. An answer to a read before it
    /// is dropped. Gives whether what the panel asks changed with it: it then takes no key until the keys
    /// rest, as after it opened. It is drawn again either way.
    fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
        let _ = answer;
        false
    }

    /// Hears that the call of [`PanelStep::Send`] did nothing, since something changed under it, with
    /// what the daemon says of it. Nothing is sent again by itself. The panel takes no key until the keys
    /// rest.
    fn conflicts(&mut self, why: &str) {
        let _ = why;
    }

    /// Hears that the daemon refused the call of [`PanelStep::Send`] and did nothing of it, with the status of
    /// its answer and what it says.
    /// Gives whether the panel stays, to say why itself: it then reads its route anew, as after a conflict,
    /// and takes no key until the keys rest. One that does not closes, and the refusal is said as of every
    /// call.
    fn refused(&mut self, status: u16, why: &str) -> bool {
        let _ = (status, why);
        false
    }

    /// What is said once the daemon took the call of [`PanelStep::Send`], under the name of the call, or
    /// `None` for the words that the cockpit has for every call. Where the person left the panel before the answer
    /// came, the cockpit says its own.
    fn taken(&self) -> Option<&'static str> {
        None
    }

    /// Hears when the next key was read from the terminal, before that key comes to [`Panel::on_key`] or
    /// [`Panel::passed`]. A panel with a field tells by it a paste that a console gives as keys, all at
    /// once, from a person who types.
    fn read_at(&mut self, read: Timestamp) {
        let _ = read;
    }

    /// What a key does. Esc closes every panel before it reaches this.
    fn on_key(&mut self, key: Key) -> PanelStep;

    /// Hears of a key that was passed over, since the keys had not rested, or of a paste that
    /// [`Panel::on_paste`] did not take, as [`Key::Other`]. Such a key does nothing by
    /// itself, but it may be a person who corrects what the key before it chose, and who confirms what
    /// they believe to have corrected. So a panel that holds a choice takes it back here. Gives whether
    /// what the panel asks changed with it: it is then drawn again, and takes no key until the keys rest.
    fn passed(&mut self, key: Key) -> bool {
        let _ = key;
        false
    }

    /// Takes a pasted text, where the panel has a field that the person types into, and gives whether
    /// it did. A paste is no key: it neither answers nor closes a panel. One that the panel did not take
    /// is another key to it all the same ([`Panel::passed`]), so that it takes a choice back.
    fn on_paste(&mut self, text: &str) -> bool {
        let _ = text;
        false
    }
}

/// What a frame showed of the lines of a panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sight {
    /// The width at which the panel gave its lines.
    pub width: u16,
    /// The rows that the frame has for them.
    pub rows: usize,
    /// How many of them were in sight whole, from the first one to the first that was cut or left out.
    pub shown: usize,
}

/// What a key does in a panel.
pub enum PanelStep {
    /// The panel stays, and is drawn again.
    Stay,
    /// The panel stays with another question, and takes no key until the keys rest, as after it
    /// opened: what a paste holds after the key that asked it does not answer it.
    Settle,
    /// The panel closes.
    Close,
    /// The panel closes, and the cockpit calls the API.
    Ask(Ask),
    /// The cockpit calls the API, and the panel stays until the call ends. Until then it takes no key but
    /// Esc and Ctrl+C. After a conflict it stays and hears of it ([`Panel::conflicts`]), and after a refusal
    /// where it says so ([`Panel::refused`]). After every other end it closes, and what became of the call is said as of every call. Where the person closed it
    /// before, a conflict is said so as well.
    Send(Ask),
}

/// A call of the API that an extension asks for: what it does, its method, its target, and its
/// body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ask {
    /// What it does and to what, in a few words, such as `pause of reviewer, 01b8eec3`. What became
    /// of the call is said under them.
    pub what: String,
    /// The method: `POST`, `PUT`, `PATCH` or `DELETE`.
    pub method: &'static str,
    /// The path with its query.
    pub target: String,
    /// The body, JSON.
    pub body: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::view::tests::{agent, block, cards, page, run};
    use crate::view::{Overlay, Step, View};

    /// An extension that binds `z` and `y`, and keeps every key that reached it.
    struct Stop {
        reached: Mutex<Vec<Key>>,
    }

    /// A call that stops the run of the selected row.
    fn stop(run: &str) -> Ask {
        Ask {
            what: "stop of the run".to_owned(),
            method: "POST",
            target: format!("/v1/runs/{run}/stop"),
            body: b"{}".to_vec(),
        }
    }

    impl Extension for Stop {
        fn bindings(&self) -> &'static [Binding] {
            &[Binding {
                keys: "z",
                does: "stop",
            }]
        }

        fn on_key(&self, key: Key, selected: Option<&Selected>, page: &Page) -> Option<Reply> {
            let _ = page;
            self.reached.lock().unwrap().push(key);
            match key {
                Key::Char('z') => {
                    let run = selected?.run()?;
                    Some(Reply::Ask(stop(&run.to_string())))
                }
                Key::Char('y') => Some(Reply::Open(Box::new(Question))),
                _ => None,
            }
        }
    }

    /// An extension after [`Stop`], which takes every key.
    struct Greedy;

    impl Extension for Greedy {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(&self, key: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
            Some(Reply::Ask(Ask {
                what: "greedy".to_owned(),
                method: "POST",
                target: format!("/v1/greedy/{key:?}"),
                body: Vec::new(),
            }))
        }
    }

    /// A panel that asks on `1`, and stays on every other key. It keeps what was pasted.
    struct Question;

    impl Panel for Question {
        fn title(&self) -> String {
            "keep the retry?".to_owned()
        }

        fn lines(&self, width: u16) -> Vec<String> {
            let _ = width;
            vec!["1 yes".to_owned(), "2 no".to_owned()]
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Char('1') => PanelStep::Ask(stop("answer")),
                Key::Char('2') => PanelStep::Close,
                _ => PanelStep::Stay,
            }
        }
    }

    #[test]
    fn an_extension_takes_a_key_that_the_view_does_not_bind() {
        let page = page(Vec::new(), vec![block(1, true, cards(1, &[0]))]);
        let first = Stop {
            reached: Mutex::new(Vec::new()),
        };
        let extensions: [&dyn Extension; 2] = [&first, &Greedy];
        let mut view = View::new();

        // A key that the view binds never reaches an extension.
        assert_eq!(
            view.on_key(Key::Char('j'), &page, &[], &extensions),
            Step::Redraw
        );
        assert!(first.reached.lock().unwrap().is_empty());

        // A key that it does not bind goes to the first extension, with the selected row.
        let step = view.on_key(Key::Char('z'), &page, &[], &extensions);
        assert_eq!(step, Step::Ask(stop(&run(1).to_string())));
        assert_eq!(*first.reached.lock().unwrap(), [Key::Char('z')]);

        // A key that the first does not take goes to the next.
        let step = view.on_key(Key::Char('w'), &page, &[], &extensions);
        assert!(matches!(step, Step::Ask(Ask { target, .. }) if target.contains("greedy")));

        // With no extension, a key that nothing binds does nothing.
        assert_eq!(view.on_key(Key::Char('w'), &page, &[], &[]), Step::Nothing);
    }

    #[test]
    fn a_panel_of_an_extension_takes_the_keys_until_it_closes_or_asks() {
        let page = page(Vec::new(), vec![block(1, true, cards(1, &[0]))]);
        let first = Stop {
            reached: Mutex::new(Vec::new()),
        };
        let extensions: [&dyn Extension; 1] = [&first];
        let mut view = View::new();
        view.selected = Some(Selected::Card(run(1), agent(1, 0)));

        assert_eq!(
            view.on_key(Key::Char('y'), &page, &[], &extensions),
            Step::Redraw
        );
        assert!(matches!(view.overlay, Some(Overlay::Panel(_))));
        // A key that the view binds goes to the panel, and does not move the selection.
        assert_eq!(
            view.on_key(Key::Char('k'), &page, &[], &extensions),
            Step::Redraw
        );
        assert_eq!(view.selected, Some(Selected::Card(run(1), agent(1, 0))));
        // The panel asks, and closes.
        assert_eq!(
            view.on_key(Key::Char('1'), &page, &[], &extensions),
            Step::Ask(stop("answer"))
        );
        assert!(view.overlay.is_none());

        // Esc closes a panel before it reaches it, and Ctrl+C quits.
        view.on_key(Key::Char('y'), &page, &[], &extensions);
        assert_eq!(view.on_key(Key::Esc, &page, &[], &extensions), Step::Redraw);
        assert!(view.overlay.is_none());
        view.on_key(Key::Char('y'), &page, &[], &extensions);
        assert_eq!(
            view.on_key(Key::Ctrl('c'), &page, &[], &extensions),
            Step::Quit
        );
    }
}
