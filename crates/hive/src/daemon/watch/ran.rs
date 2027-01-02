//! What the watch can prove of the processes that ran a session, for whoever would start another one on it
//! (`hub/own.rs`).
//!
//! The harness keeps a session in one file and holds no lock on it. Two processes that run one session both write on,
//! and neither sees the other. So Hive starts a process on a session only where none runs it, and a guess is no answer
//! here: what the watch does not know is [`Ran::Unknown`]. Where it knows that somebody it cannot name took the
//! session up, it says that apart, as [`Ran::Unseen`]: an end that the harness told is then no proof, since it may be
//! the end of another process.
//!
//! | What the system says now | What it proves |
//! |---|---|
//! | one process that was named for the session runs, made at the time that the watch knows | [`Ran::May`], whatever session it went on in since |
//! | each of them is gone, or another program has its id since, made at another time | [`Ran::NoMore`] |
//! | the system does not answer of one, or refuses | [`Ran::May`] |
//! | no process was ever seen to run it, as one without the hooks of Hive | [`Ran::Unknown`] |
//! | a hook named a process that was never seen to run on this system, as one of a WSL beside it, and none that it saw ran the session at that time | [`Ran::Unseen`] |
//! | its last start named no process, and the harness that named none did not say since that it ended | [`Ran::Unseen`] |
//! | the file of the home does not read yet, which may name one | [`Ran::Unread`] |
//!
//! A session that the harness runs in the background, and one that an editor runs, have a process as any other has.
//!
//! **What it forgets.** While a process that the watch saw runs the session, it keeps no other one that a hook names and
//! that was never seen to run here, whichever of the two came first, and none that started before it and named no
//! process. Once the one that it saw is gone, nothing here says that the other may run still: the answer is
//! [`Ran::NoMore`], and [`Ran::Unknown`] later.
//!
//! # Who is in a session
//!
//! That a process was named for a session and runs does not say that it is in it: the person goes on in another session in
//! the same terminal, by `/clear` or `/resume`, and may come back. The harness tells an end of the one that it leaves, and
//! a start of the one that it takes up. So a process is in a session from the first hook that names it on, but where the
//! last hook of it there told an end ([`Watched::are_in`]). That is no proof for whoever would start a process, which asks
//! for [`Watched::ran`].

use hive_core::time::Timestamp;

use super::{Called, Held, Naming, Process, Seen, SessionId, Watched};

/// What the watch knows of the processes that ran a session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ran {
    /// This one runs, or nobody can say that it does not.
    May(u32),
    /// Each that was seen to run it is gone.
    NoMore,
    /// Nobody ever named a process of it.
    Unknown,
    /// A process took it up that nobody can name or ask about, so that it may run on beside each that was named.
    Unseen,
    /// What the daemon before knew of it is not read yet.
    Unread,
}

impl Naming {
    /// Whether its process left the session (the module doc, Who is in a session). At one time the end counts as the last.
    pub(super) fn is_out(&self) -> bool {
        self.left.is_some_and(|left| left >= self.last)
    }
}

impl Watched {
    /// Takes that a hook fired at `fired`, which names the process `called`, told an end of `session`, and leaves the file
    /// to the call after it. It comes behind [`Watched::watch`] for the same hook.
    pub fn left(&mut self, session: SessionId, called: impl Into<Called>, fired: Timestamp) {
        let called = called.into();
        let every = (session, called.id, u64::MIN)..=(session, called.id, u64::MAX);
        let mut changed = false;
        for (&(_, _, made), naming) in self.named.range_mut(every) {
            if called.made.is_none_or(|(at, _)| at == made) {
                let was_out = naming.is_out();
                naming.left = naming.left.max(Some(fired));
                changed |= was_out != naming.is_out();
            }
        }
        if changed {
            self.changed();
        }
    }

    /// The processes that are in `session` (the module doc): each that a hook of it named and that did not leave it, where
    /// the system says now that it runs. It asks the system of each, and of none that was made at another time.
    pub fn are_in(&self, session: SessionId) -> Vec<Process> {
        let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
        (self.named.range(every))
            .filter(|(_, naming)| naming.by_a_hook && !naming.is_out())
            .map(|(&(_, id, made), _)| Process { id, made })
            .filter(|process| self.processes.process(process.id) == Seen::Runs(*process))
            .collect()
    }

