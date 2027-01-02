//! The thread that waits for the handoffs of the daemon's sessions, and that rotates them by policy.
//!
//! While a session writes its handoff, it looks at it again and again ([`Carrying::look`]) until the wait is
//! over. Where the person switched policy on, it looks every [`POLICY_AGAIN_MS`] at the sessions that the
//! daemon holds and rotates those that are due. Otherwise it sleeps. It hands its jobs to the writer of the
//! store and waits for them, so it is a thread of its own and never one of the socket.
//!
//! Policy starts nothing and ends nothing while the log holds events that are not known: a launch is refused then
//! that does not carry the yes of a person, and no person is asked by policy.
//!
//! It starts after the part that holds the launched sessions, whose commands it gives, and stops before it.
//! A wait that is not over when the daemon stops is kept in its file and taken up at the next start.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Weak};
use std::time::Duration;

use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_orch::rotation::settings::Settings;

use super::carry::{Carrying, passed, said};
use super::plan::by_policy as actor;
use super::shown;
use super::wish::WITH_A_PACK;
use crate::daemon::launched::part::paused;
use crate::daemon::served::{Decided, Write};

/// The time between two looks while a session writes its handoff, in milliseconds.
const LOOK_AGAIN_MS: u64 = 500;

/// The time between two looks of policy at the sessions of the daemon, in milliseconds: short beside the
/// minutes in which a cache goes cold.
const POLICY_AGAIN_MS: u64 = 20_000;

/// How long policy leaves a session alone that it could not rotate, in milliseconds.
const HELD_OFF_MS: u64 = 5 * 60_000;

/// A session that policy could not rotate.
struct Off {
    /// When it tried last.
    at: Timestamp,
    /// Why it could not.
    why: String,
    /// Whether that was said, so that the session is left alone for a while.
    is_said: bool,
}

/// The sessions that policy could not rotate at its last look at each.
type HeldOff = BTreeMap<SessionId, Off>;

/// The running thread.
pub struct Rotations {
    open: Arc<AtomicBool>,
    awake: Sender<()>,
    /// Ends with the thread.
    ended: Receiver<()>,
    /// How long a stop waits for it.
    grace: Duration,
}

impl Rotations {
    /// Starts the thread over `carrying`, whose waits wake it, with policy as `settings` say. A stop waits for it
    /// for `grace` at most.
    ///
    /// # Errors
    ///
    /// The error of a system that starts no thread.
    pub fn start(
        carrying: Arc<Carrying>,
        settings: Settings,
        writer: &Arc<dyn Write>,
        grace: Duration,
    ) -> io::Result<Self> {
        let (awake, waked) = channel();
        let (ends, ended) = channel::<()>();
        carrying.wakes(awake.clone());
        let open = Arc::new(AtomicBool::new(true));
        let runs = Arc::clone(&open);
        // The daemon drops its writer at its stop, and this thread keeps it from nothing.
        let writer = Arc::downgrade(writer);
        std::thread::Builder::new()
            .name("hive-rotation".into())
            .spawn(move || {
                // Dropped as the thread ends, by a panic as well.
                let _ends = ends;
                looks(&carrying, &settings, &writer, &waked, &runs);
            })?;
        Ok(Self {
            open,
            awake,
            ended,
            grace,
        })
    }

    /// Stops the thread once its look is done, and waits for that within the grace. A look that lasts longer
    /// finds that the part of the sessions runs no more, and records nothing.
    pub fn stop(&mut self) {
        self.open.store(false, Ordering::SeqCst);
        let _ = self.awake.send(());
        // It says nothing: it is dropped as the thread ends.
        let _ = self.ended.recv_timeout(self.grace);
    }
}

impl Drop for Rotations {
    fn drop(&mut self) {
        self.stop();
    }
}

fn looks(
    carrying: &Carrying,
    settings: &Settings,
    writer: &Weak<dyn Write>,
    waked: &Receiver<()>,
    open: &AtomicBool,
) {
    let mut policy_at = None;
    let mut held_off = HeldOff::new();
    let mut is_known = true;
    while open.load(Ordering::SeqCst) {
        if carrying.is_quiet() && !carrying.owes() && !settings.on {
            if waked.recv().is_err() {
                return;
            }
            continue;
        }
        let Some(writer) = writer.upgrade() else {
            return;
        };
        let now = carrying.clock().now();
        if settings.on && policy_at.is_none_or(|at| passed(at, POLICY_AGAIN_MS, now)) {
            policy_at = Some(now);
            let unknown = writer.unknown_events();
            if let Some(unknown) = unknown.filter(|_| is_known) {
                carrying.say(format!(
                    "hive daemon: policy rotates no session while the log holds {unknown} events that are not known. hive db accept shows them. {WITH_A_PACK}"
                ));
            }
            is_known = unknown.is_none();
            if is_known {
                by_policy(carrying, settings, writer.as_ref(), &mut held_off);
            }
        }
        carrying.look(writer.unknown_events().is_none(), &|job| writer.decide(job));
        drop(writer);
        // A pause that is woken is a look that comes earlier.
        let pause = if carrying.is_quiet() {
            POLICY_AGAIN_MS
        } else {
            LOOK_AGAIN_MS
        };
        paused(carrying.clock(), pause, waked, open);
    }
}

/// Rotates each session of the daemon that is due by policy. What stands in the way of one is said, once for as long as
/// it is the same, and the session is left alone for a while then, by `held_off`. That is so from the second look on
/// that finds the same: much of it is over by then, as a hook that still ran or a line that was on its way.
fn by_policy(carrying: &Carrying, settings: &Settings, writer: &dyn Write, held_off: &mut HeldOff) {
    let now = carrying.clock().now();
    let mut held = carrying.held();
    held_off.retain(|session, _| held.contains(session));
    held.retain(|session| {
        held_off
            .get(session)
            .is_none_or(|off| !off.is_said || passed(off.at, HELD_OFF_MS, now))
    });
    if held.is_empty() {
        return;
    }
    // A session that does not show is looked at again.
    for shown in shown::each(writer, &held, &actor(), settings.large) {
        let session = shown.plan.session;
        let refused = match carrying.due(settings, shown) {
            Ok(None) => None,
            Ok(Some(job)) => match writer.decide(job) {
                Ok(Decided::Recorded { .. }) => None,
                Ok(Decided::Refused(answer)) => Some(said(answer)),
                Err(error) => Some(error.to_string()),
            },
            Err(answer) => Some(said(answer)),
        };
        let Some(why) = refused else {
            held_off.remove(&session);
            continue;
        };
        let before = held_off.get(&session).filter(|off| off.why == why);
        let (is_again, is_said) = (before.is_some(), before.is_some_and(|off| off.is_said));
        if is_again && !is_said {
            carrying.say(format!(
                "hive daemon: the session {session} is due to rotate, and does not: {why}"
            ));
        }
        let off = Off {
            at: now,
            why,
            is_said: is_again,
        };
        held_off.insert(session, off);
    }
}

#[cfg(test)]
pub(super) mod tests;
