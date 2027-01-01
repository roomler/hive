//! Whose process was the last one on a session, by its starts and its ends.
//!
//! Hive goes on with a session that the person started, where the person asks for it, and the person may take it back
//! into a terminal, as they may take one that Hive launched. So that Hive once ran it says nothing of now. Whoever
//! holds the session now is asked its permissions: one of Hive's on the stream of its process, and any other by its
//! hooks. The run tree and the inbox both have to know which of the two it is, and both ask here.
//!
//! | The event | What it says |
//! |---|---|
//! | `session.launched` | Hive started the first process of it |
//! | `session.resumed` that Hive recorded with an actor | somebody asked for it, and Hive started its process |
//! | `session.resumed` that Hive recorded without one | the process that Hive holds runs on, and no other one is in the session: a stop was not carried out, the end was that of another process, or another one is gone that told no end |
//! | `session.resumed` of any other source | a process took the session up: the one that Hive has just started, or another one |
//! | `session.ended` | the process that ran it is gone |
//!
//! Hive's process is the last one on the session from the launch or from the record of Hive on, until it ended and
//! another process took the session up, in whichever order these two came: the person may take the session back into
//! a terminal while the process of Hive waits for words. **Which start is that of Hive's own process:** the first one
//! that another source says behind the record of Hive, with no end between the two. The hook of a launched one says a
//! start and no resume, so behind a launch the first resume is that of another process already. Its hook says so as
//! the hook of any start does, and names no process in the log. A start at the time of an end comes after it, as the
//! tree takes it, and so does a record of Hive.
//!
//! **Whose end it is, the log does not say.** The harness tells its end with no process in it. Where the person opens
//! the session in a terminal beside the process of Hive and closes that one again, the rule says "the person" from
//! this end on, though Hive's process alone runs. So it does until somebody records that the process of Hive runs on,
//! as who holds that process can, or until Hive goes on with the session again.
//!
//! **Nothing is refused for it.** The command of a prompt does not ask this rule: its words go into the process that
//! Hive holds, whoever else is in the session. The web UI and the terminal UI offer no field while an end stands, and
//! offer it again once a terminal opens the session after it. A door that asks the rule is a change of its own.
//!
//! **Where it stays wrong**, as far as it is known:
//!
//! | What happened | What the rule says | What comes of it |
//! |---|---|---|
//! | The person opens a terminal before the hook of Hive's process came, or that hook is lost, or that process never began. Or the start of the terminal itself is told by no hook, as in a profile without them | "Hive" for as long as that terminal runs, until the next start | The permissions of that terminal are not raised in Hive, and its prompts do not count as the person's. Hive sends nothing into it, since it holds no process of it |
//! | A stop of Hive's process is recorded, the person opens a terminal, and only then it is said that the stop was not carried out. That process is lost later | "Hive" for as long as that terminal runs | The same |
//! | An end comes between the record of Hive and the first hook of its process, while that process runs: the person closes their terminal in that moment, or their terminal was killed and its loss is written only then. The hook then reads as a start of another process | "the person", though Hive's process alone runs, until it is recorded that it runs on | Hive's process waits and is given nothing. Who writes a loss asks [`Last::is_awaited`] first |
//! | A terminal beside Hive's process is closed, a second one is opened, and that one is killed, so that nothing tells its end | The same | The same |
//! | A clock was set back, or this build does not read one of the events | Either of the two | Either of the above, until the next start of a process of Hive |
//! | A session is stopped as it starts, so its first hook comes behind the end and reads as a start of another process | "the person", though no other process ran | Nothing, as the session is over |
//!
//! Where a process of Hive is lost, whoever held it records the end, also where the person took the session up
//! meanwhile. Without that end the rule says "Hive" while the terminal runs. At the time of [`Last::in_it_since`] it
//! ends nothing of theirs.
//!
//! **The answer hangs on no order of arrival**, and an event that comes again with another text counts by that text
//! alone: each mark is held with the id of its event, and the answer reads them in the order of their times. A session
//! has few: one or two for each time that somebody took it up.

use std::collections::BTreeSet;

use hive_core::event::{Data, Event, EventId, Source};
use hive_core::time::Timestamp;

/// What an event says of the processes of its session. At one time an end comes before a start, and the record of Hive
/// before the hook of its process.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Mark {
    /// The process is gone.
    End,
    /// Hive started the session itself.
    Launched,
    /// Hive started a process on it, since somebody asked for it.
    Hive,
    /// The process of Hive runs on, whatever end the log holds.
    RanOn,
    /// A process took it up, as another source than Hive says.
    Taken,
}

