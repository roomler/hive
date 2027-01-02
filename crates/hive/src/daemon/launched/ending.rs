//! When an end stands that Hive writes for a process of its own.
//!
//! The person may take a session of Hive into a terminal: beside the process of Hive, after it, or in the moment before
//! it starts. The log does not say of an end whose it is. So one that stands behind the start of that terminal says that
//! the session ended in which the person works, and one that is left out says of a session that it runs though nobody is
//! in it. Two rules follow, and the law below draws both:
//!
//! - **No end that Hive writes for its own process stands behind the start of another one that is still in it.**
//! - **No session goes on in which nobody is**, once Hive knows that its own process is gone.
//!
//! Whoever writes an end of Hive's process takes its time from [`Processes::end`], and writes none where that gives none.
//! It is asked where no end of the session stands.
//!
//! | The process of Hive | Another one | The end stands |
//! |---|---|---|
//! | ran ([`Own::Ran`]) | is not in the session, or left it | when it was seen to be gone, or is presumed to be |
//! | ran | came beside it, and is in it still | when that one came, as an end is read before a start of its time |
//! | ran | came after an end | nowhere: that end stands for the process of Hive |
//! | never began ([`Own::NeverBegan`]) | did not come since the record of Hive | right behind what Hive wrote of it, so that the start of one is behind it that the log takes later |
//! | never began | came since | there too, and no later than that one came |
//!
//! # Whose end is it
//!
//! The log is read in the order of time, from the last start of a process of Hive on. A start that is not that of Hive's
//! process is the start of another one. What an end says hangs on what stands before it and behind it:
//!
//! | An end | Whose it is |
//! |---|---|
//! | that Hive wrote at the very time at which another process came | that of the process of Hive, for good. This rule placed it there, and what stands behind it is older than it is |
//! | at which no other process is in the session | that of the process of Hive, until that gives a sign. So a daemon that ends before it let go of the session, and asks again at its next start, writes no second one. With a sign behind it, it was that of a process whose start is missing in the log, or a loss that Hive wrote after a long silence |
//! | at which another one is, and then Hive's process gives a sign | that of the other one. Of several the one that came first counts as the one that stayed |
//! | at which another one is, and no sign comes | nobody can say. Where the session goes on all the same, it goes on in the other one |
//! | before the first hook of a process with which Hive went on | that of an earlier process, whose loss was written late |
//! | a stop: that of the person, or that of a session whose agent goes on in the next one | that of the process of Hive, until that gives a sign |
//!
//! **A sign of Hive's process** is an event of its stream, as of a request, a tool or an answer that it took, a prompt that
//! Hive gave it, or the word of Hive that it runs on (`session.resumed`). That word stands behind a start and not behind
//! an end where each other process was killed, so nobody else is in the session then. The hooks are no sign: those of the
//! terminal and those of Hive's process look alike in the log.
//!
//! **Where such an end would say nothing**, none is written: Hive said behind the start of the other one that its own
//! process runs on, which takes back each end of before. The session goes on then until that other one ends.
//!
//! **A stop is none of these ends.** It is a word on the session, by the person or for the next session of its agent, and
//! stands at its own time.
//!
//! # Where it can be wrong
//!
//! - The first start behind the record of Hive counts as the one of its own process, where that one began. Where its hook
//!   is lost and the first one is that of a terminal, the end stands behind it, until the next event of the terminal. The
//!   rule of the last process (`tree/last.rs`) names Hive's until that terminal is closed.
//! - The process of Hive goes on by itself once a terminal was closed, as where a command in its background is over, and
//!   is lost before any sign of it is in the log. Then the end counts as its own, and the session goes on without one
//!   until the silence ends it.
//! - The process of Hive tells its own end by its hook beside a terminal, and a sign of it stands behind that: a prompt
//!   that the person gave before the part saw that it is gone, or its last lines. A line is dated as it is read, so after
//!   a daemon that did not run all of them stand there. The end is written behind the start of the terminal then.
//! - The hook of a terminal was fired before the record of Hive, and comes in behind the look with which Hive found nobody
//!   in the session. The end of a process that never began stands behind that start then.
//!
//! In the last two the next event of the terminal takes the end back.

