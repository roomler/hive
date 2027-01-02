//! The engine that plays a script.
//!
//! The engine reads no clock, opens no socket and writes no file. Its caller asks it what comes
//! next, carries what it says, and tells it what came back. So the same script and the same
//! answers give the same bytes on every surface, on every system, in one process or in many.
//!
//! # How a step is played
//!
//! - A step is said on every surface that the session has and that the dialect states it on, in
//!   the order of [`Surface::ALL`], as one [`Next::Say`]. Its caller carries them in that order
//!   and gives the answer of each answered one back with [`Engine::answered`] before it carries
//!   the next.
//! - A tool call is said twice where a surface states it before it runs: first before, and the
//!   answers decide what runs. The first answer that refuses it or holds it keeps it from running:
//!   it is said after as a call that never ran, which took no time, refused with the reason of
//!   that answer. Otherwise the last answer that rewrites its input gives the input that runs. An
//!   answer that does not read, one that adds context, and a hook that gives no answer, let it run
//!   as its script says.
//! - A prompt is said twice where a surface states it before it begins its turn, and the answers
//!   decide whether it does. The first answer that refuses it or holds it keeps it out: it is said
//!   on no surface after, begins no turn, and the session goes on with the step after it. Any
//!   other answer lets it in, and it is said after as its script says. The answer to anything else
//!   changes nothing.
//! - A step that waits says nothing until what it waits for came. What came is said at the time
//!   and the count of that step: a follow-up as the prompt of the turn that it begins, an
//!   interrupt as the wait itself, which ends its turn, and the answer to the permission that the
//!   session asked for last as the harness's decision of it. The end of the workers and a stop
//!   are said by nothing: the session goes on with the next step.
//! - An answer is taken only by the wait that follows the permission of its id. A tool call of
//!   that id that the session makes after a no is said as a call that never ran, which took no
//!   time, and its hooks are not asked.
//! - What comes before the step that takes it is kept for that step, in the order it came. A stop
//!   is kept only where the step that comes next waits for one: otherwise the session ends at once
//!   and says nothing more.
//! - The end of the process ([`Step::End`]) is said, and then the session is done with its exit
//!   code. A script that runs out is done with 0.
//!
//! # The one order
//!
//! Each step of a script has a place in the one order of its scenario ([`Engine::turn_of`]). A
//! step keeps its place until the engine went past it: a tool call through both of its moments,
//! and a step that waits until what it waits for came and was said. So a caller that is granted
//! a place asks [`Engine::step`] until the place changes, and the plan that it plays puts what
//! answers a wait before the wait.

use std::collections::{BTreeSet, VecDeque};

use hive_core::event::Source;

use super::dialect::{Dialect, Moment, Said, Verdict};
use super::script::{Awaited, Decision, Script, Step, Timed, ToolEnd};

/// Where a harness puts what it says.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Surface {
    /// A hook that is an HTTP request, whose answer the harness waits for.
    HookHttp,
    /// A hook that is a command, fed on standard input, whose output is the answer.
    HookCommand,
    /// The command of the status line, fed on standard input.
    StatusLine,
    /// The JSON stream on standard output.
    Stream,
    /// The transcript file.
    Transcript,
    /// A telemetry request.
    Telemetry,
}

impl Surface {
    /// Every surface, in the order that the engine says one step on them.
    pub const ALL: &'static [Self] = &[
        Self::HookHttp,
        Self::HookCommand,
        Self::StatusLine,
        Self::Stream,
        Self::Transcript,
        Self::Telemetry,
    ];

    /// The source that Hive takes this surface as.
    pub fn source(self) -> Source {
        match self {
            Self::HookHttp | Self::HookCommand => Source::Hook,
            Self::StatusLine => Source::StatusLine,
            Self::Stream => Source::LaunchStream,
            Self::Transcript => Source::TranscriptImport,
            Self::Telemetry => Source::Telemetry,
        }
    }
}

/// Which surfaces a fake session has, as its harness was started and set up.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Surfaces(pub Vec<Surface>);

/// One thing that the engine says on one surface.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Emitted {
    /// The surface.
    pub surface: Surface,
    /// The bytes, whole: one request body, one input of a command, one line with its line feed.
    pub bytes: Vec<u8>,
    /// Whether the harness waits for an answer to it.
    pub answered: bool,
}

/// What the engine does next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Next {
    /// It says this, in this order. Its caller gives the answer of each answered one back with
    /// [`Engine::answered`] before it asks again.
    Say(Vec<Emitted>),
    /// It waits for this from outside.
    Wait(Awaited),
    /// The process ends with this exit code.
    Done(i32),
}

/// What came to a session from outside.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Came {
    /// A follow-up prompt.
    FollowUp(String),
    /// An interrupt.
    Interrupt,
    /// A stop.
    Stop,
    /// Every worker of the session ended.
    WorkersEnded,
    /// The answer to the permission that the session asked for under this id.
    Answered {
        /// The id of the permission, as the session asked for it.
        id: String,
        /// The answer.
        verdict: Decision,
    },
}

impl Came {
    /// Whether this is what a step that waits for `awaited` takes, where `asked` is the id of
    /// the permission that the session asked for last, if it asked for one.
    fn answers(&self, awaited: Awaited, asked: Option<&str>) -> bool {
        match (self, awaited) {
            (Self::Answered { id, .. }, Awaited::Answer) => asked == Some(id.as_str()),
            (Self::FollowUp(_), Awaited::FollowUp)
            | (Self::Interrupt, Awaited::Interrupt)
            | (Self::Stop, Awaited::Stop)
            | (Self::WorkersEnded, Awaited::Workers) => true,
            _ => false,
        }
    }
}