impl Mark {
    /// What `event` says, or `None` where it says nothing of it.
    pub fn of(event: &Event) -> Option<Self> {
        match (&event.data, &event.source, &event.actor) {
            (Data::SessionEnded(_), ..) => Some(Self::End),
            (Data::SessionLaunched(_), ..) => Some(Self::Launched),
            (Data::SessionResumed(_), Source::Hive, Some(_)) => Some(Self::Hive),
            (Data::SessionResumed(_), Source::Hive, None) => Some(Self::RanOn),
            (Data::SessionResumed(_), ..) => Some(Self::Taken),
            _ => None,
        }
    }
}

/// The marks of one session, each with the id of its event.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Last {
    marks: BTreeSet<(Timestamp, Mark, EventId)>,
}

/// What the marks say, read in their order.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct Said {
    /// Whether Hive launched the session or went on with it.
    by_hive: bool,
    /// Whether the hook of the process that Hive started is still to come.
    is_awaited: bool,
    /// Whether a process took the session up that Hive did not start.
    is_taken: bool,
    /// When the first of those did that no end follows, and no word that the process of Hive runs on.
    since: Option<Timestamp>,
    /// Whether a process ended since a process was last said to run that Hive holds.
    is_over: bool,
}

impl Last {
    /// Takes the mark `mark` of the event `id` of the time `at`, in place of an earlier text of it.
    pub fn take(&mut self, mark: Mark, at: Timestamp, id: EventId) {
        self.marks.retain(|(_, _, held)| *held != id);
        self.marks.insert((at, mark, id));
    }

    /// Whether the last process on the session is one of Hive, which launched the session or started a process to go
    /// on with it, since somebody asked for it.
    ///
    /// It is no leave to write into the session: it holds as well while the person is in it in a terminal beside the
    /// process of Hive ([`Last::in_it_since`]).
    pub fn is_hives(&self) -> bool {
        let said = self.said();
        said.by_hive && !(said.is_taken && said.is_over)
    }

    /// Whether a process took the session up since Hive last went on with it, other than the one that Hive started
    /// then. Of a session with which Hive never went on, whether any took it up. A process of Hive may run on beside
    /// it.
    pub fn is_taken(&self) -> bool {
        self.said().is_taken
    }

    /// Since when a process that Hive did not start runs a session in which Hive had one, or `None` where the log says
    /// nothing of one, as of a session that only the person ever ran:
    /// the first start of another process behind the last end, and behind the last word that Hive's own runs on. An
    /// end of Hive's process at that time comes before that start, so the session goes on, and the rule names Hive no
    /// more.
    ///
    /// It says what was told and proves nothing of now: a terminal that was killed is still in it, and where two are
    /// open and one is closed, `None` is said of both, as it is behind the word that the process of Hive runs on.
    pub fn in_it_since(&self) -> Option<Timestamp> {
        self.said().since
    }

    /// Whether Hive went on with the session and the first hook of its process has not come yet. A process that was
    /// known before is none of it then, so that such a one is gone is no end of the session.
    pub fn is_awaited(&self) -> bool {
        self.said().is_awaited
    }

    /// The end that no start follows, by its time and its event: nobody took the session up since. A turn says
    /// nothing here, as the process of Hive may take one behind the end of a terminal.
    ///
    /// It is no proof that nothing runs the session: another terminal may have been open before that end, and the
    /// process of Hive too. `None` says nothing of the process of Hive either: a start behind the end may be its own.
    pub fn ended(&self) -> Option<(Timestamp, EventId)> {
        let (at, mark, id) = self.marks.last()?;
        (*mark == Mark::End).then_some((*at, *id))
    }

    /// How many marks it holds.
    pub(super) fn held(&self) -> usize {
        self.marks.len()
    }

    fn said(&self) -> Said {
        let mut said = Said::default();
        for (at, mark, _) in &self.marks {
            match mark {
                Mark::Launched => {
                    said = Said {
                        by_hive: true,
                        ..Said::default()
                    };
                }
                Mark::Hive => {
                    said = Said {
                        by_hive: true,
                        is_awaited: true,
                        ..Said::default()
                    };
                }
                Mark::RanOn => (said.is_over, said.since) = (false, None),
                Mark::Taken if said.is_awaited => said.is_awaited = false,
                Mark::Taken => {
                    said.is_taken = true;
                    if said.by_hive {
                        said.since.get_or_insert(*at);
                    }
                }
                Mark::End => {
                    (said.is_awaited, said.is_over, said.since) = (false, true, None);
                }
            }
        }
        said
    }
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;

    use super::*;