use std::collections::BTreeSet;
use std::ops::Bound::{Excluded, Included, Unbounded};

use hive_core::event::{Data, Event, EventId, Source};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::tree::last::{Last, Mark};

use super::part::is_a_command;

/// What became of a process of Hive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Own {
    /// It ran and is gone. At this time that was seen, or is presumed to have been.
    Ran(Timestamp),
    /// It never began. At this time Hive recorded that it starts it.
    NeverBegan(Timestamp),
}

/// What the log says of the processes on one session, as far as the end of one of Hive hangs on it. It hangs on the
/// times of the events, and not on the order in which the log took them.
#[derive(Clone, Default, Debug)]
pub(super) struct Processes {
    last: Last,
    marks: BTreeSet<(Timestamp, Mark, EventId)>,
    /// The stops among the ends, by the person or for the next session of the agent.
    stops: BTreeSet<EventId>,
    /// The ends that Hive wrote and that are no stop.
    found: BTreeSet<EventId>,
    /// When the process of Hive gave a sign, but for the word of Hive that it runs on.
    signs: BTreeSet<Timestamp>,
    /// The last event that Hive wrote of the session.
    written: Option<Timestamp>,
}

/// What the log says of the process of Hive.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Hives {
    /// It holds no end of it.
    #[default]
    Runs,
    /// It holds an end that counts as its own until it gives a sign.
    Over,
    /// It holds the one that [`Processes::end`] placed.
    Ended,
}

/// Whose word an end is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum By {
    /// That of a process, or of whoever saw one go.
    Whoever,
    /// A stop, by the person or for the next session of the agent.
    Stop,
    /// The one that [`Processes::end`] gave, at the start of another process.
    ThisRule,
}

/// The processes of a session, as the log says it up to one moment (the module doc, Whose end is it).
#[derive(Default, Debug)]
struct Walk {
    hives: Hives,
    /// Whether the first hook of the process of Hive is still to come.
    is_awaited: bool,
    /// Whether the last end came before that hook, so that the hook counts among the others.
    is_early: bool,
    /// When each other one came that was not said to be gone.
    others: Vec<Timestamp>,
    /// How many ends came since of which nobody knows yet whose they are.
    ends: usize,
    /// Whether an end came last.
    is_ended: bool,
}

impl Walk {
    /// Takes the next mark, and of an end whose word it is.
    fn takes(&mut self, at: Timestamp, mark: Mark, of: By) {
        let was_ended = std::mem::replace(&mut self.is_ended, mark == Mark::End);
        if self.hives == Hives::Ended && !matches!(mark, Mark::Launched | Mark::Hive) {
            return;
        }
        match mark {
            Mark::Launched | Mark::Hive => {
                *self = Self {
                    is_awaited: mark == Mark::Hive,
                    ..Self::default()
                };
            }
            Mark::Taken if std::mem::take(&mut self.is_awaited) => {}
            Mark::Taken => self.others.push(at),
            Mark::End => {
                let is_early = std::mem::take(&mut self.is_awaited);
                if of == By::Stop || is_early {
                    self.hives = Hives::Over;
                    self.is_early |= is_early;
                } else if of == By::ThisRule {
                    self.hives = Hives::Ended;
                } else if self.ends == self.others.len() {
                    self.hives = Hives::Over;
                } else {
                    self.ends += 1;
                }
            }
            Mark::RanOn => {
                if !was_ended {
                    self.others.clear();
                    self.ends = 0;
                }
                self.lives();
            }
        }
    }

    /// The process of Hive gave a sign.
    fn lives(&mut self) {
        if self.hives == Hives::Ended {
            return;
        }
        self.hives = Hives::Runs;
        if std::mem::take(&mut self.is_early) && !self.others.is_empty() {
            self.others.remove(0);
        }
        let stayed = self.others.len().saturating_sub(self.ends);
        self.others.truncate(stayed);
        self.ends = 0;
    }
}