    /// What it can prove of the processes that ran `session` (the module doc). It asks the system of each now.
    pub fn ran(&self, session: SessionId) -> Ran {
        let every = (session, u32::MIN, u64::MIN)..=(session, u32::MAX, u64::MAX);
        let named =
            || (self.named.range(every.clone())).map(|(&(_, id, made), _)| (id, Some(made)));
        let hold = self.sessions.get(&session);
        let held = hold.map(|hold| match hold.held {
            Held::Under(process) => (process.id, Some(process.made)),
            Held::Gone(id) | Held::Unanswered(id) => (id, hold.record),
        });
        let spent = self.spent.get(&session).into_iter().flatten().copied();
        let (mut ran, mut is_unseen) = (Ran::Unknown, false);
        for (id, made) in named().chain(held).chain(spent) {
            let Some(made) = made else {
                // It was never seen to run here, so that it is not there says nothing. A hook that comes late may name
                // one that was seen before and is gone since.
                is_unseen |= !named().any(|(seen, _)| seen == id);
                continue;
            };
            match self.processes.process(id) {
                Seen::Runs(process) if process.made == made => return Ran::May(id),
                Seen::Runs(_) | Seen::Gone => ran = Ran::NoMore,
                Seen::Refused | Seen::Unanswered => return Ran::May(id),
            }
        }
        if self.unread_since().is_some() {
            return Ran::Unread;
        }
        let unnamed = self.unnamed.get(&session);
        if is_unseen || unnamed.is_some_and(|unnamed| unnamed.over.is_none()) {
            return Ran::Unseen;
        }
        ran
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::tests::{
        Told, draw_session, ends, hook, hub, minute, post, record, tick, ticks,
    };
    use super::super::{Processes, Start};
    use super::*;
    use crate::daemon::hub::own::{Elsewhere, Facts, OnDisk, Open, Proof, judged};
    use crate::daemon::hub::testing::Hubbed;
    use hive_testkit::runner::home::Home;

    /// A watch of a test that asks `told`.
    fn watched(told: &Arc<Told>) -> Watched {
        Watched::new(Arc::clone(told) as Arc<dyn Processes>)
    }

    /// The process that a hook named runs, then it is gone: only then no process runs the session. What the system
    /// does not say counts as one that runs, and so does the id of a process of another user, which the system
    /// refuses to tell of.
    #[test]
    fn a_process_that_was_named_runs_until_the_system_says_that_it_is_gone() {
        let told = Arc::new(Told::default());
        let session = draw_session(1);
        let mut watched = watched(&told);
        assert_eq!(watched.ran(session), Ran::Unknown, "nothing named one");
        told.runs(41, 7);
        watched.watch(&[session], 41, minute(0));
        assert_eq!(watched.ran(session), Ran::May(41));
        told.fails(41);
        assert_eq!(watched.ran(session), Ran::May(41), "no answer");
        told.refuses(41);
        assert_eq!(watched.ran(session), Ran::May(41), "a refusal");
        told.ended(41);
        assert_eq!(watched.ran(session), Ran::NoMore);
    }

    /// The system gives the id of a process that is gone to another program. The time at which it made the two tells
    /// them apart, for a process that a hook named and for one that a record named.
    #[test]
    fn a_process_that_has_the_id_since_is_another_one() {
        let told = Arc::new(Told::default());
        let (hooked, recorded) = (draw_session(1), draw_session(2));
        let mut watched = watched(&told);
        told.runs(41, 7);
        watched.watch(&[hooked], 41, minute(0));
        watched.watch_record(recorded, &record(41, 7, "two", minute(0)), minute(0));
        for session in [hooked, recorded] {
            assert_eq!(watched.ran(session), Ran::May(41));
        }
        told.runs(41, 8);
        for session in [hooked, recorded] {
            assert_eq!(watched.ran(session), Ran::NoMore);
        }
    }

    /// A process is in a session from the first hook that names it on, until its last hook there told an end. Hooks that
    /// come late change nothing of that, a record alone puts nobody in, and one that the system does not say to run counts
    /// for none. It says nothing of another session, and nothing of a later process of the id.
    #[test]
    fn a_process_is_in_a_session_until_its_last_hook_there_told_an_end() {
        let told = Arc::new(Told::default());
        let (session, other) = (draw_session(1), draw_session(2));
        let mut watched = watched(&told);
        let in_it = |watched: &Watched, session| -> Vec<u32> {
            let processes = watched.are_in(session);
            processes.iter().map(|process| process.id).collect()
        };
        told.runs(41, 7);
        told.runs(52, 9);
        watched.watch_record(session, &record(52, 9, "one", minute(0)), minute(0));
        assert!(in_it(&watched, session).is_empty(), "a record alone");
        for named in [session, other] {
            watched.watch(&[named], 41, minute(1));
        }
        watched.watch(&[session], 52, minute(2));
        assert_eq!(in_it(&watched, session), [41, 52]);

        // It goes on in another session, and a hook of before comes in late.
        watched.watch(&[session], 41, minute(4));
        watched.left(session, 41, minute(4));
        watched.watch(&[session], 41, minute(3));
        assert_eq!(in_it(&watched, session), [52]);
        assert_eq!(in_it(&watched, other), [41]);
        assert_eq!(watched.ran(session), Ran::May(41), "it runs all the same");

        // It comes back, and the end of before is told late.
        watched.watch(&[session], 41, minute(6));
        watched.left(session, 41, minute(5));
        assert_eq!(in_it(&watched, session), [41, 52]);

        // Another program has its id, whose harness is none of this one.
        told.runs(41, 8);
        assert_eq!(in_it(&watched, session), [52]);
        told.fails(52);
        assert!(in_it(&watched, session).is_empty(), "no answer");
    }

    /// Of two processes that were named for one session the later may be gone while the earlier runs on, as where the
    /// person took the session up a second time beside the first.
    #[test]
    fn each_process_that_was_named_has_to_be_gone() {
        let told = Arc::new(Told::default());
        let session = draw_session(1);
        let mut watched = watched(&told);
        told.runs(41, 7);
        watched.watch(&[session], 41, minute(0));
        told.runs(52, 9);
        watched.watch(&[session], 52, minute(1));
        told.ended(52);
        assert_eq!(watched.ran(session), Ran::May(41));
        told.ended(41);
        assert_eq!(watched.ran(session), Ran::NoMore);
    }

    /// A process that never ran on this system proves nothing by not being there: a hook may name one of another
    /// system, as of a WSL. A start that names none proves nothing either, whatever ran the session before it, until
    /// that harness says that it ended.
    #[test]
    fn a_process_that_nobody_saw_proves_nothing() {
        let told = Arc::new(Told::default());
        let session = draw_session(1);
        let mut elsewhere = watched(&told);
        told.ended(41);
        elsewhere.watch(&[session], 41, minute(0));
        assert_eq!(elsewhere.ran(session), Ran::Unseen);
        // Nor does it where one that ran the session here before is gone, and where the system did not answer of it.
        told.fails(44);
        for (id, ran) in [(41, Ran::Unseen), (44, Ran::Unseen), (63, Ran::NoMore)] {
            let mut later = watched(&told);
            told.runs(63, 11);
            later.watch(&[session], 63, minute(0));
            told.ended(63);
            later.watch(&[session], id, minute(1));
            assert_eq!(later.ran(session), ran, "{id}");
        }

        let mut unnamed = watched(&told);
        told.runs(52, 9);
        unnamed.watch(&[session], 52, minute(0));
        let start = Start {
            session,
            resumed: true,
        };
        unnamed.started(&[start], None, minute(1));
        told.ended(52);
        assert_eq!(unnamed.ran(session), Ran::Unseen);
        unnamed.ends_unnamed(&[session], minute(2));
        assert_eq!(unnamed.ran(session), Ran::NoMore);
        // While the file of the daemon before does not read, it may hold a process that runs on.
        let home = Home::new("ran-unread").expect("a home");
        unnamed.could_not_read(home.folder(), minute(3));
        assert_eq!(unnamed.ran(session), Ran::Unread);
    }

    /// Of two terminals on one session the hooks of one name no process. The other one is closed, and its harness tells
    /// the end of the session: nobody knows of the first one whether it runs, so that end proves nothing.
    #[test]
    fn the_end_that_one_terminal_tells_says_nothing_of_one_that_nobody_can_name() {
        let told = Arc::new(Told::default());
        let (session, mut watched) = (draw_session(1), watched(&told));
        told.runs(41, 7);
        watched.watch(&[session], 41, minute(0));
        let start = Start {
            session,
            resumed: true,
        };
        let facts = |ran| {
            let end = hive_core::spine::SessionEnd {
                at: minute(3),
                cause: hive_core::spine::EndCause::Closed {},
            };
            Facts {
                here: false,
                ran,
                another: None,
                is_hives: false,
                end: Some(end),
                last: minute(3),
                waits: false,
                started: Some(minute(-60)),
                now: minute(4),
            }
        };
        let disk = OnDisk {
            length: 9_000,
            written: minute(3),
            elsewhere: Elsewhere::No,
        };
        told.ended(41);
        let alone = judged(&facts(watched.ran(session)), &disk, false);
        assert_eq!(alone, Ok(Proof::ItsEnd), "the premise");
        watched.started(&[start], None, minute(1));
        let beside = judged(&facts(watched.ran(session)), &disk, false);
        assert_eq!(beside, Err(Open::Lost), "{:?}", watched.ran(session));
    }

    /// Posts a hook of the session `one` at `point`, of the process `id`.
    fn posts(hubbed: &mut Hubbed, point: &str, id: &str) {
        assert_eq!(post(hubbed, &hook(point, "one"), Some(id)), 200, "{point}");
    }

    /// The watch lets go of a session that it ended, and still knows that its process is gone. A process that took the
    /// session up again counts at once.
    #[test]
    fn a_session_that_the_watch_ended_ran_in_a_process_that_is_gone() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut hubbed = hub(&told);
        posts(&mut hubbed, "SessionStart", "41");
        let session = hubbed.hub.watched().harnesses()[0].0;
        tick(&mut hubbed);
        assert_eq!(hubbed.hub.watched().ran(session), Ran::May(41));
        told.ended(41);
        ticks(&mut hubbed, 3);
        assert_eq!(ends(&hubbed), ["lost"]);
        assert_eq!(hubbed.hub.watched().ran(session), Ran::NoMore);
        told.runs(63, 11);
        posts(&mut hubbed, "SessionStart", "63");
        assert_eq!(hubbed.hub.watched().ran(session), Ran::May(63));
    }

