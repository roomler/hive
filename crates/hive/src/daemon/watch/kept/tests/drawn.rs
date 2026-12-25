//! Drawn lives of one session over a daemon that starts again, held against who sent each act. Two harnesses
//! name their process, and one names none, so its starts come by the spool and late.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::spine::{EndCause, SessionEnd};
use proptest::prelude::*;

use super::*;

/// The harnesses that name their process.
const NAMED: [u32; 2] = [41, 43];

/// An act of a life.
#[derive(Clone, Copy, Debug)]
enum Act {
    /// The harness takes the session up, in a new process where its last one was killed.
    Starts(u32),
    /// The harness takes the session up as the daemon does not hear it: its start waits in the spool, which names
    /// no process, and comes after so many further acts.
    Waits(u32, usize),
    /// The harness that nobody names takes the session up. Its hook comes after so many further acts.
    Unnamed(usize),
    /// A hook of a harness that took the session up and runs. It comes after so many further acts, as one of
    /// which the call waits.
    Hook(u32, usize),
    /// The process of the harness is killed, and leaves its record.
    Killed(u32),
    /// The harness reports the end of the session in a hook that names its process, and goes with its record. The
    /// hook comes after so many further acts.
    Ends(u32, usize),
    /// The harness that nobody named reports the end, where it runs the session.
    Over,
    /// The harness that nobody named does something in the session, where it runs it. Its hook comes live.
    GoesOn,
    /// The tick of the ends, with the records of both harnesses.
    Tick,
    /// An hour without a word, in which all that was late comes and many ticks pass. It ends the session where no
    /// harness that names its process runs, and the session goes on.
    Quiet,
    /// The daemon starts again, and the system refuses the file of the home for so many ticks.
    Restart(usize),
}

fn act() -> impl Strategy<Value = Act> {
    let named = || prop::sample::select(NAMED.to_vec());
    prop_oneof![
        1 => named().prop_map(Act::Starts),
        1 => (named(), 0..4_usize).prop_map(|(id, late)| Act::Waits(id, late)),
        2 => (0..4_usize).prop_map(Act::Unnamed),
        3 => (named(), prop_oneof![2 => Just(0), 1 => 1..4_usize])
            .prop_map(|(id, late)| Act::Hook(id, late)),
        1 => named().prop_map(Act::Killed),
        2 => (named(), prop_oneof![2 => Just(0), 1 => 1..3_usize])
            .prop_map(|(id, late)| Act::Ends(id, late)),
        1 => Just(Act::Over),
        2 => Just(Act::GoesOn),
        2 => Just(Act::Tick),
        1 => Just(Act::Quiet),
        2 => prop_oneof![2 => Just(0), 1 => 1..3_usize].prop_map(Act::Restart),
    ]
}

/// What comes late.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Late {
    /// A start of the harness that nobody names.
    Start,
    /// A hook of a harness that names its process.
    Hook(u32),
    /// The end that a hook reports, with the process that it names. One that waits in the spool names none.
    End(Option<u32>),
}

/// A session, and what runs it.
struct Life {
    /// The file of the home while the system refuses it, and for how many ticks more. It stands before the home,
    /// which takes its folder away as it goes.
    shut: Option<(Shut, usize)>,
    home: Home,
    told: Arc<Told>,
    watched: Watched,
    session: SessionId,
    /// The time, in minutes.
    at: i64,
    /// What comes late: after how many acts more, and when it was fired.
    late: Vec<(usize, i64, Late)>,
    /// When the last start of the session was fired, and in which process where one was named.
    last: (i64, Option<u32>),
    /// Of each harness that took the session up: when its process was made, when it last wrote its record,
    /// and whether it runs.
    harnesses: BTreeMap<u32, (u64, i64, bool)>,
    /// When the last process was made.
    made: u64,
    /// The processes of the harnesses that the file names.
    kept: BTreeSet<(u32, u64)>,
    /// The harness of the last start, while nothing but ticks and late starts came after it.
    alone: Option<u32>,
    /// Whether a hook reported the end of the session while no harness that names its process ran, and it went on
    /// since.
    rested: bool,
    /// The last end that a hook reported, and the last event of the session but that.
    end: Option<i64>,
    went: i64,
    /// Whether the harness that nobody names runs, whatever started after it.
    beside: bool,
    /// Whether it did something since the last start that named a harness, in a session of which a hook had
    /// named one that ran.
    acted: bool,
    /// The processes that a hook named, and those of them that the file says so of.
    heard: [BTreeSet<(u32, u64)>; 2],
}