impl Processes {
    /// Takes the next event of the session.
    pub(super) fn takes(&mut self, event: &Event) {
        if event.source == Source::Hive {
            self.written = self.written.max(Some(event.at));
        }
        let is_a_sign = event.source == Source::LaunchStream
            || (event.source == Source::Hive && matches!(event.data, Data::SessionPrompted(_)));
        if is_a_sign {
            self.signs.insert(event.at);
        }
        let is_a_stop = matches!(&event.data, Data::SessionEnded(end) if is_a_command(end.cause));
        if let Some(mark) = Mark::of(event) {
            self.take((event.at, mark, event.id));
            if is_a_stop {
                self.stops.insert(event.id);
            } else if mark == Mark::End && event.source == Source::Hive {
                self.found.insert(event.id);
            }
        }
    }

    fn take(&mut self, (at, mark, id): (Timestamp, Mark, EventId)) {
        self.last.take(mark, at, id);
        self.marks.insert((at, mark, id));
    }

    /// When the end of the process `own` of Hive stands, which the event `id` is to record (the module doc). `None` where
    /// none is to be written.
    pub(super) fn end(&self, own: Own, id: EventId) -> Option<Timestamp> {
        let (seen, other) = match own {
            Own::Ran(seen) => {
                let walk = self.walked();
                if walk.hives != Hives::Runs || walk.ends > 0 {
                    return None;
                }
                (seen, walk.others.first().copied())
            }
            Own::NeverBegan(record) => {
                let written = self.written.map_or(record, |written| written.max(record));
                let behind = written.checked_add(Duration::from_millis(1).ok()?)?;
                let mut starts = (self.marks.iter())
                    .filter(|(at, mark, _)| *mark == Mark::Taken && *at >= record);
                (behind, starts.next().map(|(at, _, _)| *at))
            }
        };
        let Some(other) = other else {
            return Some(seen);
        };
        let at = seen.min(other);
        let mut with = self.last.clone();
        with.take(Mark::End, at, id);
        (!with.is_hives()).then_some(at)
    }

    /// Who is in the session, as the whole log says it. A sign counts for the process that the last mark before it left
    /// in the session.
    fn walked(&self) -> Walk {
        let (mut walk, mut before) = (Walk::default(), Timestamp::MIN);
        for (at, mark, id) in &self.marks {
            if before < *at
                && self
                    .signs
                    .range((Excluded(before), Included(*at)))
                    .next()
                    .is_some()
            {
                walk.lives();
            }
            let is_at_a_start = || {
                let mut of_that_time = self.marks.range((*at, *mark, *id)..);
                of_that_time.any(|(start, mark, _)| start == at && *mark == Mark::Taken)
            };
            let of = if self.stops.contains(id) {
                By::Stop
            } else if self.found.contains(id) && is_at_a_start() {
                By::ThisRule
            } else {
                By::Whoever
            };
            walk.takes(*at, *mark, of);
            before = *at;
        }
        if self
            .signs
            .range((Excluded(before), Unbounded))
            .next()
            .is_some()
        {
            walk.lives();
        }
        walk
    }
}

#[cfg(test)]
mod tests {
    use hive_core::actor::Actor;
    use hive_core::body::BodyRef;
    use hive_core::event::EventFields;
    use hive_core::event::session::{Ended, Prompted};
    use hive_core::id::{AgentId, NodeId, PersonId, RANDOM_BYTES, RunId, SessionId};
    use hive_core::spine::EndCause;
    use proptest::prelude::*;