/// Why a tool call is said as a call that never ran, where the answer to its permission was a no.
pub const DENIED: &str = "the permission was denied";

/// The answers so far to a tool call or a prompt that was said before it happens.
#[derive(Default)]
struct Asked {
    /// The reason of the first answer that refused it or held it.
    refused: Option<String>,
    /// The input of the last answer that rewrote it.
    input: Option<String>,
}

/// One fake session in play.
pub struct Engine {
    script: Script,
    dialect: Box<dyn Dialect>,
    surfaces: Surfaces,
    at: usize,
    /// The turn that is open: the count of the prompt that began it.
    turn: Option<u64>,
    /// What came from outside before the step that takes it, in the order it came.
    kept: VecDeque<Came>,
    /// The tool call or the prompt at `at` was said before it happens, and these are its answers
    /// so far.
    asked: Option<Asked>,
    /// The ids of the permissions that an answer from outside denied.
    denied: BTreeSet<String>,
    /// The ids of the permissions that an answer from outside answered, each once.
    answered: BTreeSet<String>,
    /// Whether an answer came to no open permission, so that the session ends with 1 where its
    /// script ends it with 0.
    faulted: bool,
    /// The exit code, once the session is done.
    ended: Option<i32>,
}

impl Engine {
    /// A session at the first step of its script.
    pub fn new(script: Script, dialect: Box<dyn Dialect>, surfaces: Surfaces) -> Self {
        Self {
            script,
            dialect,
            surfaces,
            at: 0,
            turn: None,
            kept: VecDeque::new(),
            asked: None,
            denied: BTreeSet::new(),
            answered: BTreeSet::new(),
            faulted: false,
            ended: None,
        }
    }

    /// The same session at the step of this count, as a process takes it up that goes on after
    /// another process said every step before it. It says nothing of the steps before, and knows
    /// the turn that they left open.
    pub fn going_on_at(mut self, count: u64) -> Self {
        let at = usize::try_from(count).map_or(self.script.steps.len(), |at| {
            at.min(self.script.steps.len())
        });
        for (index, timed) in self.script.steps.iter().take(at).enumerate() {
            self.turn = match timed.step {
                Step::Prompt { .. } | Step::Await(Awaited::FollowUp) => Some(Self::count_of(index)),
                Step::Stop | Step::Await(Awaited::Interrupt) | Step::End { .. } => None,
                _ => self.turn,
            };
        }
        self.at = at;
        self
    }

    /// The place in the one order of the scenario of the step that comes next, or none where the
    /// session is done or its script ran out. The conductor grants by it.
    pub fn turn_of(&self) -> Option<u64> {
        if self.ended.is_some() {
            return None;
        }
        self.script.steps.get(self.at).map(|timed| timed.turn_of)
    }

    /// The count of the step that comes next: where a process that takes the session up again
    /// goes on.
    pub fn next_count(&self) -> u64 {
        Self::count_of(self.at)
    }

    /// The step that comes next, where the session has not ended.
    pub fn next_step(&self) -> Option<&Step> {
        if self.ended.is_some() {
            return None;
        }
        self.script.steps.get(self.at).map(|timed| &timed.step)
    }

    /// What the step that comes next waits for, where it is a step that waits.
    pub fn waits_for(&self) -> Option<Awaited> {
        match self.script.steps.get(self.at) {
            Some(Timed {
                step: Step::Await(awaited),
                ..
            }) if self.ended.is_none() => Some(*awaited),
            _ => None,
        }
    }

    /// What the session does next.
    pub fn step(&mut self) -> Next {
        if let Some(exit) = self.ended {
            return Next::Done(self.exit_of(exit));
        }
        let Some(step) = self
            .script
            .steps
            .get(self.at)
            .map(|timed| timed.step.clone())
        else {
            return self.end(0);
        };
        match step {
            Step::Await(awaited) => match self.take(awaited) {
                Some(Came::FollowUp(text)) => self.said(Step::Prompt {
                    text,
                    nobody: false,
                }),
                Some(Came::Interrupt) => self.said(Step::Await(Awaited::Interrupt)),
                Some(Came::Stop | Came::WorkersEnded) => {
                    self.at += 1;
                    Next::Say(Vec::new())
                }
                Some(Came::Answered { id, verdict }) => {
                    let tool = self.permission().map(|(_, tool)| tool).unwrap_or_default();
                    if verdict == Decision::Deny {
                        self.denied.insert(id.clone());
                    }
                    self.said(Step::Decided { id, tool, verdict })
                }
                None => Next::Wait(awaited),
            },
            Step::Tool {
                id, name, input, ..
            } if self.denied.contains(&id) => self.said(Step::Tool {
                id,
                name,
                input,
                takes_ms: 0,
                ends: ToolEnd::Refused {
                    text: DENIED.to_owned(),
                },
            }),
            Step::Tool { .. } if self.asked.is_none() => {
                let before = self.say(&step, Moment::Before);
                if before.is_empty() {
                    self.ran(step, Asked::default())
                } else {
                    self.asked = Some(Asked::default());
                    Next::Say(before)
                }
            }
            Step::Tool { .. } => {
                let asked = self.asked.take().unwrap_or_default();
                self.ran(step, asked)
            }
            Step::Prompt { .. } if self.asked.is_none() => {
                let before = self.say(&step, Moment::Before);
                if before.is_empty() {
                    self.said(step)
                } else {
                    self.asked = Some(Asked::default());
                    Next::Say(before)
                }
            }
            Step::Prompt { .. } => match self.asked.take().unwrap_or_default().refused {
                Some(_) => {
                    self.at += 1;
                    Next::Say(Vec::new())
                }
                None => self.said(step),
            },
            step => self.said(step),
        }
    }