impl Life {
    fn new() -> Self {
        let (home, told) = (home(), Arc::new(Told::default()));
        let watched = start(&home, &told);
        let mut life = Self {
            shut: None,
            home,
            told,
            watched,
            session: draw_session(1),
            at: 0,
            late: Vec::new(),
            last: (0, None),
            harnesses: BTreeMap::new(),
            made: 6,
            kept: BTreeSet::new(),
            alone: None,
            rested: false,
            end: None,
            went: 0,
            beside: false,
            acted: false,
            heard: Default::default(),
        };
        life.starts(41);
        life.keeps();
        life
    }

    /// Notes which processes the file names, where the daemon writes it.
    fn keeps(&mut self) {
        if self.watched.unread_since().is_none() {
            let named = self.harnesses.iter().map(|(&id, &(made, _, _))| (id, made));
            self.kept = named.collect();
            self.heard[1] = self.heard[0].clone();
        }
    }

    fn started(&mut self, id: Option<u32>, fired: i64) {
        let start = Start {
            session: self.session,
            resumed: true,
        };
        self.watched
            .started(&[start], id.map(Into::into), minute(fired));
    }

    /// The harness `id` takes the session up in its process, a new one where its last one is gone.
    fn runs(&mut self, id: u32) {
        let made = match self.harnesses.get(&id) {
            Some(&(made, _, true)) => made,
            _ => {
                self.made += 1;
                self.made
            }
        };
        self.told.runs(id, made);
        self.harnesses.insert(id, (made, self.at, true));
        self.last = (self.at, Some(id));
        self.rested = false;
        self.alone = None;
    }

    fn starts(&mut self, id: u32) {
        self.runs(id);
        self.started(Some(id), self.at);
        self.watched.watch(&[self.session], id, minute(self.at));
        self.hears(id);
        self.acted = false;
        self.alone = Some(id);
        self.went = self.at;
    }

    /// Notes that a hook names the process `id`, where it runs.
    fn hears(&mut self, id: u32) {
        if let Some(&(made, _, true)) = self.harnesses.get(&id) {
            self.heard[0].insert((id, made));
        }
    }

    /// Whether a harness runs that a hook named.
    fn one_was_heard(&self) -> bool {
        let runs = |(&id, &(made, _, runs)): (&u32, &(u64, i64, bool))| {
            runs && self.heard[0].contains(&(id, made))
        };
        self.harnesses.iter().any(runs)
    }

    /// A hook of the harness `id` that was fired at `fired` comes.
    fn hooks(&mut self, id: u32, fired: i64) {
        self.watched.watch(&[self.session], id, minute(fired));
        self.hears(id);
        self.alone = self.alone.filter(|alone| *alone == id);
        self.went = self.went.max(fired);
    }

    /// The end that a hook fired at `fired` reports comes. It names the process `id`, or none.
    fn ends(&mut self, id: Option<u32>, fired: i64) {
        if let Some(id) = id {
            self.watched.watch(&[self.session], id, minute(fired));
            (self.watched).reported_end(self.session, id, minute(fired));
            self.hears(id);
            self.alone = self.alone.filter(|alone| *alone == id);
        } else {
            // Nobody can say whose end it is, so nothing is judged until the next start or act.
            if self.last.1.is_none() {
                self.last = (self.at, Some(0));
            }
            self.acted = false;
            self.alone = None;
        }
        self.end = self.end.max(Some(fired));
    }

