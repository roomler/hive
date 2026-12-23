//! What goes between the cockpit and the threads that read a conversation for it.
//!
//! The cockpit asks with a [`Talk`], and what comes back is [`Handed`]: one [`Came`] in one of a few
//! places ([`Places`]). A thread that finds no place free waits until the cockpit took one, so a
//! terminal that stands still holds the conversation back, and the daemon with it, and fills no
//! memory.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

use hive_api::contract::cursor::TranscriptCursor;

use super::pages::Whose;
use super::view::Came;

/// What may wait for the cockpit at once.
const PLACES: usize = 4;

/// The number of a view that was opened, one more for each: what comes for one that was closed is
/// passed over.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Number(pub u64);

/// What the cockpit asks of the binary for a conversation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Talk {
    /// Read the end of the conversation and follow it, in the place of the one before.
    Open(Number, Whose),
    /// Read the lines before this cursor.
    Older(TranscriptCursor),
    /// Read what the event log knows of the session now.
    State,
    /// Follow no conversation any more: its stream is closed.
    Close,
}

/// The places in which what comes waits for the cockpit.
#[derive(Clone, Default)]
pub struct Places(Arc<(Mutex<usize>, Condvar)>);

/// A place that is taken, until it is dropped.
struct Place(Places);

impl Drop for Place {
    fn drop(&mut self) {
        let (taken, free) = &*self.0.0;
        *taken.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        free.notify_one();
    }
}

impl Places {
    /// Puts `came` into a place, once one is free.
    pub fn hand(&self, came: Came) -> Handed {
        let (taken, free) = &*self.0;
        let taken = taken.lock().unwrap_or_else(PoisonError::into_inner);
        let mut taken = free
            .wait_while(taken, |taken| *taken >= PLACES)
            .unwrap_or_else(PoisonError::into_inner);
        *taken += 1;
        Handed {
            came,
            place: Place(self.clone()),
        }
    }
}

/// What came for the view of a conversation, in the place that it waits in.
pub struct Handed {
    came: Came,
    place: Place,
}

impl Handed {
    /// What came. Its place is free from now on.
    pub fn take(self) -> Came {
        drop(self.place);
        self.came
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn what_waits_for_a_cockpit_that_stands_still_is_bounded() {
        let places = Places::default();
        let (sender, came) = mpsc::channel();
        let sends = std::thread::spawn(move || {
            for _ in 0..PLACES + 2 {
                let _ = sender.send(places.hand(Came::Back));
            }
        });
        let within = Duration::from_secs(60);
        let mut held: Vec<Handed> = (0..PLACES)
            .map(|_| came.recv_timeout(within).expect("a place is free"))
            .collect();
        assert!(came.try_recv().is_err(), "more came than there are places");
        // One that is taken frees its place, and so does one that is dropped with its channel.
        assert!(matches!(held.pop().map(Handed::take), Some(Came::Back)));
        held.push(came.recv_timeout(within).expect("a place is free again"));
        drop(held);
        assert!(came.recv_timeout(within).is_ok());
        sends.join().expect("the thread ends");
    }
}