    /// The answer to what the engine said on a surface that waits for one.
    pub fn answered(&mut self, surface: Surface, answer: &[u8]) -> Verdict {
        let verdict = self.dialect.reads(surface, answer);
        if let Some(asked) = &mut self.asked {
            match &verdict {
                Verdict::Refused(why) | Verdict::Held(why) => {
                    asked.refused.get_or_insert_with(|| why.clone());
                }
                Verdict::Rewritten(input) => asked.input = Some(input.clone()),
                Verdict::GoOn | Verdict::Context(_) | Verdict::Unread => {}
            }
        }
        verdict
    }

    /// Something came from outside while the session waited, or before the step that waits for
    /// it. A stop that the step that comes next does not wait for ends the session at once. An
    /// answer is taken only to a permission that the session has said and that has had no answer
    /// yet. An answer to an id that it never asked, one that comes before its permission, and a
    /// second answer are taken as nothing, and the session, which goes on, ends with 1 where its
    /// script ends it with 0: the play that sent such an answer fails, and a steer sent after it
    /// still reaches the session.
    pub fn came(&mut self, came: Came) {
        if came == Came::Stop && self.waits_for() != Some(Awaited::Stop) {
            self.ended.get_or_insert(0);
            return;
        }
        if let Came::Answered { id, .. } = &came {
            let asked = self.script.steps.iter().take(self.at).any(
                |timed| matches!(&timed.step, Step::Permission { id: asked, .. } if asked == id),
            );
            if !asked || !self.answered.insert(id.clone()) {
                self.faulted = true;
                return;
            }
        }
        self.kept.push_back(came);
    }

    /// The first kept thing that a step waiting for `awaited` takes.
    fn take(&mut self, awaited: Awaited) -> Option<Came> {
        let asked = self.permission().map(|(id, _)| id);
        let index = self
            .kept
            .iter()
            .position(|came| came.answers(awaited, asked.as_deref()))?;
        self.kept.remove(index)
    }

    /// The id and the tool of the permission that the session asked for last, before the step
    /// that comes next.
    fn permission(&self) -> Option<(String, String)> {
        self.script
            .steps
            .iter()
            .take(self.at)
            .rev()
            .find_map(|timed| match &timed.step {
                Step::Permission { id, tool, .. } => Some((id.clone(), tool.clone())),
                _ => None,
            })
    }

    /// A tool call after its answers: refused, or run with the input that the answers left.
    fn ran(&mut self, step: Step, asked: Asked) -> Next {
        let Step::Tool {
            id,
            name,
            input,
            takes_ms,
            ends,
        } = step
        else {
            return self.said(step);
        };
        let ran = match asked.refused {
            Some(why) => Step::Tool {
                id,
                name,
                input,
                takes_ms: 0,
                ends: ToolEnd::Refused { text: why },
            },
            None => Step::Tool {
                id,
                name,
                input: asked.input.unwrap_or(input),
                takes_ms,
                ends,
            },
        };
        self.said(ran)
    }

    /// Says a step as it happened, and goes past it.
    fn said(&mut self, step: Step) -> Next {
        if matches!(step, Step::Prompt { .. }) {
            self.turn = Some(Self::count_of(self.at));
        }
        let emitted = self.say(&step, Moment::After);
        if matches!(
            step,
            Step::Stop | Step::Await(Awaited::Interrupt) | Step::End { .. }
        ) {
            self.turn = None;
        }
        if let Step::End { exit } = step {
            self.ended = Some(exit);
        }
        self.at += 1;
        Next::Say(emitted)
    }

    /// The time of the step with this count, in milliseconds of Unix time.
    pub fn time_of(&self, count: u64) -> i64 {
        let step = usize::try_from(count).ok();
        let timed = step.and_then(|at| self.script.steps.get(at));
        let after = timed.map_or(0, |timed| timed.at_ms);
        (self.script.start_ms).saturating_add(i64::try_from(after).unwrap_or(i64::MAX))
    }

    /// What the dialect says of a step at the place `at`, at a moment.
    fn say(&self, step: &Step, moment: Moment) -> Vec<Emitted> {
        let said = Said {
            script: &self.script,
            at_ms: self.time_of(Self::count_of(self.at)),
            count: Self::count_of(self.at),
            turn: self.turn,
            moment,
            step,
        };
        self.dialect.says(&said, &self.surfaces)
    }

    /// The session is done with this exit code.
    fn end(&mut self, exit: i32) -> Next {
        let exit = *self.ended.get_or_insert(exit);
        Next::Done(self.exit_of(exit))
    }

    /// The exit code of the session: 1 in place of 0 where an answer came to no open permission.
    fn exit_of(&self, exit: i32) -> i32 {
        if exit == 0 && self.faulted { 1 } else { exit }
    }