    /// A session that the harness said the end of while its process goes on, as in the next one after `/clear`: that
    /// process still counts for it.
    #[test]
    fn a_process_that_went_on_in_another_session_counts_for_the_one_before() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut hubbed = hub(&told);
        posts(&mut hubbed, "SessionStart", "41");
        let session = hubbed.hub.watched().harnesses()[0].0;
        posts(&mut hubbed, "SessionEnd", "41");
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "two"), Some("41")),
            200
        );
        ticks(&mut hubbed, 2);
        assert_eq!(hubbed.hub.watched().ran(session), Ran::May(41));
        told.ended(41);
        ticks(&mut hubbed, 2);
        assert_ne!(hubbed.hub.watched().ran(session), Ran::May(41));
    }

    /// The session whose start stands last in the log.
    fn last_started(hubbed: &Hubbed) -> SessionId {
        let texts = hubbed.texts();
        let started = texts
            .iter()
            .rev()
            .find(|text| text.contains("session.started"));
        let event: serde_json::Value =
            serde_json::from_str(started.expect("a start")).expect("an event");
        serde_json::from_value(event["session"].clone()).expect("a session")
    }

    /// The hub says what it holds of a session: the process that a hook named, and the end, once it is there.
    #[test]
    fn the_hub_holds_what_the_judgement_needs() {
        let told = Arc::new(Told::default());
        told.runs(41, 7);
        let mut hubbed = hub(&told);
        assert_eq!(
            hubbed.hub.facts_of(draw_session(1)),
            None,
            "no such session"
        );
        let posts = |hubbed: &mut _, point: &str| {
            assert_eq!(post(hubbed, &hook(point, "one"), Some("41")), 200);
        };
        posts(&mut hubbed, "SessionStart");
        let session = hubbed.hub.watched().harnesses()[0].0;
        let disk = OnDisk {
            length: 9_000,
            written: minute(0),
            elsewhere: Elsewhere::No,
        };
        let says = |hubbed: &Hubbed| {
            let facts = hubbed.hub.facts_of(session).expect("the session");
            let written = facts.last;
            judged(&facts, &OnDisk { written, ..disk }, false)
        };
        assert_eq!(says(&hubbed), Err(Open::Runs(41)));
        posts(&mut hubbed, "SessionEnd");
        assert_eq!(says(&hubbed), Err(Open::Runs(41)), "it still goes down");
        told.ended(41);
        assert_eq!(says(&hubbed), Ok(Proof::ItsEnd));

        // One that was killed: its process is the proof, before the log holds an end and after it, once its file was
        // silent for a minute.
        told.runs(52, 9);
        assert_eq!(
            post(&mut hubbed, &hook("SessionStart", "two"), Some("52")),
            200
        );
        let killed = |hubbed: &Hubbed| {
            let facts = hubbed
                .hub
                .facts_of(last_started(hubbed))
                .expect("the session");
            let written = minute(-1);
            let silent = judged(&facts, &OnDisk { written, ..disk }, false);
            if silent == Ok(Proof::Gone) {
                assert_eq!(judged(&facts, &disk, false), Err(Open::JustWritten));
            }
            (facts.end.is_some(), silent)
        };
        assert_eq!(killed(&hubbed), (false, Err(Open::Runs(52))));
        told.ended(52);
        assert_eq!(killed(&hubbed), (false, Ok(Proof::Gone)));
        ticks(&mut hubbed, 3);
        assert_eq!(killed(&hubbed), (true, Ok(Proof::Gone)));
    }
}
