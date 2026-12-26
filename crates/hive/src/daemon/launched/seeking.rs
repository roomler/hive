//! What the vault guards and what `sanitizer.toml` adds, on its way to the keepers of the sessions that
//! run.
//!
//! A keeper masks what its session writes by what it was handed ([`super::keeper`]). A value that the person
//! puts into the vault later is none of that. So while the part holds sessions, a thread of its own looks
//! every [`LOOK`] milliseconds of the daemon's clock whether the vault or the file changed
//! ([`HomeSanitizer::stands`]), which reads neither, and hands what changed to the keeper of each session
//! ([`super::spawn::seek`]).
//!
//! - **Each session has a thread of its own for it**, and one at a time: a keeper that gives no answer is
//!   waited for ([`super::spawn::ANSWER_WAIT`]), and holds up no other session.
//! - **It is tried again until the keeper took it**, every [`AGAIN`] milliseconds, also where the vault could
//!   not be read. While `sanitizer.toml` alone does not read, the keeper takes the values of the vault and is
//!   asked again for the rest. What changes meanwhile is tried at the next look.
//! - **A session that the part takes up again is handed what holds then**, at the first look, since the vault
//!   may have changed while no daemon ran. So is one that the part launched, though its start did it already.
//! - **The daemon's log says what was not taken**, once for each reason, and that it was taken after that.
//!
//! So a new value can stand in what a session writes for as long as a look is away and the handing over
//! takes, and what was written before stays as it is.

use std::collections::BTreeMap;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, MutexGuard, PoisonError};

use hive_core::clock::Clock;
use hive_core::id::SessionId;

use super::part::{Shared, paused};
use super::spawn::{gave_way, seek};
use crate::daemon::diagnostics::Diagnostics;
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::keeping::Stands;

/// How long, in milliseconds by the daemon's clock, it is from one look at the vault and the file to the next.
pub const LOOK: u64 = 1_000;

/// How long, in milliseconds by the daemon's clock, a keeper that did not take it is left before it is asked
/// again.
pub const AGAIN: u64 = 5_000;

/// The thread of the part that hands it over (the module doc).
pub(super) struct Seeker {
    pub(super) shared: Arc<Shared>,
    pub(super) sanitizer: HomeSanitizer,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) diagnostics: Diagnostics,
    pub(super) open: Arc<AtomicBool>,
}

impl Seeker {
    /// Looks and hands over until the part shuts, which ends `pauses`.
    pub(super) fn run(&self, pauses: &Receiver<()>) {
        *self.shared.handed_over() = HandedOver::default();
        loop {
            let running = self.shared.running_folders();
            let looked = (!running.is_empty()).then(|| self.sanitizer.stands());
            let due = self.shared.handed_over().looks(&running, looked.as_ref());
            for (session, stands) in due {
                self.hand(session, running[&session].clone(), stands);
            }
            if !paused(&*self.clock, LOOK, pauses, &self.open) {
                return;
            }
            self.shared.handed_over().now += LOOK;
        }
    }

    /// Hands it to the keeper of `session` on a thread of its own, which keeps what came of it.
    fn hand(&self, session: SessionId, folder: PathBuf, stands: Stands) {
        let sanitizer = self.sanitizer.clone();
        let (open, shared) = (Arc::clone(&self.open), Arc::clone(&self.shared));
        let (diagnostics, of) = (self.diagnostics.clone(), stands.clone());
        let begun = std::thread::Builder::new()
            .name("hive-launched-seek".into())
            .spawn(move || {
                // A fault of this build must not leave the session waiting for an answer for ever.
                let asked = panic::catch_unwind(AssertUnwindSafe(|| seek(&folder, &sanitizer)));
                let fault = |_| Err(io::Error::other("the ask stopped on a fault of this build"));
                let words = shared
                    .handed_over()
                    .told(session, of, asked.unwrap_or_else(fault));
                if let Some(words) = words.filter(|_| open.load(Ordering::SeqCst)) {
                    diagnostics.say(words);
                }
            });
        if let Err(error) = begun {
            let words = self.shared.handed_over().told(session, stands, Err(error));
            if let Some(words) = words {
                self.diagnostics.say(words);
            }
        }
    }
}

impl Shared {
    /// What each session was handed. It is held only to read or to write that.
    pub(super) fn handed_over(&self) -> MutexGuard<'_, HandedOver> {
        self.handed_over
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// What each session that runs was handed.
#[derive(Default)]
pub(super) struct HandedOver {
    of: BTreeMap<SessionId, Hand>,
    /// How the vault and the file stood at the last look.
    stands: Option<Stands>,
    /// The milliseconds by the daemon's clock that the pauses between the looks counted.
    now: u64,
}

/// What one session was handed.
#[derive(Default)]
struct Hand {
    /// What its keeper took last.
    took: Option<Stands>,
    /// What its keeper did not take, and when it is tried again.
    not_taken: Option<(Stands, u64)>,
    /// Whether it is asked now.
    is_asked: bool,
    /// Why it did not take it, as the log said it last, until it takes it.
    said: Option<String>,
}

impl HandedOver {
    /// The sessions whose keeper took what held at the last look.
    pub(super) fn all(&self) -> Vec<SessionId> {
        let took = |hand: &Hand| hand.took.is_some() && hand.took == self.stands;
        let handed = self.of.iter().filter(|(_, hand)| took(hand));
        handed.map(|(session, _)| *session).collect()
    }