    /// The count of the step at an index of the script.
    fn count_of(index: usize) -> u64 {
        u64::try_from(index).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::native::{Line, Native, Reply};
    use crate::fake::script::Usage;
    use crate::fake::script::example::{START_MS, every_step, script, tool};

    /// Every surface.
    fn all() -> Surfaces {
        Surfaces(Surface::ALL.to_vec())
    }

    /// A session of the native dialect.
    fn engine(script: Script, surfaces: Surfaces) -> Engine {
        Engine::new(script, Box::new(Native), surfaces)
    }

    /// The line that one thing said holds.
    fn line(one: &Emitted) -> Line {
        serde_json::from_slice(&one.bytes)
            .unwrap_or_else(|error| panic!("the native dialect said no line: {error}"))
    }

    /// The lines of what the engine said, where it said something.
    fn lines(next: Next) -> Vec<Line> {
        match next {
            Next::Say(emitted) => emitted.iter().map(line).collect(),
            other => panic!("the engine did not say the step that comes next: {other:?}"),
        }
    }

    /// An answer that lets the harness go on.
    fn go_on(_: &Emitted) -> Option<Vec<u8>> {
        Some(Reply::GoOn.bytes())
    }

    /// Plays a session to its end: each answered thing gets the answer of `answer`, and each step
    /// that waits is given what it waits for. It gives what each `Say` said, in its order.
    fn played(
        engine: &mut Engine,
        mut answer: impl FnMut(&Emitted) -> Option<Vec<u8>>,
    ) -> Vec<Vec<Emitted>> {
        let mut said = Vec::new();
        for _ in 0..10_000 {
            match engine.step() {
                Next::Say(emitted) => {
                    for one in &emitted {
                        if one.answered
                            && let Some(bytes) = answer(one)
                        {
                            engine.answered(one.surface, &bytes);
                        }
                    }
                    said.push(emitted);
                }
                Next::Wait(awaited) => engine.came(match awaited {
                    Awaited::FollowUp => Came::FollowUp("Go on.".into()),
                    Awaited::Interrupt => Came::Interrupt,
                    Awaited::Workers => Came::WorkersEnded,
                    Awaited::Stop => Came::Stop,
                    Awaited::Answer => panic!("the scripts of these plays wait for no answer"),
                }),
                Next::Done(exit) => {
                    assert_eq!(
                        exit, 0,
                        "the play ended with another exit code than its script"
                    );
                    return said;
                }
            }
        }
        panic!(
            "the engine played 10000 times and did not end: look at Engine::step in crates/hive-testkit/src/fake/engine.rs"
        )
    }

    /// The counts of the steps that one surface stated, in their order.
    fn counts(said: &[Vec<Emitted>], surface: Surface) -> Vec<u64> {
        said.iter()
            .flatten()
            .filter(|one| one.surface == surface)
            .map(|one| line(one).count)
            .collect()
    }

    /// The same script and the same answers give the same bytes, whatever else changed between
    /// two plays, and a line of the version 1 has one form.
    #[test]
    fn one_script_gives_the_same_bytes_twice() {
        let first = played(&mut engine(every_step(), all()), go_on);
        let second = played(&mut engine(every_step(), all()), go_on);
        assert!(!first.is_empty(), "a play of every step said nothing");
        assert_eq!(
            first, second,
            "one script gave other bytes in a second play, so the engine or the native dialect reads something beside the script and the answers: look at crates/hive-testkit/src/fake/engine.rs and native.rs"
        );
        let prompt = first
            .iter()
            .flatten()
            .find(|one| one.surface == Surface::Stream && line(one).count == 1)
            .unwrap_or_else(|| panic!("the stream does not state the prompt"));
        assert_eq!(
            String::from_utf8_lossy(&prompt.bytes),
            concat!(
                r#"{"fake":1,"harness":"hive-fake","version":"1.0.0","session":"coordinator","parent":null,"model":"model-a","workspace":"shop-backend","at_ms":1894003200000,"count":1,"turn":1,"moment":"after","step":{"prompt":{"text":"Deliver the ticket."}}}"#,
                "\n"
            ),
            "the form of a line of the version 1 changed, which an adapter that tests against LINE reads: look at Line in crates/hive-testkit/src/fake/native.rs"
        );
    }

    /// One step is said on each surface that the session has and that states it, in the order of
    /// `Surface::ALL`, as one line on all of them. What one surface says does not hang on which
    /// other surfaces the session has.
    #[test]
    fn a_step_is_said_on_every_surface_the_session_has_in_one_order() {
        let full = played(&mut engine(every_step(), all()), go_on);
        let mut sets: Vec<Vec<Surface>> =
            Surface::ALL.iter().map(|surface| vec![*surface]).collect();
        sets.push(vec![Surface::HookCommand, Surface::Telemetry]);
        sets.push(vec![Surface::Transcript, Surface::StatusLine]);
        sets.push(Surface::ALL.iter().rev().copied().collect());
        for set in sets {
            let said = played(&mut engine(every_step(), Surfaces(set.clone())), go_on);
            for emitted in &said {
                let places: Vec<Option<usize>> = emitted
                    .iter()
                    .map(|one| {
                        Surface::ALL
                            .iter()
                            .position(|surface| *surface == one.surface)
                    })
                    .collect();
                assert!(
                    places.windows(2).all(|pair| pair[0] < pair[1]),
                    "one step was not said in the order of Surface::ALL on {set:?}: look at Native::says in crates/hive-testkit/src/fake/native.rs"
                );
                assert!(
                    emitted.iter().all(|one| set.contains(&one.surface)),
                    "a step was said on a surface that the session does not have, {set:?}: look at Native::says"
                );
                let lines: Vec<Line> = emitted.iter().map(line).collect();
                assert!(
                    lines.windows(2).all(|pair| pair[0] == pair[1]),
                    "one step said two lines on two surfaces of {set:?}: look at Native::says"
                );
            }
            for surface in &set {
                let on = |said: &[Vec<Emitted>]| -> Vec<Emitted> {
                    said.iter()
                        .flatten()
                        .filter(|one| one.surface == *surface)
                        .cloned()
                        .collect()
                };
                assert_eq!(
                    on(&said),
                    on(&full),
                    "what {surface:?} says hangs on the other surfaces of the session, {set:?}: look at Native::says"
                );
            }
        }
        let tools_twice = vec![
            0, 1, 2, 3, 4, 4, 5, 5, 6, 6, 7, 8, 9, 11, 14, 15, 16, 17, 19,
        ];
        for (surface, stated) in [
            (Surface::HookHttp, tools_twice.clone()),
            (Surface::HookCommand, tools_twice),
            (Surface::StatusLine, vec![10, 12]),
            (
                Surface::Stream,
                vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15, 16, 17, 19],
            ),
            (
                Surface::Transcript,
                vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 15, 16, 17],
            ),
            (Surface::Telemetry, vec![3, 4, 5, 6, 10, 16]),
        ] {
            assert_eq!(
                counts(&full, surface),
                stated,
                "{surface:?} does not state the steps that the table of the native dialect gives it: look at the module text and `states` in crates/hive-testkit/src/fake/native.rs"
            );
        }
        let before: Vec<Line> = full
            .iter()
            .flatten()
            .map(line)
            .filter(|line| line.moment == Moment::Before)
            .collect();
        assert!(
            before.len() == 6
                && before
                    .iter()
                    .all(|line| matches!(line.step, Step::Tool { .. })),
            "only a tool call is said before it runs, on each hook: look at Engine::step"
        );
    }

    /// A short session of one tool call on five surfaces, each tool line answered by `answers`
    /// before it runs: the first for the HTTP hook, the second for the command hook.
    fn tool_play(answers: [Vec<u8>; 2]) -> Vec<Line> {
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Clean up.".into(),
                    nobody: false,
                },
            ),
            (1000, tool("coordinator.t1", "cargo test")),
            (41_000, Step::Stop),
            (41_000, Step::End { exit: 0 }),
        ]);
        let surfaces = Surfaces(vec![
            Surface::HookHttp,
            Surface::HookCommand,
            Surface::Stream,
            Surface::Transcript,
            Surface::Telemetry,
        ]);
        played(&mut engine(script, surfaces), |one| {
            match (line(one).moment, one.surface) {
                (Moment::Before, Surface::HookHttp) => Some(answers[0].clone()),
                (Moment::Before, Surface::HookCommand) => Some(answers[1].clone()),
                _ => go_on(one),
            }
        })
        .iter()
        .flatten()
        .map(line)
        .filter(|line| line.count == 2)
        .collect()
    }

    /// The tool call of `tool_play` as it ran: its moments, and the step that the lines after it
    /// state, one on each of the five surfaces.
    fn ran(lines: &[Line]) -> Step {
        let (before, after): (Vec<&Line>, Vec<&Line>) =
            lines.iter().partition(|line| line.moment == Moment::Before);
        assert_eq!(
            before.len(),
            2,
            "the call was not said before it ran on both hooks"
        );
        assert!(
            before
                .iter()
                .all(|line| line.step == tool("coordinator.t1", "cargo test")),
            "the hook was not asked about the call that the model asked for"
        );
        assert_eq!(
            after.len(),
            5,
            "the call was not said after it ran on five surfaces"
        );
        assert!(
            after.windows(2).all(|pair| pair[0] == pair[1]),
            "two surfaces disagree on how the call ran"
        );
        after[0].step.clone()
    }

    /// A refusal on either hook keeps the call from running: it is said as a call that never ran,
    /// which took no time, and a rewrite beside the refusal does not run it either.
    #[test]
    fn a_refused_tool_is_not_run() {
        let refuse = Reply::Refused {
            why: "not on this branch".into(),
        }
        .bytes();
        let rewrite = Reply::Rewritten {
            input: "cargo test --offline".into(),
        }
        .bytes();
        let refused = Step::Tool {
            id: "coordinator.t1".into(),
            name: "Bash".into(),
            input: "cargo test".into(),
            takes_ms: 0,
            ends: ToolEnd::Refused {
                text: "not on this branch".into(),
            },
        };
        for answers in [
            [refuse.clone(), Reply::GoOn.bytes()],
            [Reply::GoOn.bytes(), refuse.clone()],
            [rewrite.clone(), refuse.clone()],
            [refuse.clone(), rewrite.clone()],
        ] {
            assert_eq!(
                ran(&tool_play(answers)),
                refused,
                "a refused tool call ran, or was not said as refused: look at Engine::answered and Engine::ran in crates/hive-testkit/src/fake/engine.rs"
            );
        }
    }

    /// The last answer that rewrites the input of a call gives the input that runs, and the call
    /// ends as its script says.
    #[test]
    fn a_rewritten_input_is_the_input_that_runs() {
        let rewrite = |input: &str| {
            Reply::Rewritten {
                input: input.into(),
            }
            .bytes()
        };
        for (answers, runs) in [
            (
                [rewrite("cargo test --offline"), Reply::GoOn.bytes()],
                "cargo test --offline",
            ),
            (
                [Reply::GoOn.bytes(), rewrite("cargo test --offline")],
                "cargo test --offline",
            ),
            (
                [rewrite("cargo check"), rewrite("cargo test -q")],
                "cargo test -q",
            ),
            ([Reply::GoOn.bytes(), Reply::GoOn.bytes()], "cargo test"),
        ] {
            assert_eq!(
                ran(&tool_play(answers)),
                tool("coordinator.t1", runs),
                "the input that ran is not the input that the answers left: look at Engine::answered and Engine::ran in crates/hive-testkit/src/fake/engine.rs"
            );
        }
    }

    /// A hold on either hook keeps the call from running as a refusal does, with the reason of the
    /// first answer that refused or held it, since nobody answers a hold in a fake session. An
    /// answer that adds context lets it run as its script says.
    #[test]
    fn a_held_tool_is_not_run_and_context_lets_it_run() {
        let hold = Reply::Held {
            why: "waits for the person".into(),
        }
        .bytes();
        let refuse = Reply::Refused {
            why: "not on this branch".into(),
        }
        .bytes();
        let context = Reply::Context {
            texts: vec!["the tests are slow".into()],
        }
        .bytes();
        let stopped = |why: &str| Step::Tool {
            id: "coordinator.t1".into(),
            name: "Bash".into(),
            input: "cargo test".into(),
            takes_ms: 0,
            ends: ToolEnd::Refused { text: why.into() },
        };
        for (answers, ends) in [
            (
                [hold.clone(), Reply::GoOn.bytes()],
                stopped("waits for the person"),
            ),
            (
                [context.clone(), hold.clone()],
                stopped("waits for the person"),
            ),
            (
                [hold.clone(), refuse.clone()],
                stopped("waits for the person"),
            ),
            (
                [refuse.clone(), hold.clone()],
                stopped("not on this branch"),
            ),
            (
                [context.clone(), context.clone()],
                tool("coordinator.t1", "cargo test"),
            ),
        ] {
            assert_eq!(
                ran(&tool_play(answers)),
                ends,
                "a held call ran, or a call with context did not run as its script says: look at Engine::answered and Engine::ran in crates/hive-testkit/src/fake/engine.rs"
            );
        }
    }

    /// A prompt that nobody typed is said on each hook before it begins its turn. A refusal or a
    /// hold on either hook keeps it out: it is said on no surface after, begins no turn, and the
    /// session goes on with the step after it. Any other answer lets it in. A prompt that the
    /// person typed is asked nothing before.
    #[test]
    fn a_prompt_that_nobody_typed_is_asked_before_and_a_hold_keeps_it_out() {
        let prompt = |nobody: bool| {
            script(vec![
                (0, Step::Start { resumed_from: None }),
                (
                    0,
                    Step::Prompt {
                        text: "Warm the cache.".into(),
                        nobody,
                    },
                ),
                (1000, Step::End { exit: 0 }),
            ])
        };
        let hold = Reply::Held {
            why: "the session is cold".into(),
        }
        .bytes();
        let refuse = Reply::Refused { why: "no".into() }.bytes();
        let context = Reply::Context {
            texts: vec!["the cache is cold".into()],
        }
        .bytes();
        let play = |nobody: bool, answers: [Vec<u8>; 2]| -> Vec<Line> {
            played(&mut engine(prompt(nobody), all()), |one| {
                match (line(one).moment, one.surface) {
                    (Moment::Before, Surface::HookHttp) => Some(answers[0].clone()),
                    (Moment::Before, Surface::HookCommand) => Some(answers[1].clone()),
                    _ => go_on(one),
                }
            })
            .iter()
            .flatten()
            .map(line)
            .collect()
        };
        let before = |lines: &[Line]| {
            lines
                .iter()
                .filter(|line| line.moment == Moment::Before)
                .count()
        };
        let turns = |lines: &[Line]| {
            lines
                .iter()
                .filter(|line| line.moment == Moment::After)
                .filter(|line| matches!(line.step, Step::Prompt { .. }))
                .count()
        };
        for answers in [
            [hold.clone(), Reply::GoOn.bytes()],
            [Reply::GoOn.bytes(), hold.clone()],
            [context.clone(), refuse.clone()],
        ] {
            let lines = play(true, answers);
            assert_eq!(
                (before(&lines), turns(&lines)),
                (2, 0),
                "a prompt that nobody typed was not asked on both hooks, or a hold or a refusal let it in: look at Engine::step in crates/hive-testkit/src/fake/engine.rs"
            );
            assert!(
                lines
                    .iter()
                    .filter(|line| line.moment == Moment::After)
                    .all(|line| line.turn.is_none()),
                "a prompt that was kept out began a turn"
            );
        }
        for answers in [
            [Reply::GoOn.bytes(), Reply::GoOn.bytes()],
            [context.clone(), context.clone()],
        ] {
            let lines = play(true, answers);
            assert_eq!(
                (before(&lines), turns(&lines)),
                (2, 4),
                "a prompt that nobody typed and that the answers let in was not said after on the four surfaces that state it"
            );
        }
        let typed = play(false, [hold.clone(), hold]);
        assert_eq!(
            (before(&typed), turns(&typed)),
            (0, 4),
            "a prompt that the person typed was asked before, or was kept out"
        );
    }

    /// An answer that is no reply of the dialect, and a hook that gives no answer, let the harness
    /// go on: the play is the play of answers that go on, byte for byte.
    #[test]
    fn an_answer_that_does_not_read_lets_the_harness_go_on() {
        let going_on = played(&mut engine(every_step(), all()), go_on);
        for answer in [
            &b""[..],
            &b"not json"[..],
            &b"\"refused\""[..],
            &b"{\"refused\":{}}"[..],
            &b"{\"refused\":{\"why\":\"no\",\"more\":1}}"[..],
            &b"{\"rewritten\":{\"input\":1}}"[..],
            &b"{\"go_on\":null}{"[..],
            &b"[\"go_on\"]"[..],
        ] {
            for surface in [Surface::HookHttp, Surface::HookCommand] {
                assert_eq!(
                    Native.reads(surface, answer),
                    Verdict::Unread,
                    "an answer that is no reply was read: look at Native::reads: {}",
                    String::from_utf8_lossy(answer)
                );
            }
            assert_eq!(
                played(&mut engine(every_step(), all()), |_| Some(answer.to_vec())),
                going_on,
                "an answer that does not read changed the play: look at Engine::answered: {}",
                String::from_utf8_lossy(answer)
            );
        }
        assert_eq!(
            played(&mut engine(every_step(), all()), |_| None),
            going_on,
            "a hook that gave no answer changed the play: look at Engine::step"
        );
    }

    /// A step that waits says nothing and keeps its place until what it waits for came. What came
    /// before is kept for it, what answers another wait does not end it, and what came is said at
    /// the time and the count of the wait. A stop that no step waits for ends the session at once.
    #[test]
    fn a_session_that_waits_says_nothing_until_it_came() {
        let mut waiting = engine(
            script(vec![
                (0, Step::Start { resumed_from: None }),
                (
                    0,
                    Step::Prompt {
                        text: "Deliver the ticket.".into(),
                        nobody: false,
                    },
                ),
                (5000, Step::Await(Awaited::Interrupt)),
                (9000, Step::Await(Awaited::FollowUp)),
                (
                    10_000,
                    Step::Request(Usage {
                        input: 10,
                        cache_read: 0,
                        cache_write: 0,
                        output: 5,
                        takes_ms: 1000,
                        model: None,
                    }),
                ),
                (20_000, Step::Await(Awaited::Workers)),
                (21_000, Step::Stop),
                (30_000, Step::Await(Awaited::Stop)),
                (30_000, Step::End { exit: 3 }),
            ]),
            Surfaces(vec![Surface::Stream]),
        );
        let at = |line: &Line| {
            (
                line.count,
                line.turn,
                line.at_ms - START_MS,
                line.step.clone(),
            )
        };
        let said = |next: Next| -> Vec<(u64, Option<u64>, i64, Step)> {
            lines(next).iter().map(at).collect()
        };
        assert_eq!(said(waiting.step()).len(), 1);
        assert_eq!(
            said(waiting.step())[0].1,
            Some(1),
            "a prompt does not begin its turn"
        );
        let wait = |engine: &mut Engine, awaited: Awaited, place: u64| {
            for _ in 0..3 {
                assert_eq!(
                    engine.step(),
                    Next::Wait(awaited),
                    "a step that waits said something, or went past before what it waits for came: look at Engine::step in crates/hive-testkit/src/fake/engine.rs"
                );
                assert_eq!(
                    engine.turn_of(),
                    Some(place),
                    "a step that waits left its place"
                );
            }
        };
        wait(&mut waiting, Awaited::Interrupt, 3);
        waiting.came(Came::FollowUp("Go on.".into()));
        wait(&mut waiting, Awaited::Interrupt, 3);
        waiting.came(Came::WorkersEnded);
        wait(&mut waiting, Awaited::Interrupt, 3);
        waiting.came(Came::Interrupt);
        assert_eq!(
            said(waiting.step()),
            vec![(2, Some(1), 5000, Step::Await(Awaited::Interrupt))],
            "an interrupt is not said as the end of its turn, at the time and the count of its wait"
        );
        assert_eq!(
            said(waiting.step()),
            vec![(
                3,
                Some(3),
                9000,
                Step::Prompt {
                    text: "Go on.".into(),
                    nobody: false
                }
            )],
            "a follow-up that came before its wait is not said as the prompt of a turn, at the time and the count of its wait"
        );
        assert_eq!(said(waiting.step())[0].1, Some(3));
        assert_eq!(
            waiting.step(),
            Next::Say(Vec::new()),
            "the end of the workers, kept for its wait, said something"
        );
        assert_eq!(said(waiting.step())[0].3, Step::Stop);
        wait(&mut waiting, Awaited::Stop, 8);
        waiting.came(Came::Stop);
        assert_eq!(
            waiting.step(),
            Next::Say(Vec::new()),
            "a stop that its wait took ended the session or said something"
        );
        assert_eq!(
            said(waiting.step())[0],
            (8, None, 30_000, Step::End { exit: 3 })
        );
        assert_eq!(waiting.turn_of(), None, "a session that ended has a place");
        assert_eq!(waiting.step(), Next::Done(3));
        assert_eq!(waiting.step(), Next::Done(3));

        let mut stopped = engine(every_step(), all());
        assert!(matches!(stopped.step(), Next::Say(_)));
        stopped.came(Came::Stop);
        assert_eq!(
            (stopped.turn_of(), stopped.step()),
            (None, Next::Done(0)),
            "a stop that no step waits for did not end the session at once: look at Engine::came"
        );
    }

    /// A wait for an answer takes only the answer to the permission that the session asked for
    /// last, and says it as the harness's decision at its own time and count. After a no, the call
    /// of the same id is said once, as a call that never ran, without asking its hooks; after a
    /// yes, it runs as its script says. An answer that comes after its permission and before its
    /// wait is kept for the wait.
    #[test]
    fn a_permission_answered_from_outside_decides_its_call() {
        let permission = |id: &str| Step::Permission {
            id: id.into(),
            tool: "Bash".into(),
            input: "git push".into(),
        };
        let mut session = engine(
            script(vec![
                (0, Step::Start { resumed_from: None }),
                (
                    0,
                    Step::Prompt {
                        text: "Deliver the ticket.".into(),
                        nobody: false,
                    },
                ),
                (1000, permission("p1")),
                (2000, Step::Await(Awaited::Answer)),
                (3000, tool("p1", "git push")),
                (4000, permission("p2")),
                (5000, Step::Await(Awaited::Answer)),
                (6000, tool("p2", "git push")),
                (7000, Step::Stop),
            ]),
            Surfaces(vec![Surface::HookHttp]),
        );
        for _ in 0..3 {
            assert!(matches!(session.step(), Next::Say(_)));
        }
        let answered = |id: &str, verdict: Decision| Came::Answered {
            id: id.into(),
            verdict,
        };
        assert_eq!(session.step(), Next::Wait(Awaited::Answer));
        session.came(Came::FollowUp("Go on.".into()));
        assert_eq!(
            session.step(),
            Next::Wait(Awaited::Answer),
            "a wait for the answer to p1 took a follow-up: look at Came::answers"
        );
        session.came(answered("p1", Decision::Deny));
        let said = |next: Next| -> Vec<(u64, i64, Moment, Step)> {
            lines(next)
                .into_iter()
                .map(|line| (line.count, line.at_ms - START_MS, line.moment, line.step))
                .collect()
        };
        let decided = |id: &str, verdict| Step::Decided {
            id: id.into(),
            tool: "Bash".into(),
            verdict,
        };
        assert_eq!(
            said(session.step()),
            vec![(3, 2000, Moment::After, decided("p1", Decision::Deny))],
            "the answer is not said as the decision of its permission at the time and the count of its wait"
        );
        assert_eq!(
            said(session.step()),
            vec![(
                4,
                3000,
                Moment::After,
                Step::Tool {
                    id: "p1".into(),
                    name: "Bash".into(),
                    input: "git push".into(),
                    takes_ms: 0,
                    ends: ToolEnd::Refused {
                        text: DENIED.into()
                    },
                }
            )],
            "a call whose permission was denied ran, or asked its hooks first: look at Engine::step"
        );
        assert!(matches!(session.step(), Next::Say(_)));
        session.came(answered("p2", Decision::Allow));
        assert_eq!(
            said(session.step()),
            vec![(6, 5000, Moment::After, decided("p2", Decision::Allow))],
            "an answer that came before its wait was not kept for it"
        );
        let before = said(session.step());
        assert_eq!(
            before.iter().map(|one| one.2).collect::<Vec<_>>(),
            vec![Moment::Before],
            "a call whose permission was allowed did not ask its hooks before it ran"
        );
        session.answered(Surface::HookHttp, &Reply::GoOn.bytes());
        assert_eq!(said(session.step())[0].3, tool("p2", "git push"));
    }

    /// An answer is taken only to a permission that the session has said and that has had no
    /// answer yet. An answer to an id that it never asked, one that comes before its permission,
    /// and a second answer are each taken as nothing, and the session goes on and ends with 1.
    #[test]
    fn an_answer_to_no_open_permission_ends_the_session_with_1() {
        let permission = |id: &str| Step::Permission {
            id: id.into(),
            tool: "Bash".into(),
            input: "git push".into(),
        };
        let answered = |id: &str| Came::Answered {
            id: id.into(),
            verdict: Decision::Allow,
        };
        let waiting = || {
            let mut session = engine(
                script(vec![
                    (0, Step::Start { resumed_from: None }),
                    (1000, permission("p1")),
                    (2000, Step::Await(Awaited::Answer)),
                    (3000, permission("p2")),
                    (4000, Step::Await(Awaited::Answer)),
                    (5000, Step::Stop),
                ]),
                Surfaces(vec![Surface::HookHttp]),
            );
            for _ in 0..2 {
                assert!(matches!(session.step(), Next::Say(_)), "the script starts");
            }
            assert_eq!(session.step(), Next::Wait(Awaited::Answer), "p1 waits");
            session
        };
        for (case, answers) in [
            (
                "an answer to an id that the session never asked",
                vec!["zz"],
            ),
            ("an answer that comes before its permission", vec!["p2"]),
            ("a second answer to one permission", vec!["p1", "p1"]),
        ] {
            let mut session = waiting();
            for id in answers {
                session.came(answered(id));
            }
            assert_eq!(
                played_to_its_end(&mut session),
                1,
                "{case} did not make the session end with 1: look at Engine::came"
            );
        }
        let mut session = waiting();
        assert_eq!(
            played_to_its_end(&mut session),
            0,
            "a session whose permissions were each answered once did not end with 0"
        );
        let mut session = waiting();
        session.came(answered("zz"));
        assert_eq!(
            session.step(),
            Next::Wait(Awaited::Answer),
            "an answer to an id that the session never asked was taken for p1, or ended the session at once"
        );
    }

    /// Plays a session to its end, answering each permission once at its wait, and gives its exit
    /// code.
    fn played_to_its_end(session: &mut Engine) -> i32 {
        loop {
            match session.step() {
                Next::Say(_) => {}
                Next::Wait(Awaited::Answer) => {
                    let (id, _) = session
                        .permission()
                        .unwrap_or_else(|| panic!("a wait for an answer follows no permission"));
                    session.came(Came::Answered {
                        id,
                        verdict: Decision::Allow,
                    });
                }
                Next::Done(exit) => return exit,
                other => panic!("the session waits for what the test gives none: {other:?}"),
            }
        }
    }

    /// A session taken up again at a count says what one play says from that count on, with the
    /// turn that the steps before left open, and nothing of the steps before.
    #[test]
    fn a_session_taken_up_again_says_what_one_play_says_from_its_count() {
        let full: Vec<Line> = played(&mut engine(every_step(), all()), go_on)
            .iter()
            .flatten()
            .map(line)
            .collect();
        let steps = every_step().steps.len();
        for count in 0..=steps + 1 {
            let count = u64::try_from(count).unwrap_or(u64::MAX);
            let mut resumed = engine(every_step(), all()).going_on_at(count);
            let tail: Vec<Line> = played(&mut resumed, go_on)
                .iter()
                .flatten()
                .map(line)
                .collect();
            let from: Vec<Line> = full
                .iter()
                .filter(|line| line.count >= count)
                .cloned()
                .collect();
            assert_eq!(
                tail, from,
                "a session taken up again at the count {count} does not say what one play says from there: look at Engine::going_on_at in crates/hive-testkit/src/fake/engine.rs"
            );
        }
    }
}