    use super::*;

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + ms).expect("a time")
    }

    fn event(number: u8) -> EventId {
        EventId::new(at(0), [number; RANDOM_BYTES])
    }

    /// What happens next in a drawn life of a session.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Step {
        /// Hive launches the session, or goes on with it, and its process begins or not.
        HiveStarts(bool),
        /// The same, and the loss of an earlier terminal is written before the first hook of that process. The person's
        /// words go into it.
        HiveStartsEarly,
        /// The person opens it in one more terminal.
        Opens,
        /// They work in one that is open.
        Works,
        /// They write in Hive's own field, or answer there what the process of Hive asked.
        Prompts(bool),
        /// They close the terminal of this number, as far as there are some.
        Closes(u8),
        /// All the terminals are killed, and Hive says that its process runs on.
        AllKilled,
        /// Hive finds its process beside the end of a session, and says that it runs on.
        Looks,
        /// They stop the process of Hive, and that is not carried out. Hive says that it runs on, or they write to it.
        StopFails(bool),
        /// The process of Hive ends by itself, and its hook tells it.
        HivesEnds,
        /// The process of Hive goes, and nobody tells its end.
        HivesGoes,
        /// The part asks for that end once more, as after a restart of the daemon.
        Again,
    }

    fn steps() -> impl Strategy<Value = Vec<(Step, i64)>> {
        let step = prop_oneof![
            3 => any::<bool>().prop_map(Step::HiveStarts),
            1 => Just(Step::HiveStartsEarly),
            4 => Just(Step::Opens),
            2 => Just(Step::Works),
            3 => any::<bool>().prop_map(Step::Prompts),
            3 => any::<u8>().prop_map(Step::Closes),
            1 => Just(Step::AllKilled),
            1 => Just(Step::Looks),
            2 => any::<bool>().prop_map(Step::StopFails),
            1 => Just(Step::HivesEnds),
            3 => Just(Step::HivesGoes),
            2 => Just(Step::Again),
        ];
        prop::collection::vec((step, 0..3_i64), 1..24)
    }

    /// The process of Hive, as it is and not as the log says it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Runs {
        /// None was ever started, or the part asked for the end of the last one.
        None,
        /// It runs.
        Now,
        /// It is gone. This is the time at which it went, or of the record of the one that never began.
        Gone(Own),
    }

    /// A session as it is, and what the log holds of it.
    struct World {
        now: i64,
        hives: Runs,
        /// Which process of Hive the part asked for the end of last, and whether it wrote that.
        asked: Option<(Own, bool)>,
        /// The end that the part wrote last.
        own: Option<EventId>,
        /// The terminals that are open, each by the time at which it came.
        terminals: Vec<i64>,
        log: Processes,
        /// When a hook last said of the session that it went on, other than by its start.
        went_on: i64,
        number: u8,
        /// How many starts of Hive's process there were.
        starts: usize,
    }

    impl World {
        fn new() -> Self {
            Self {
                now: 0,
                hives: Runs::None,
                asked: None,
                own: None,
                terminals: Vec::new(),
                log: Processes::default(),
                went_on: -1,
                number: 0,
                starts: 0,
            }
        }

        fn says(&mut self, mark: Mark, time: Timestamp, is_a_stop: bool) {
            self.number += 1;
            let id = event(self.number);
            self.log.take((time, mark, id));
            if is_a_stop {
                self.log.stops.insert(id);
            }
            if matches!(mark, Mark::Launched | Mark::Hive | Mark::RanOn) {
                self.log.written = self.log.written.max(Some(time));
            }
        }

        /// A moment later.
        fn says_next(&mut self, mark: Mark) {
            self.now += 1;
            self.says(mark, at(self.now), false);
        }

        /// The person writes in Hive's field, or answers there, and the process of Hive takes it up.
        fn prompts(&mut self, is_an_answer: bool) {
            self.now += 1;
            self.log.signs.insert(at(self.now));
            if !is_an_answer {
                self.log.written = self.log.written.max(Some(at(self.now)));
            }
            self.now += 1;
            self.went_on = self.now;
        }

        /// The end that stands, as the run tree says it: nothing went on after it.
        fn stands(&self) -> Option<EventId> {
            let ended = self.log.last.ended();
            ended
                .filter(|(end, _)| *end >= at(self.went_on))
                .map(|(_, id)| id)
        }

        /// Hive says that its own process runs on, where an end of the session is the last that was told of it.
        fn looks(&mut self) {
            if self.hives == Runs::Now && self.log.last.ended().is_some() {
                self.says_next(Mark::RanOn);
            }
        }

        /// The door lets Hive start a process only where nothing runs the session.
        fn is_free(&self) -> bool {
            self.terminals.is_empty() && self.hives == Runs::None
        }

        /// Does one step, and gives what is wrong with the log then.
        fn does(&mut self, step: Step) -> Result<(), String> {
            let hives_runs = self.hives == Runs::Now;
            match step {
                Step::HiveStarts(begins) if self.is_free() => {
                    let mark = [Mark::Launched, Mark::Hive][usize::from(self.starts > 0)];
                    self.starts += 1;
                    self.says_next(mark);
                    self.hives = if begins {
                        if mark == Mark::Hive {
                            // Its own hook is the first one.
                            self.says(Mark::Taken, at(self.now), false);
                        }
                        // Nobody takes it up in the millisecond in which it starts.
                        self.now += 1;
                        Runs::Now
                    } else {
                        Runs::Gone(Own::NeverBegan(at(self.now)))
                    };
                }
                Step::HiveStartsEarly if self.is_free() && self.starts > 0 => {
                    self.starts += 1;
                    for mark in [Mark::Hive, Mark::End, Mark::Taken] {
                        self.says_next(mark);
                    }
                    self.hives = Runs::Now;
                    self.prompts(false);
                }
                // The person takes up what is there.
                Step::Opens if self.starts > 0 => {
                    self.terminals.push(self.now);
                    self.says(Mark::Taken, at(self.now), false);
                }
                Step::Works if !self.terminals.is_empty() => {
                    self.now += 1;
                    self.went_on = self.now;
                }
                Step::Prompts(is_an_answer) if hives_runs => self.prompts(is_an_answer),
                Step::Closes(which) if !self.terminals.is_empty() => {
                    let which = usize::from(which) % self.terminals.len();
                    self.terminals.remove(which);
                    self.says_next(Mark::End);
                }
                Step::AllKilled if hives_runs && !self.terminals.is_empty() => {
                    self.looks();
                    self.terminals.clear();
                    self.says_next(Mark::RanOn);
                }
                Step::Looks => self.looks(),
                Step::StopFails(is_told) if hives_runs => {
                    self.now += 1;
                    self.says(Mark::End, at(self.now), true);
                    if is_told {
                        self.says_next(Mark::RanOn);
                    } else {
                        self.prompts(false);
                    }
                }
                Step::HivesEnds if hives_runs => {
                    self.says_next(Mark::End);
                    self.hives = Runs::Gone(Own::Ran(at(self.now)));
                }
                Step::HivesGoes if hives_runs => {
                    self.now += 1;
                    self.hives = Runs::Gone(Own::Ran(at(self.now)));
                }
                _ => {}
            }
            // Of one that is gone the part asks at once, but of one that never began: a terminal may come first.
            if matches!(self.hives, Runs::Gone(Own::Ran(_))) || step == Step::Again {
                self.asks()?;
            }
            self.is_right()
        }

        /// The part asks for the end of the process of Hive that is gone, or for the same one once more.
        fn asks(&mut self) -> Result<(), String> {
            let (own, was_written) = match (self.hives, self.asked) {
                (Runs::Gone(own), _) => (own, false),
                (Runs::None, Some(asked)) => asked,
                _ => return Ok(()),
            };
            self.hives = Runs::None;
            self.asked = Some((own, was_written));
            let is_over = match own {
                // Both writers look for that.
                Own::Ran(_) => self.stands().is_some(),
                Own::NeverBegan(record) => {
                    (self.log.marks.iter()).any(|(at, mark, _)| *mark == Mark::End && *at > record)
                }
            };
            if is_over {
                return Ok(());
            }
            // One that is asked for later is presumed to have gone as late.
            let now = match own {
                Own::Ran(_) => Own::Ran(at(self.now)),
                never => never,
            };
            self.number += 1;
            let id = event(self.number);
            let Some(time) = self.log.end(now, id) else {
                return Ok(());
            };
            if was_written {
                return Err("a second end of one process".into());
            }
            self.log.take((time, Mark::End, id));
            self.log.found.insert(id);
            if matches!(own, Own::NeverBegan(_)) {
                // It stands a millisecond behind, and who comes from now on takes longer.
                self.now += 1;
            }
            if !self.terminals.is_empty() && self.log.last.is_hives() {
                return Err(
                    "the end says nothing, and the log names the process of Hive still".into(),
                );
            }
            (self.asked, self.own) = (Some((own, true)), Some(id));
            Ok(())
        }

        /// What the log says of the session is so, as far as Hive knows its own process.
        fn is_right(&self) -> Result<(), String> {
            let stands = self.stands();
            if !self.terminals.is_empty() && stands.is_some() && stands == self.own {
                return Err("the end of the process of Hive is that of an open terminal".into());
            }
            if self.is_free() && self.starts > 0 && stands.is_none() {
                return Err("nobody is in the session, and it goes on".into());
            }
            Ok(())
        }
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        /// Whatever the order in which processes come and go: an end that Hive writes for its own one ends no session in
        /// which a terminal is open, no session goes on in which nobody is, and the end is written once.
        #[test]
        fn a_session_ends_with_the_last_process_in_it(steps in steps()) {
            let mut world = World::new();
            for (number, (step, passes)) in steps.iter().enumerate() {
                world.now += passes;
                if let Err(wrong) = world.does(*step) {
                    let log = world.log.marks.iter().map(|(at, mark, _)| (at.unix_millis() % 1000, *mark));
                    let log: Vec<_> = log.collect();
                    prop_assert!(false, "{wrong}, after {:?}: {log:?}", &steps[..=number]);
                }
            }
        }
    }

    /// What Hive's process said itself and what Hive gave it are signs of it. What a hook says may be of any process.
    #[test]
    fn the_hooks_are_no_sign_of_hives_process() {
        let body =
            || BodyRef::try_from(format!("withheld:{}", "ab".repeat(20))).expect("a reference");
        let said = |source| {
            let session = SessionId::new(at(0), [3; RANDOM_BYTES]);
            let fields = EventFields {
                id: event(1),
                at: at(0),
                node: NodeId::new(at(0), [7; RANDOM_BYTES]),
                source,
                run: Some(RunId::new(at(0), [1; RANDOM_BYTES])),
                agent: Some(AgentId::new(at(0), [2; RANDOM_BYTES])),
                session: Some(session),
                turn: None,
                actor: None,
                data: Data::SessionPrompted(Prompted::new(None, body())),
            };
            let mut log = Processes::default();
            log.takes(&Event::new(fields).expect("an event"));
            !log.signs.is_empty()
        };
        assert!(said(Source::Hive) && said(Source::LaunchStream));
        assert!(!said(Source::Hook) && !said(Source::TranscriptImport));
    }

    /// The end of a session whose agent goes on in the next one is a stop as that of the person is. Where it was not
    /// carried out, a terminal that is open beside the process of Hive is there still, so the session goes on in it, and it is
    /// no end that Hive placed at the start of one that came at its time.
    #[test]
    fn the_end_for_a_next_session_is_a_stop() {
        for cause in [EndCause::Stopped {}, EndCause::Rotated {}] {
            for (came, end) in [(10, None), (20, Some(50))] {
                let fields = EventFields {
                    id: event(3),
                    at: at(20),
                    node: NodeId::new(at(0), [7; RANDOM_BYTES]),
                    source: Source::Hive,
                    run: Some(RunId::new(at(0), [1; RANDOM_BYTES])),
                    agent: Some(AgentId::new(at(0), [2; RANDOM_BYTES])),
                    session: Some(SessionId::new(at(0), [3; RANDOM_BYTES])),
                    turn: None,
                    actor: Some(Actor::Person {
                        person: PersonId::new(at(0), [4; RANDOM_BYTES]),
                    }),
                    data: Data::SessionEnded(Ended {
                        cause,
                        harness_id: None,
                    }),
                };
                let mut log = Processes::default();
                log.take((at(0), Mark::Launched, event(1)));
                log.take((at(came), Mark::Taken, event(2)));
                log.takes(&Event::new(fields).expect("an event"));
                log.take((at(30), Mark::RanOn, event(4)));
                let stands = log.end(Own::Ran(at(50)), event(5));
                assert_eq!(stands, end.map(at), "{cause:?}, a terminal at {came}");
            }
        }
    }

    /// A drawn life takes each of these seldom, and some of them never, as where a hook is lost. `End` is told, and `Found`
    /// is one that Hive wrote.
    #[test]
    fn an_end_of_hives_process_stands_once_and_before_whoever_is_still_there() {
        use Said::{End, Found, Launched, RanOn, Sign, Stop, Taken};
        for (said, end, why) in [
            (
                &[Launched(0), Taken(10), End(20)][..],
                None,
                "whoever went on since, it was not the process of Hive",
            ),
            (
                &[Launched(0), Taken(10), End(20), Sign(30)],
                Some(50),
                "the terminal closed, and a prompt in Hive came",
            ),
            (
                &[
                    Launched(0),
                    Taken(10),
                    End(20),
                    Sign(30),
                    Found(40),
                    Taken(45),
                ],
                None,
                "its end is written",
            ),
            (
                &[
                    Launched(0),
                    Taken(10),
                    End(20),
                    Sign(30),
                    Taken(40),
                    Sign(45),
                ],
                Some(40),
                "the second terminal is open, and the first one is closed",
            ),
            (
                &[Launched(0), End(20), Sign(30)],
                Some(50),
                "a terminal closed whose start nobody told",
            ),
            (
                &[Launched(0), End(20), RanOn(30)],
                Some(50),
                "and Hive said that its own process runs on",
            ),
            (
                &[Launched(0), Found(20), Sign(30), Taken(40)],
                Some(40),
                "after a long silence Hive said that it was lost, and it took a prompt since",
            ),
            (
                &[Launched(0), Found(10), Taken(10), End(20), RanOn(30)],
                None,
                "what stands behind an end that was placed is older",
            ),
            (
                &[Launched(0), Found(10), Taken(10), Stop(20), Sign(30)],
                None,
                "so is a stop that was not carried out",
            ),
            (
                &[Launched(0), Taken(5), End(10), Taken(10), Sign(30)],
                Some(5),
                "one that a terminal told when the next one came was not placed",
            ),
            (
                &[Launched(0), Taken(10), Taken(20), RanOn(30)],
                Some(50),
                "both terminals were killed",
            ),
        ] {
            let mut log = Processes::default();
            for (number, said) in (1..).zip(said) {
                let (mark, time) = match *said {
                    Sign(time) => {
                        log.signs.insert(at(time));
                        continue;
                    }
                    Launched(time) => (Mark::Launched, time),
                    Taken(time) => (Mark::Taken, time),
                    RanOn(time) => (Mark::RanOn, time),
                    End(time) => (Mark::End, time),
                    Stop(time) => {
                        log.stops.insert(event(number));
                        (Mark::End, time)
                    }
                    Found(time) => {
                        log.found.insert(event(number));
                        (Mark::End, time)
                    }
                };
                log.take((at(time), mark, event(number)));
            }
            let stands = log.end(Own::Ran(at(50)), event(99));
            assert_eq!(stands, end.map(at), "{why}: {said:?}");
        }
    }

    /// What the log says in a row of the test above, each at its time.
    #[derive(Debug)]
    enum Said {
        Launched(i64),
        Taken(i64),
        RanOn(i64),
        End(i64),
        Stop(i64),
        Found(i64),
        Sign(i64),
    }

    /// The log takes the start of a terminal behind the end of the process that never began, as where its hook waited
    /// while no daemon ran. It came before that end was written, and the session is its own.
    #[test]
    fn a_start_that_the_log_takes_late_stands_behind_the_end_of_a_process_that_never_began() {
        for came in [1, 2, 60_000] {
            let mut log = Processes::default();
            log.take((at(-5), Mark::End, event(1)));
            log.take((at(0), Mark::Hive, event(2)));
            log.written = Some(at(0));
            let end = log.end(Own::NeverBegan(at(0)), event(3)).expect("an end");
            log.take((end, Mark::End, event(3)));
            assert_eq!(
                log.last.ended().map(|(at, _)| at),
                Some(at(1)),
                "nobody came"
            );
            log.take((at(came), Mark::Taken, event(4)));
            assert_eq!(log.last.ended(), None, "{came}");
            assert!(!log.last.is_hives(), "{came}");
        }
    }

    /// What the person says to a session that is still to begin stands behind the record, and its end behind that: a
    /// prompt takes back an end of before it.
    #[test]
    fn the_end_of_a_process_that_never_began_stands_behind_what_hive_wrote_since() {
        let mut log = Processes::default();
        // A terminal of before, which is over.
        log.take((at(-20), Mark::Taken, event(4)));
        log.take((at(-10), Mark::End, event(5)));
        log.take((at(0), Mark::Hive, event(1)));
        log.written = Some(at(700));
        let end = |log: &Processes| log.end(Own::NeverBegan(at(0)), event(3));
        assert_eq!(end(&log), Some(at(701)));
        log.take((at(300), Mark::Taken, event(2)));
        assert_eq!(end(&log), Some(at(300)), "and not behind a terminal");
    }
}
