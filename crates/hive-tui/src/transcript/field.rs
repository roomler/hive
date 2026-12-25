//! The place of a field under a conversation: how a part of another block lets the person write to the
//! session whose conversation is open (B38).
//!
//! The view of the conversation draws the rows of the field under its own text and hands it what it needs
//! to know: the keys, the pastes, the lines that came, what the event log knows of the session, the page
//! under the view, and how its own calls ended. The field writes nothing to the daemon by itself: it
//! gives a call ([`Does::Send`]), which the cockpit makes as every call of an extension.
//!
//! **Who takes a key.** While the person types ([`Field::typing`]) every key goes to the field, so a
//! letter is a letter and no command. The field gives back those that move the conversation
//! ([`Does::Reads`]), and says in its own rows how to leave it. While the person reads, the keys of the
//! view go before those of the field, and the field hears of what the view does not bind.
//!
//! A field outlives its view: the cockpit keeps the one of a conversation that was closed, so that words
//! that were typed and not sent stand there when it is opened again.

use hive_api::contract::transcripts::TranscriptItem;
use hive_core::time::Timestamp;

use super::view::State;
use crate::cockpit::Undone;
use crate::draw::paint::Piece;
use crate::extend::{Ask, Panel};
use crate::page::Page;
use crate::view::keys::Key;

/// What a field does with a key or a paste.
pub enum Does {
    /// Nothing changed.
    Nothing,
    /// The field changed: it is drawn again.
    Redraw,
    /// The conversation takes this key, as while the person reads.
    Reads(Key),
    /// The cockpit makes this call. How it ends comes back by its name ([`Field::answered`]).
    Send(Ask),
    /// This panel opens over the conversation, and closes to it.
    Open(Box<dyn Panel>),
    /// Nothing is done, and this sentence says why.
    Say(String),
    /// The cockpit is left.
    Quit,
}

/// A field under a conversation.
pub trait Field: Send {
    /// Its rows at a width, at most `most` of them. What finds no room is left out, and the field says so
    /// where the person has to know of it.
    fn rows(&self, width: u16, most: u16) -> Vec<Vec<Piece>>;

    /// Whether the person types, so that every key is the field's.
    fn typing(&self) -> bool;

    /// What a key does, with the time at which it was read from the terminal.
    fn on_key(&mut self, key: Key, read: Timestamp) -> Does;

    /// Hears of a key that is a command of the view, while the person reads and before the view acts on it, with
    /// the time at which it was read. Gives whether it is one of a paste that a console gives as keys: the view
    /// then does nothing with it, and is drawn again. A field hears of each key once, here or in
    /// [`Field::on_key`].
    fn is_pasted(&mut self, key: Key, read: Timestamp) -> bool {
        let _ = (key, read);
        false
    }

    /// Takes a pasted text. It is no key, so it sends nothing.
    fn on_paste(&mut self, text: &str) -> Does {
        let _ = text;
        Does::Nothing
    }

    /// Hears of items of the conversation: those of a page, among them older ones than what the person sent,
    /// where `page` is true, else those that the harness wrote since. Gives whether the field changed.
    fn items(&mut self, items: &[TranscriptItem], page: bool) -> bool {
        let _ = (items, page);
        false
    }

    /// Hears what the event log knows of the session. Gives whether the field changed.
    fn state(&mut self, state: &State) -> bool {
        let _ = state;
        false
    }

    /// Hears of the page under the conversation, as it opens and after each change. Gives whether the field
    /// changed.
    fn hears(&mut self, page: &Page) -> bool {
        let _ = page;
        false
    }

    /// Hears how the call of the name `what` ended, which the field asked for.
    fn answered(&mut self, what: &str, answer: &Result<(), Undone>) {
        let _ = (what, answer);
    }

    /// Whether it holds words of the person that would be lost with it: typed and not sent, or sent with no
    /// good end known.
    fn holds_words(&self) -> bool {
        false
    }

    /// Whether it holds nothing that is worth to be kept for the next time that the conversation opens.
    fn is_idle(&self) -> bool {
        !self.holds_words()
    }
}