    /// What was late comes.
    fn comes(&mut self, due: Vec<(usize, i64, Late)>) {
        for (_, fired, late) in due {
            match late {
                Late::Hook(id) => self.hooks(id, fired),
                Late::End(id) => self.ends(id, fired),
                Late::Start => {
                    self.went = self.went.max(fired);
                    self.started(None, fired);
                }
            }
        }
    }

    /// The end that the tree holds, which the next event of the session takes back.
    fn ended(&self) -> Option<SessionEnd> {
        let at = self.end.filter(|end| *end >= self.went)?;
        Some(SessionEnd {
            at: minute(at),
            cause: EndCause::Closed {},
        })
    }

    /// Whether no harness that names its process runs.
    fn none_runs(&self) -> bool {
        self.harnesses.values().all(|&(_, _, runs)| !runs)
    }

    /// The tick of the ends, as the hub does it: where the session ended, by its silence or by a hook, the
    /// records name it alone.
    fn ticks(&mut self, quiet: Option<SessionEnd>) -> Looked {
        let ended = self.ended();
        self.rested |= ended.is_some() && self.none_runs();
        let end = quiet.or(ended);
        let end = end.as_ref();
        for (&id, &(made, wrote, _)) in &self.harnesses {
            let left = record(id, made, "one", minute(wrote));
            match end {
                Some(_) => self.watched.name_record(self.session, &left, minute(wrote)),
                None => (self.watched).watch_record(self.session, &left, minute(wrote)),
            }
        }
        let looked = self.watched.look(|_| end.is_some());
        self.watched.forget_starts(|_| Some(end));
        for &done in &looked.done {
            self.watched.let_go(done);
        }
        for &(gone, _) in &looked.gone {
            if let Some(lost) = self.watched.ending(gone) {
                self.watched.ended(lost);
            }
        }
        if let Some((shut, more)) = self.shut.take()
            && more > 1
        {
            self.shut = Some((shut, more - 1));
        }
        looked
    }

    /// Whether the harness that nobody names runs the session, and its start came.
    fn is_unnamed(&self) -> bool {
        let (fired, id) = self.last;
        id.is_none() && self.late.iter().all(|&(_, late, _)| late != fired)
    }