    /// Takes how the vault and the file stand now, with the sessions that are `running`, forgets each other
    /// session, and gives those whose keeper is to be asked now.
    fn looks(
        &mut self,
        running: &BTreeMap<SessionId, PathBuf>,
        stands: Option<&Stands>,
    ) -> Vec<(SessionId, Stands)> {
        self.of.retain(|session, _| running.contains_key(session));
        self.stands = stands.cloned();
        let Some(stands) = stands else {
            return Vec::new();
        };
        let due = running
            .keys()
            .filter(|session| self.is_due(**session, stands));
        due.map(|session| (*session, stands.clone())).collect()
    }

    /// Whether the keeper of `session` is to be asked now to take what `stands`. It then counts as asked until
    /// [`HandedOver::told`].
    fn is_due(&mut self, session: SessionId, stands: &Stands) -> bool {
        let now = self.now;
        let hand = self.of.entry(session).or_default();
        let waits =
            (hand.not_taken.as_ref()).is_some_and(|(tried, again)| tried == stands && now < *again);
        let is_due = !hand.is_asked && !waits && hand.took.as_ref() != Some(stands);
        hand.is_asked |= is_due;
        is_due
    }

    /// Takes what came of the ask of `session` to take what `stands`, and gives what the daemon's log is to say
    /// of it.
    fn told(
        &mut self,
        session: SessionId,
        stands: Stands,
        result: io::Result<bool>,
    ) -> Option<String> {
        let now = self.now;
        let hand = self.of.get_mut(&session)?;
        hand.is_asked = false;
        match result {
            Ok(lost) => {
                hand.took = Some(stands);
                hand.not_taken = None;
                let before = hand.said.take();
                let took = before.map(|_| {
                    format!(
                        "launched: what the session {session} writes is searched for secrets by what the vault and sanitizer.toml hold now"
                    )
                });
                if lost { Some(gave_way(&session)) } else { took }
            }
            Err(why) => {
                let words = format!(
                    "launched: what the session {session} writes is searched for secrets by what its keeper was given before, and not by what the vault and sanitizer.toml hold now ({why}); the keeper is told of it every {} s until it takes it",
                    AGAIN / 1_000
                );
                hand.not_taken = Some((stands, now + AGAIN));
                let is_new = hand.said.as_ref() != Some(&words);
                is_new.then(|| {
                    hand.said = Some(words.clone());
                    words
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitizer::tests::{HANDLE, VALUE, guarding};
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;

    fn session(n: u8) -> SessionId {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        SessionId::new(at, [n; RANDOM_BYTES])
    }

    /// How a vault stands before a change and after it.
    fn before_and_after() -> (Stands, Stands) {
        let (sanitizer, told, _) = guarding();
        let before = sanitizer.stands();
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
        (before, sanitizer.stands())
    }

    /// A keeper is asked once for each change, and not again while it is asked.
    #[test]
    fn a_keeper_is_handed_each_change_once() {
        let (before, after) = before_and_after();
        let (one, two) = (session(1), session(2));
        let mut over = HandedOver::default();
        assert!(over.is_due(one, &before), "it was handed nothing yet");
        assert!(!over.is_due(one, &before), "it is asked now");
        assert!(!over.is_due(one, &after), "it is asked now");
        assert!(over.is_due(two, &before), "one holds up no other");
        assert_eq!(over.told(one, before.clone(), Ok(false)), None);
        assert!(!over.is_due(one, &before), "nothing changed");
        assert!(over.is_due(one, &after), "the vault changed");
        assert_eq!(over.told(one, after.clone(), Ok(false)), None);
        over.now = 1_000_000;
        assert!(!over.is_due(one, &after));
        // One that is held no more is forgotten, and what comes of its ask says nothing.
        let running = BTreeMap::from([(one, PathBuf::new())]);
        assert_eq!(over.looks(&running, Some(&after)), []);
        assert_eq!(over.told(two, before, Ok(true)), None);
        assert!(!over.of.contains_key(&two));
    }

    /// What was not taken is tried again after its wait and until it is taken, and at once where something
    /// changed. The log says each reason once, and that it was taken at the end.
    #[test]
    fn what_a_keeper_did_not_take_is_tried_again_until_it_took_it() {
        let (before, after) = before_and_after();
        let one = session(1);
        let mut over = HandedOver::default();
        let not = |why: &str| Err(io::Error::other(why.to_owned()));
        assert!(over.is_due(one, &before));
        let said = over.told(one, before.clone(), not("locked"));
        let said = said.expect("the log says it");
        assert!(
            said.contains(&one.to_string()) && said.contains("locked"),
            "{said}"
        );
        over.now = AGAIN - 1;
        assert!(!over.is_due(one, &before));
        over.now = AGAIN;
        assert!(over.is_due(one, &before));
        assert_eq!(over.told(one, before.clone(), not("locked")), None);
        // Another reason is said, and a change does not wait.
        assert!(over.is_due(one, &after));
        let said = over.told(one, after.clone(), not("no place"));
        assert!(said.expect("another reason").contains("no place"));
        assert!(!over.is_due(one, &after));
        over.now = 2 * AGAIN;
        assert!(over.is_due(one, &after));
        let said = over.told(one, after.clone(), Ok(false));
        assert!(said.expect("it was taken").contains("hold now"));
        over.now = 3 * AGAIN;
        assert!(!over.is_due(one, &after));
        // The log says where something had to give way.
        assert!(over.is_due(one, &before));
        let said = over.told(one, before, Ok(true)).expect("it says so");
        assert!(said.contains("looked for no more"), "{said}");
    }
}