    fn at(second: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_484_800_000 + second * 1000).expect("a time")
    }

    fn event(number: u8) -> EventId {
        EventId::new(at(0), [number; RANDOM_BYTES])
    }

    /// The marks, each of an event of its own, which are numbered from 1.
    fn of(marks: &[(Mark, i64)]) -> Last {
        let mut last = Last::default();
        for (id, (mark, second)) in (1..).zip(marks) {
            last.take(*mark, at(*second), event(id));
        }
        last
    }

    /// Each row goes on with the one before it.
    #[test]
    fn hives_process_is_the_last_one_until_another_takes_the_session_up_after_an_end() {
        use Mark::{End, Hive, RanOn, Taken};
        let life = [
            ("the person closed it", End, 10, false),
            ("they took it up again in a terminal", Taken, 20, false),
            ("they closed it once more", End, 30, false),
            ("Hive goes on with it", Hive, 40, true),
            ("the hook of that process says so too", Taken, 41, true),
            ("a stop is recorded", End, 50, true),
            ("and was not carried out", RanOn, 51, true),
            ("Hive's process is gone", End, 60, true),
            ("the person takes it back into a terminal", Taken, 70, false),
            ("and closes it there", End, 80, false),
            ("Hive goes on with it a second time", Hive, 90, true),
            ("the hook of that process", Taken, 91, true),
            (
                "a terminal beside Hive's process, which runs on",
                Taken,
                95,
                true,
            ),
            ("a stop of Hive's process is recorded", End, 96, false),
            ("and that one was not carried out either", RanOn, 97, true),
            (
                "Hive's process ends, and the terminal stays",
                End,
                100,
                false,
            ),
            ("Hive goes on with it a third time", Hive, 110, true),
            ("its process never began", End, 111, true),
            ("a terminal within the same second", Taken, 111, false),
        ];
        let mut marks = Vec::new();
        for (what, mark, second, is_hives) in life {
            marks.push((mark, second));
            assert_eq!(of(&marks).is_hives(), is_hives, "{what}");
        }
    }

    /// The person takes a session that Hive launched into a terminal, beside the process of Hive and after it.
    #[test]
    fn a_session_that_hive_launched_is_hives_until_another_process_is_the_last_one() {
        use Mark::{End, Hive, Launched, Taken};
        let life = [
            ("Hive launched it", Launched, 10, true),
            ("a terminal beside Hive's process", Taken, 20, true),
            (
                "Hive's process ends, and the terminal stays",
                End,
                30,
                false,
            ),
            ("Hive goes on with it", Hive, 40, true),
            ("its process ends", End, 50, true),
            ("the person takes it up in a terminal", Taken, 60, false),
        ];
        let mut marks = Vec::new();
        for (what, mark, second, is_hives) in life {
            marks.push((mark, second));
            assert_eq!(of(&marks).is_hives(), is_hives, "{what}");
        }
    }

    /// A terminal beside Hive's process is opened and closed. The log does not say whose end that was, so the person
    /// counts until whoever holds Hive's process says that it runs on.
    #[test]
    fn a_terminal_that_was_closed_beside_hives_process_counts_until_that_one_is_said_to_run_on() {
        use Mark::{End, Hive, Launched, RanOn, Taken};
        let gone_on = [(Hive, 10), (Taken, 11), (Taken, 20), (End, 30), (RanOn, 41)];
        let launched = [(Launched, 11), (Taken, 20), (End, 30), (RanOn, 41)];
        for life in [&gone_on[..], &launched] {
            let before = of(&life[..life.len() - 1]);
            let (end, id) = (at(30), event(u8::try_from(life.len() - 1).expect("few")));
            assert!(!before.is_hives(), "nobody knows whose end it was");
            assert_eq!(before.ended(), Some((end, id)));
            let after = of(life);
            assert!(after.is_hives() && after.is_taken(), "Hive's runs on");
            assert_eq!(after.ended(), None, "its end is to come");
            let again = [life, &[(End, 50)]].concat();
            assert!(!of(&again).is_hives(), "one of the two ended again");
        }
    }

    /// An end stands until a start follows it, whoever started. At one time the start comes after it.
    #[test]
    fn an_end_stands_until_a_start_follows_it() {
        use Mark::{End, Hive, RanOn, Taken};
        assert_eq!(Last::default().ended(), None);
        let ends = [(Taken, 10), (End, 20), (End, 30)];
        assert_eq!(of(&ends).ended(), Some((at(30), event(3))));
        for start in [Hive, RanOn, Taken] {
            assert_eq!(of(&[(End, 20), (start, 20)]).ended(), None, "{start:?}");
            assert_eq!(
                of(&[(start, 19), (End, 20)]).ended(),
                Some((at(20), event(2)))
            );
        }
    }

    /// The process of Hive is lost while another one is in the session, and nobody saw it end. The end that is
    /// written of it, at the time since when the other one is in it, has the rule name that one, and it ends nothing
    /// that stands.
    #[test]
    fn an_end_of_hives_process_finds_its_place_before_whoever_is_in_the_session() {
        use Mark::{End, Hive, Launched, RanOn, Taken};
        let life = [
            ("Hive goes on with it", Hive, 10, None),
            ("the hook of its process", Taken, 11, None),
            ("a terminal beside it", Taken, 20, Some(20)),
            ("a second one", Taken, 25, Some(20)),
            ("one of them ends", End, 30, None),
            ("and Hive's runs on", RanOn, 41, None),
            ("the person is in it again", Taken, 50, Some(50)),
            ("Hive goes on with it again", Hive, 60, None),
            ("the hook of that process", Taken, 61, None),
            ("a terminal beside that one", Taken, 70, Some(70)),
        ];
        let mut marks = Vec::new();
        for (what, mark, second, since) in life {
            marks.push((mark, second));
            let last = of(&marks);
            assert_eq!(last.in_it_since(), since.map(at), "{what}");
            let Some(since) = since else { continue };
            assert!(last.is_hives(), "{what}: the premise");
            let lost = of(&[&marks[..], &[(End, since)]].concat());
            assert!(!lost.is_hives(), "{what}");
            assert_eq!(lost.ended(), None, "{what}: somebody is in it");
        }
        let launched = [(Launched, 10), (Taken, 20)];
        assert_eq!(of(&launched).in_it_since(), Some(at(20)));
        assert!(!of(&[launched[0], launched[1], (End, 20)]).is_hives());
        let by_hand = [(Taken, 10), (End, 20), (Taken, 30)];
        assert_eq!(of(&by_hand).in_it_since(), None, "Hive was never in it");
        // A word behind that start takes back an end of its time too, so such an end would change nothing.
        let stopped = [(Hive, 10), (Taken, 11), (End, 30), (Taken, 35), (RanOn, 41)];
        assert_eq!(of(&stopped).in_it_since(), None);
        assert!(of(&[&stopped[..], &[(End, 35)]].concat()).is_hives());
    }

    /// Between the record of Hive and the first hook of its process. An end in that time takes the hook of that process
    /// for a start of another one, as the table of the file says.
    #[test]
    fn hives_process_is_awaited_from_the_record_until_its_first_hook_or_an_end() {
        use Mark::{End, Hive, Launched, RanOn, Taken};
        let life = [
            (
                "Hive launched it, which tells no start",
                Launched,
                10,
                false,
            ),
            ("Hive's process ends", End, 20, false),
            ("Hive goes on with it", Hive, 30, true),
            ("the hook of its process", Taken, 31, false),
            ("a terminal beside it", Taken, 40, false),
            ("that one is closed", End, 50, false),
            ("Hive's runs on", RanOn, 61, false),
            ("Hive goes on with it again", Hive, 70, true),
            (
                "the terminal of before is said to be lost only now",
                End,
                70,
                true,
            ),
            ("and so at a later time", End, 71, false),
        ];
        let mut marks = Vec::new();
        for (what, mark, second, is_awaited) in life {
            marks.push((mark, second));
            assert_eq!(of(&marks).is_awaited(), is_awaited, "{what}");
        }
        marks.push((Taken, 72));
        assert!(
            !of(&marks).is_hives(),
            "the hook of Hive's process came after that end"
        );
        assert_eq!(of(&marks).ended(), None);
    }

    /// Nobody asked for what Hive records without an actor.
    #[test]
    fn a_stop_that_was_not_carried_out_makes_no_session_hives() {
        let marks = [(Mark::End, 10), (Mark::RanOn, 11), (Mark::Taken, 12)];
        assert!(!of(&marks).is_hives() && !of(&marks[..2]).is_taken());
        assert!(of(&marks).is_taken(), "the person took it up");
    }

    /// At one time an end is read before a start, and the record of Hive before the hook of its process, whatever the
    /// ids.
    #[test]
    fn marks_of_one_time_are_read_in_one_order() {
        use Mark::{End, Hive, Taken};
        for life in [[End, Hive, Taken], [Taken, Hive, End], [Hive, Taken, End]] {
            let last = of(&life.map(|mark| (mark, 10)));
            assert!(last.is_hives() && !last.is_taken(), "{life:?}");
        }
    }

    /// An event that comes again counts by its last text.
    #[test]
    fn an_event_that_comes_again_counts_by_its_last_text() {
        use Mark::{End, Hive, Taken};
        let life = [(Hive, 10), (Taken, 11), (End, 20), (Taken, 30)];
        let mut last = of(&life);
        assert!(!last.is_hives(), "the premise");
        last.take(End, at(40), event(3));
        assert_eq!(last, {
            let mut life = life;
            life[2].1 = 40;
            of(&life)
        });
        // The end came after the start of the other process, which then was there beside that of Hive.
        assert!(!last.is_hives());
        last.take(Taken, at(5), event(4));
        assert!(last.is_hives(), "the other process was there before Hive");
    }
}