    /// Does `act`, and gives what broke.
    fn does(&mut self, act: Act) -> Result<(), &'static str> {
        self.at += 1;
        let was_unnamed = self.is_unnamed() || self.acted;
        let mut ended = false;
        match act {
            Act::Starts(id) => self.starts(id),
            Act::Waits(id, late) => {
                self.runs(id);
                self.late.push((late, self.at, Late::Start));
            }
            Act::Unnamed(late) => {
                self.last = (self.at, None);
                self.beside = true;
                self.alone = None;
                self.rested = false;
                self.late.push((late, self.at, Late::Start));
            }
            Act::Hook(id, late) => {
                if let Some((_, wrote, true)) = self.harnesses.get_mut(&id) {
                    *wrote = self.at;
                    self.alone = self.alone.filter(|alone| *alone == id);
                    self.late.push((late, self.at, Late::Hook(id)));
                }
            }
            Act::Ends(id, late) => {
                if self.harnesses.get(&id).is_some_and(|&(_, _, runs)| runs) {
                    if late == 0 {
                        self.ends(Some(id), self.at);
                    } else {
                        self.late.push((late, self.at, Late::End(Some(id))));
                    }
                    self.harnesses.remove(&id);
                    self.told.ended(id);
                    self.alone = None;
                    if self.last.1 == Some(id) {
                        self.last = (self.at, Some(0));
                    }
                }
            }
            Act::Over if self.beside => {
                self.beside = false;
                self.ends(None, self.at);
            }
            Act::GoesOn if self.beside => {
                self.watched.acts_unnamed(&[self.session], minute(self.at));
                self.acted |= self.one_was_heard();
                self.alone = None;
                self.went = self.at;
            }
            Act::Over | Act::GoesOn => {}
            Act::Killed(id) => {
                if let Some((_, _, runs)) = self.harnesses.get_mut(&id) {
                    *runs = false;
                    self.told.ended(id);
                    self.alone = self.alone.filter(|alone| *alone != id);
                }
            }
            Act::Tick => ended = was_unnamed && !self.ticks(None).gone.is_empty(),
            Act::Quiet => {
                let mut late = std::mem::take(&mut self.late);
                late.sort_by_key(|&(acts, _, _)| acts);
                self.comes(late);
                if self.is_unnamed() || self.acted {
                    for _ in 0..4 {
                        ended |= !self.ticks(None).gone.is_empty();
                    }
                    if self.watched.may_wait(self.session) == self.none_runs() {
                        return Err("a silence ends a session that a harness runs, or none");
                    }
                    if self.none_runs() {
                        let end = SessionEnd {
                            at: minute(self.at),
                            cause: EndCause::Lost {},
                        };
                        self.ticks(Some(end));
                    }
                }
            }
            Act::Restart(ticks) => {
                self.shut = None;
                if self.watched.unread_since().is_some() || self.rested {
                    // The daemon that ends wrote nothing, so what came to it is lost, or it alone knew that
                    // the record of a killed harness counts no more. So nothing is judged until the next start.
                    self.last = (self.at, Some(0));
                    self.acted = false;
                }
                // It is so too with a harness that was named to it alone, so that one ends with it.
                for (&id, (made, _, runs)) in &mut self.harnesses {
                    if *runs && !self.kept.contains(&(id, *made)) {
                        *runs = false;
                        self.told.ended(id);
                    }
                }
                // The call of a hook ends with the daemon, and its frame in the spool says no process here.
                self.late
                    .retain(|(_, _, late)| !matches!(late, Late::Hook(_)));
                for (_, _, late) in &mut self.late {
                    if let Late::End(id) = late {
                        *id = None;
                    }
                }
                if ticks > 0 {
                    self.shut = Some((shut(&file(&self.home)), ticks));
                }
                let clock = SimulatedClock::new(minute(self.at));
                let told = Arc::clone(&self.told);
                (self.watched, _) = start_on(&self.home, told, Some(BOOT), &clock);
                self.heard[0] = self.heard[1].clone();
                self.alone = None;
            }
        }
        let due: Vec<_> = (self.late.extract_if(.., |(acts, _, _)| *acts == 0)).collect();
        for (acts, _, _) in &mut self.late {
            *acts -= 1;
        }
        self.comes(due);
        self.keeps();
        let knows = self.watched.knows(self.session);
        if self.is_unnamed() && knows {
            return Err("the harness that nobody named passes as the person");
        }
        if self.acted && knows {
            return Err("the harness that nobody named acted, and passes as the person");
        }
        if ended {
            return Err("the session goes on, and the watch ends it");
        }
        if self.alone.is_some() && !knows {
            return Err("the harness of the last start is not known");
        }
        Ok(())
    }
}

proptest! {
    /// Once the start came of a harness that nobody named, and until another one takes the session up, and once
    /// such a harness acted beside one that a hook named, the session is not known and the watch does not end it, whatever the earlier harnesses do and however they end,
    /// in whatever order the hooks come, over a restart and a file that the system refuses. A silence ends it
    /// where no harness that names its process runs, and only there. A harness that names itself is known from
    /// its start on, until it is killed or another act comes.
    #[test]
    fn a_session_is_never_known_by_a_harness_before_the_last(
        acts in prop::collection::vec(act(), 1..17),
    ) {
        let mut life = Life::new();
        for (n, &act) in acts.iter().enumerate() {
            let broke = life.does(act);
            prop_assert_eq!(broke, Ok(()), "at the act {}: {:?}", n, act);
        }
    }
}
