//! From a scenario to a plan: one script for each session, and one order of everything.
//!
//! # What a play becomes
//!
//! Each session of the file plays its plays from its start on, one after another, and each of a
//! `count` does so with `${n}` of its id filled. A play becomes steps of the session's script,
//! each at the time where the step before it ended.
//!
//! | Play | Steps |
//! |---|---|
//! | the start | `start`, at `starts`, and for each further session of a `count`, `every` later |
//! | `prompt`, `spawn`, `question`, `compact`, `status`, `stop`, `end` | the step of that name |
//! | `put` | a prompt that nobody typed. The harness asks its hooks before it, where its dialect does. With `answer: held` its hook holds it, so it begins no turn (the bench answers the hook with a hold, which reaches a session of a version that its adapter was tested against): until the next `prompt`, `put`, `wait`, `rotate` or `end`, only a `pause` may follow it, and anything else is refused |
//! | `usage` | one request, which takes its `takes` |
//! | `tool` | one call, which takes its `takes`. Without a `result` it gives three invented words |
//! | `permission` | one ask. Where it is `decided`, the decision, after the person's answer, and where it is allowed, the call that it asked for, under the id of the ask, which takes its `takes` and gives its `result`, or three invented words |
//! | `limit` | one report of a limit, which resets `resets_in` after it |
//! | `work` | `requests` requests, each followed by its share of the `tools` calls. Each count, each sum of tokens and the span `over` are spread by whole division, with the rest on the first ones, so that the sums of the plays are the sums of the steps |
//! | `part` | the plays of the part, `times` times. A text that is one slot, `"${name}"`, takes the value that `with` gives it, with that value's type, and `${n}` the number of the session in its `count` |
//! | `rotate` | the end of the script of this generation, and the start of the next one, `<session>.g<n>`, at the same time |
//! | `pause` | no step: the next step starts that much later. A pause that no step follows is refused |
//! | `wait` | one wait, which has its place and its time once what it waits for came: the end of every session that names it as `parent`, or the drive that the plan pairs with it, which sends the follow-up, the interrupt or the stop. A pause after a wait runs from then |
//!
//! A session whose file names no harness, model or surfaces reports the harness of the native
//! dialect, [`MODEL`], and an HTTP hook, the status line and telemetry, as a session started by
//! hand has. Its workspace is named after the session in the file, it runs on the home node where
//! it names no node of the world, and every generation keeps the parent and the node of the first.
//!
//! # The one order
//!
//! Every step of a plan has a place, a number from 1 on with no gap. The places follow the time
//! of the steps, then the order of the sessions in the file, then the order of the steps in their
//! session. An event that Hive writes and a drive stand at the place after the step that they
//! name, the events before the drives and each in the order of the file, or at their time before
//! any step of that time. Three things keep their order beyond that: a wait comes after what it
//! waits for, a decision after the answer that it takes, and a worker starts after the step that
//! spawns it. Whoever plays the plan does one place at a time and waits for its end before the
//! next: so no order is left to a thread, a socket or a system.
//!
//! # What a wait takes
//!
//! The plan pairs each wait for a follow-up, an interrupt or a stop with one drive of that kind to
//! its session, and states the pairing ([`Plan::steers`]): the first wait of a session and kind,
//! across the generations of its agent, takes the first drive of that kind to it in the order of
//! the places, and so on. So the drives of one session and kind are written in the order of their
//! times, and a file that writes them otherwise is refused with the line of the drive. A wait has
//! a place of its own, after the drive that it takes and the step before it, at the time of the
//! later of the two; a wait for the workers has one after their last steps and the step before
//! it, at the time of the latest. Other places can stand between them and the wait.
//! Whoever plays the plan gives the session what came as it comes to the wait, and the engine says
//! it at the time that it came. A follow-up or an interrupt that no wait takes is refused.
//!
//! A stop that no wait takes ends its session at once, at its place: the generation that runs then
//! plays nothing more, and no later generation starts. One that comes before the session started
//! ends it before its start, and one that comes after its end reaches nothing. A wait of a later
//! generation takes a stop only where that generation started at the place of the stop: a
//! follow-up or an interrupt is held for a generation that has not started yet until its wait, and
//! a stop is not. A stop that no wait takes and that comes while its session goes on to a wait for
//! a stop that an earlier drive sent is refused, since the session keeps a stop for the wait that
//! comes next.
//!
//! # What an answer takes
//!
//! An ask is no wait of the plan: an event of Hive or a drive written at the ask stands right after
//! it. The plan follows the inbox as the bench composes it: an event `needs_you.raised` of Hive
//! about a session, without data, raises an item about the latest ask of the session that has no
//! item yet, and an event `needs_you.answered` about a session answers its latest item that has no
//! answer. A permission that is `decided` has its decision after the answer to its item, at the
//! later of the time of the answer and the time of the ask, and the steps after the permission
//! come after the decision. A permission that is `decided` and whose item no answer reaches, and
//! an answer that reaches a permission that is not, are refused.
//!
//! A checkpoint written as a time stands after the last place at or before that time, and one
//! written as a step stands after that step and the events that Hive writes at it, before the
//! drives at it. The move of a project stands where a checkpoint with its `when` would, and the
//! plan adds a checkpoint there: the views of a checkpoint show the tree after every move at or
//! before its place, and no event says a move. The plan adds the place 0 before everything and
//! the last place, and keeps one checkpoint for each place, with the latest time that names it.
//! The project tree stays a tree after each move.
//!
//! # No random value
//!
//! The ids that a harness makes itself, of a session, a tool call and an ask, are written from the
//! names of the file: `<session>`, `<session>.g<generation>`, `<session>.t<count>`. An ask counts
//! with the tool calls, since a harness asks for a call. Where a play needs a text that the file
//! does not give, it takes it from the kit's list of invented words by the place of the step.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use serde_json::Value;

use super::{Drive, HiveSays, Play, PutAnswer, RotateOf, RunOf, Scenario, SessionOf, Span, World};
use crate::fake::engine::{Surface, Surfaces};
use crate::fake::native::HARNESS;
use crate::fake::script::{Awaited, Decision, SCRIPT, Script, Step, Timed, ToolEnd, Usage};
use crate::scrub::words::WORDS;

/// The model that a session reports where its scenario names none.
pub const MODEL: &str = "fake-model";

/// The tools that a `work` calls where it names none: the first of them.
pub const TOOLS: &[&str] = &["Bash", "Read", "Edit"];

/// How deep parts may use parts.
const DEPTH: usize = 16;

/// A scenario, expanded.
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// The start of the scenario, in milliseconds of Unix time.
    pub start_ms: i64,
    /// The seed of the play.
    pub seed: u64,
    /// One script for each session, in the order of the file, each entry of a `count` expanded
    /// and each generation of a rotated agent a script of its own.
    pub scripts: Vec<Script>,
    /// What the plan knows of each script beyond the script, in the order of `scripts`.
    pub sessions: Vec<Planned>,
    /// The installation of the scenario, as its file states it.
    pub world: World,
    /// The runs of the scenario, as its file states them.
    pub runs: Vec<RunOf>,
    /// The events that Hive writes itself, each at its place.
    pub hive: Vec<(Place, HiveSays)>,
    /// The drives, each at its place.
    pub drives: Vec<(Place, Drive)>,
    /// Where the steer of each drive goes, in the order of `drives`: none for a drive that runs a
    /// command line or calls the API. Whoever plays the plan delivers each steer here, and pairs
    /// nothing of its own.
    pub steers: Vec<Option<Steered>>,
    /// The places after which the log states its standing. The first is the place 0, before
    /// everything, and the last is the last place.
    pub checkpoints: Vec<Place>,
    /// The moves of the projects, each at its place, in the order of the places. A checkpoint
    /// stands at each.
    pub moves: Vec<(Place, Moved)>,
    /// The last place.
    pub last: u64,
    /// The places of the prompts that nobody typed and that their hook holds (`answer: held`):
    /// whoever plays the plan answers the ask before each with a hold.
    pub held: BTreeSet<u64>,
}

impl Plan {
    /// The scripts that a stop which ends a script ends with it: that script, and every later
    /// generation of its session.
    pub fn ended_with(&self, script: usize) -> impl Iterator<Item = usize> + '_ {
        let entry = self
            .sessions
            .get(script)
            .map(|planned| planned.entry.clone());
        (script..self.sessions.len())
            .filter(move |other| Some(&self.sessions[*other].entry) == entry.as_ref())
    }
}

/// Where the plan sends the steer of a drive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Steered {
    /// To the wait that takes it, by its script and the index of its step in the script. The
    /// wait has its place after the drive, and the session is given the steer as it comes to the
    /// wait: so a steer for a generation that starts after the drive is held for it until then.
    Wait { script: usize, step: usize },
    /// A stop that no wait takes, which ends this script at once at the place of the drive: the
    /// generation that runs there, or, where none runs, the next one to start, which then never
    /// starts. No later generation of the session starts ([`Plan::ended_with`]).
    Ends { script: usize },
    /// A stop that no wait takes and that comes after its session ended: it reaches nothing.
    Unheard,
}

/// A project that moves to another parent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Moved {
    /// The project, by its name in the world.
    pub project: String,
    /// The new parent, by its name, or none for the top of the tree.
    pub parent: Option<String>,
}

/// What a plan knows of one script beyond the script itself.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Planned {
    /// The session of the file that the script plays, as a `when` names it: the id of its entry,
    /// with `${n}` filled.
    pub entry: String,
    /// The generation of the script within that session, from 1.
    pub generation: u32,
    /// The run of the session, by its id in the file: its own, else its parent's, else the one run
    /// of the scenario. `None` where the scenario has no run.
    pub run: Option<String>,
    /// The surfaces of the session.
    pub surfaces: Surfaces,
    /// The node that the session runs on, by its name in the world, or `None` for the home node.
    pub node: Option<String>,
    /// For a later generation, the rotation that ended the generation before it.
    pub rotated: Option<RotateOf>,
}

/// A place in the one order of a plan, with its time.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Place {
    /// The place, from 1 on. 0 is before everything.
    pub turn_of: u64,
    /// Milliseconds after the start of the scenario.
    pub at_ms: u64,
}

/// Why a scenario does not expand.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotPlanned(pub String);

impl std::fmt::Display for NotPlanned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotPlanned {}

fn refuse<T>(what: String) -> Result<T, NotPlanned> {
    Err(NotPlanned(what))
}

/// The share of `of` that the `at`-th of `among` gets, by whole division with the rest on the
/// first ones.
fn share(of: u64, among: u64, at: u64) -> u64 {
    of / among + u64::from(at < of % among)
}

/// The name of a play, as a `when` names it.
fn play_name(play: &Play) -> &'static str {
    match play {
        Play::Prompt(_) => "prompt",
        Play::Put(_) => "put",
        Play::Spawn(_) => "spawn",
        Play::Usage(_) => "usage",
        Play::Tool(_) => "tool",
        Play::Permission(_) => "permission",
        Play::Question(_) => "question",
        Play::Work(_) => "work",
        Play::Part(_) => "part",
        Play::Rotate(_) => "rotate",
        Play::Limit(_) => "limit",
        Play::Compact => "compact",
        Play::Status => "status",
        Play::Pause(_) => "pause",
        Play::Wait(_) => "wait",
        Play::Stop => "stop",
        Play::End => "end",
    }
}

/// The surface of each name that a scenario writes.
fn surface(name: &str) -> Option<Surface> {
    Some(match name {
        "hook_http" => Surface::HookHttp,
        "hook_command" => Surface::HookCommand,
        "status_line" => Surface::StatusLine,
        "stream" => Surface::Stream,
        "transcript" => Surface::Transcript,
        "telemetry" => Surface::Telemetry,
        _ => return None,
    })
}

/// The start of a scenario, `2030-01-07T08:00:00Z`, with or without the thousandths of its second.
fn start_ms(start: &str) -> Result<i64, NotPlanned> {
    let full = match start.strip_suffix('Z') {
        Some(head) if head.len() == 19 => format!("{head}.000Z"),
        _ => start.to_owned(),
    };
    full.parse::<hive_core::time::Timestamp>()
        .map(hive_core::time::Timestamp::unix_millis)
        .or_else(|_| {
            refuse(format!(
                "the start `{start}` is no time: write it in UTC, as `2030-01-07T08:00:00Z`"
            ))
        })
}

/// Words of the kit's list, from the one that a place picks.
fn invented(place: u64, count: usize) -> String {
    let len = WORDS.len() as u64;
    (0..count as u64)
        .map(|i| WORDS[((place + i) % len) as usize])
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a step waits for beyond the step before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Awaits {
    /// The end of every session that names this one as its parent.
    Workers,
    /// The `k`-th drive that sends this to the session, from 0.
    Steer(Awaited, usize),
    /// The person's answer to the ask before it: the event of Hive that answers it.
    Answer,
}

/// A step before the plan has given it its time and its place.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Draft {
    Start,
    Prompt {
        text: String,
        nobody: bool,
        held: bool,
    },
    Spawn(usize),
    Request {
        input: u64,
        cache_read: u64,
        cache_write: u64,
        output: u64,
    },
    Tool {
        name: String,
        input: Option<String>,
        result: Option<String>,
        fails: bool,
    },
    Permission {
        tool: String,
        input: String,
    },
    /// The decision of the permission before it.
    Decided(Decision),
    /// The call that the permission before it asked for, once it is allowed.
    Call {
        result: Option<String>,
    },
    Question(String),
    Limit {
        window: String,
        used_percent: u32,
        resets_in: u64,
    },
    Compact,
    Status,
    Await(Awaited),
    Stop,
    End,
}

/// A step of a script before the order.
#[derive(Clone, Debug)]
struct Pending {
    draft: Draft,
    /// How long it takes.
    takes: u64,
    /// The time that passes before it, after the step before it ended.
    pause: u64,
    /// For a wait and a decision, what it waits for beyond the step before it.
    awaits: Option<Awaits>,
    /// The play that it came from, for a refusal.
    play: &'static str,
}

/// A script before the order.
struct Draw {
    entry: usize,
    generation: u32,
    rotated: Option<RotateOf>,
    steps: Vec<Pending>,
}

/// One session of the file, a `count` expanded.
struct Entry<'s> {
    id: String,
    of: &'s SessionOf,
    n: Option<u32>,
    start_ms: u64,
}

/// A step of a script, by the script and its place in it.
type StepAt = (usize, usize);

/// Where a `when` points.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum When {
    /// A time after the start.
    At(u64),
    /// The last step of a play.
    After(StepAt),
}

/// The expansion of the plays of the sessions into scripts.
struct Plays<'s> {
    scenario: &'s Scenario,
    entries: Vec<Entry<'s>>,
    draws: Vec<Draw>,
    /// The last step of each play of each entry, by the name of the play, in the order of the
    /// plays: `None` for a play that gave no step.
    named: BTreeMap<(usize, &'static str), Vec<Option<StepAt>>>,
    /// The count of waits of each kind in each entry, for the drive that each waits for.
    steers: BTreeMap<(usize, &'static str), usize>,
}

impl<'s> Plays<'s> {
    fn entry_of(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.id == name)
    }

    /// The script that an entry plays in now: its last.
    fn current(&self) -> usize {
        self.draws.len() - 1
    }

    /// Adds a step to the current script, with the time that passed before it.
    fn push(&mut self, draft: Draft, takes: u64, pause: &mut u64, play: &'static str) -> StepAt {
        let script = self.current();
        let steps = &mut self.draws[script].steps;
        steps.push(Pending {
            draft,
            takes,
            pause: std::mem::take(pause),
            awaits: None,
            play,
        });
        (script, steps.len() - 1)
    }

    /// Expands the plays of one entry, or of one use of a part in it.
    fn plays(
        &mut self,
        entry: usize,
        plays: &[Play],
        pause: &mut u64,
        depth: usize,
    ) -> Result<Option<StepAt>, NotPlanned> {
        let id = self.entries[entry].id.clone();
        let mut last = None;
        for play in plays {
            let script = self.current();
            if self.draws[script]
                .steps
                .last()
                .is_some_and(|step| step.draft == Draft::End)
            {
                return refuse(format!(
                    "the session {id} plays `{}` after its play `end`",
                    play_name(play)
                ));
            }
            let name = play_name(play);
            let held = self.draws[script]
                .steps
                .last()
                .is_some_and(|step| matches!(step.draft, Draft::Prompt { held: true, .. }));
            let outside = !matches!(
                play,
                Play::Prompt(_)
                    | Play::Put(_)
                    | Play::Wait(_)
                    | Play::Rotate(_)
                    | Play::End
                    | Play::Pause(_)
                    | Play::Part(_)
            );
            if held && outside {
                return refuse(format!(
                    "the session {id} plays `{name}` after a prompt that its hook holds, which begins no turn"
                ));
            }
            let at = self.play(entry, play, pause, depth)?;
            self.named.entry((entry, name)).or_default().push(at);
            last = at.or(last);
        }
        Ok(last)
    }

    /// Expands one play, and gives the last step that it made.
    fn play(
        &mut self,
        entry: usize,
        play: &Play,
        pause: &mut u64,
        depth: usize,
    ) -> Result<Option<StepAt>, NotPlanned> {
        let id = self.entries[entry].id.clone();
        let name = play_name(play);
        let step = match play {
            Play::Prompt(text) => {
                let draft = Draft::Prompt {
                    text: text.clone(),
                    nobody: false,
                    held: false,
                };
                self.push(draft, 0, pause, name)
            }
            Play::Put(put) => {
                let draft = Draft::Prompt {
                    text: put.text.clone(),
                    nobody: true,
                    held: put.answer == Some(PutAnswer::Held),
                };
                self.push(draft, 0, pause, name)
            }
            Play::Spawn(worker) => {
                let Some(spawned) = self.entry_of(worker) else {
                    return refuse(format!(
                        "the session {id} spawns {worker}, and no session is named {worker}"
                    ));
                };
                let parent = self.entries[spawned].of.parent.as_deref();
                if parent != Some(id.as_str()) {
                    return refuse(format!(
                        "the session {id} spawns {worker}, whose parent is {}",
                        parent.unwrap_or("none")
                    ));
                }
                self.push(Draft::Spawn(spawned), 0, pause, name)
            }
            Play::Usage(usage) => self.push(
                Draft::Request {
                    input: usage.input,
                    cache_read: usage.cache_read,
                    cache_write: usage.cache_write,
                    output: usage.output,
                },
                usage.takes.0,
                pause,
                name,
            ),
            Play::Tool(tool) => self.push(
                Draft::Tool {
                    name: tool.name.clone(),
                    input: Some(tool.input.clone()),
                    result: tool.result.clone(),
                    fails: tool.fails,
                },
                tool.takes.0,
                pause,
                name,
            ),
            Play::Permission(ask) => {
                if ask.decided != Some(Decision::Allow)
                    && (ask.takes != Span(0) || ask.result.is_some())
                {
                    return refuse(format!(
                        "the session {id} gives the call of its permission for `{}` a `takes` or a \
                         `result`, and a call runs only where its permission is `decided: allow`",
                        ask.input
                    ));
                }
                let asked = self.push(
                    Draft::Permission {
                        tool: ask.tool.clone(),
                        input: ask.input.clone(),
                    },
                    0,
                    pause,
                    name,
                );
                if let Some(decision) = ask.decided {
                    let decided = self.push(Draft::Decided(decision), 0, pause, name);
                    self.draws[decided.0].steps[decided.1].awaits = Some(Awaits::Answer);
                    if decision == Decision::Allow {
                        let result = ask.result.clone();
                        self.push(Draft::Call { result }, ask.takes.0, pause, name);
                    }
                }
                // A `when` that names a permission names its ask.
                asked
            }
            Play::Question(text) => self.push(Draft::Question(text.clone()), 0, pause, name),
            Play::Work(work) => return self.work(entry, work, pause),
            Play::Part(part) => return self.part(entry, part, pause, depth),
            Play::Rotate(rotate) => {
                if !["context", "account_limit", "cache"].contains(&rotate.why.as_str()) {
                    return refuse(format!(
                        "the session {id} rotates for `{}`, where a rotation is for `context`, \
                         `account_limit` or `cache`",
                        rotate.why
                    ));
                }
                if !["handoff", "pack"].contains(&rotate.from.as_str()) {
                    return refuse(format!(
                        "the session {id} rotates from `{}`, where the next generation starts \
                         from a `handoff` or a `pack`",
                        rotate.from
                    ));
                }
                let end = self.push(Draft::End, 0, pause, name);
                let generation = self.draws[self.current()].generation + 1;
                self.draws.push(Draw {
                    entry,
                    generation,
                    rotated: Some(rotate.clone()),
                    steps: vec![Pending {
                        draft: Draft::Start,
                        takes: 0,
                        pause: 0,
                        awaits: None,
                        play: name,
                    }],
                });
                end
            }
            Play::Limit(limit) => {
                if limit.used_percent > 100 {
                    return refuse(format!(
                        "the session {id} reports a limit used to {} percent",
                        limit.used_percent
                    ));
                }
                self.push(
                    Draft::Limit {
                        window: limit.window.clone(),
                        used_percent: limit.used_percent,
                        resets_in: limit.resets_in.0,
                    },
                    0,
                    pause,
                    name,
                )
            }
            Play::Compact => self.push(Draft::Compact, 0, pause, name),
            Play::Status => self.push(Draft::Status, 0, pause, name),
            Play::Pause(span) => {
                *pause = pause.saturating_add(span.0);
                return Ok(None);
            }
            Play::Wait(awaited) => {
                let awaits = match awaited {
                    Awaited::Workers => Awaits::Workers,
                    other => {
                        let count = self
                            .steers
                            .entry((entry, awaited_name(*other)))
                            .or_default();
                        *count += 1;
                        Awaits::Steer(*other, *count - 1)
                    }
                };
                let at = self.push(Draft::Await(*awaited), 0, pause, name);
                self.draws[at.0].steps[at.1].awaits = Some(awaits);
                at
            }
            Play::Stop => self.push(Draft::Stop, 0, pause, name),
            Play::End => self.push(Draft::End, 0, pause, name),
        };
        Ok(Some(step))
    }

    /// Spreads a `work` over its requests and its tool calls.
    fn work(
        &mut self,
        entry: usize,
        work: &super::WorkOf,
        pause: &mut u64,
    ) -> Result<Option<StepAt>, NotPlanned> {
        let id = &self.entries[entry].id;
        let usage = &work.usage;
        let tokens = [
            usage.input,
            usage.cache_read,
            usage.cache_write,
            usage.output,
        ];
        if work.requests == 0 && tokens.iter().any(|sum| *sum > 0) {
            return refuse(format!(
                "a work of the session {id} has tokens and no request to hold them"
            ));
        }
        if usage.takes != Span(0) {
            return refuse(format!(
                "a work of the session {id} gives its usage a span: the span of a work is `over`"
            ));
        }
        let tool = work.tool.clone().unwrap_or_else(|| TOOLS[0].to_owned());
        let requests = u64::from(work.requests);
        let tools = u64::from(work.tools);
        let steps = requests + tools;
        let mut step = 0;
        let mut last = None;
        let mut takes = || {
            let span = share(work.over.0, steps, step);
            step += 1;
            span
        };
        let mut drafts = Vec::new();
        if requests == 0 {
            for _ in 0..tools {
                drafts.push((tool_draft(&tool), takes()));
            }
        }
        for request in 0..requests {
            let [input, cache_read, cache_write, output] =
                tokens.map(|sum| share(sum, requests, request));
            drafts.push((
                Draft::Request {
                    input,
                    cache_read,
                    cache_write,
                    output,
                },
                takes(),
            ));
            for _ in 0..share(tools, requests, request) {
                drafts.push((tool_draft(&tool), takes()));
            }
        }
        if drafts.is_empty() {
            *pause = pause.saturating_add(work.over.0);
        }
        for (draft, takes) in drafts {
            last = Some(self.push(draft, takes, pause, "work"));
        }
        Ok(last)
    }

    /// Uses a part, `times` times, with the values of its slots.
    fn part(
        &mut self,
        entry: usize,
        part: &super::PartOf,
        pause: &mut u64,
        depth: usize,
    ) -> Result<Option<StepAt>, NotPlanned> {
        let id = self.entries[entry].id.clone();
        let name = &part.name;
        let Some(written) = self.scenario.parts.get(name) else {
            return refuse(format!(
                "the session {id} uses the part {name}, and the file has no part of that name"
            ));
        };
        if depth >= DEPTH {
            return refuse(format!(
                "the part {name} is used inside parts {DEPTH} deep: parts that use each other \
                 never end"
            ));
        }
        let times = part.times.unwrap_or(1);
        if times == 0 {
            return refuse(format!("the session {id} uses the part {name} 0 times"));
        }
        let mut with = part.with.clone();
        if let Some(n) = self.entries[entry].n {
            with.entry("n".to_owned()).or_insert(Value::from(n));
        }
        let mut used = BTreeSet::new();
        let filled = fill(written, &with, &mut used)
            .map_err(|what| NotPlanned(format!("the part {name}, used by {id}: {what}")))?;
        if let Some(unused) = part.with.keys().find(|key| !used.contains(*key)) {
            return refuse(format!(
                "the session {id} gives the part {name} the slot `{unused}`, which it does not have"
            ));
        }
        let plays: Vec<Play> = serde_json::from_value(filled).map_err(|why| {
            NotPlanned(format!(
                "the part {name}, used by {id}, does not read as plays: {why}"
            ))
        })?;
        let mut last = None;
        for _ in 0..times {
            last = self.plays(entry, &plays, pause, depth + 1)?.or(last);
        }
        Ok(last)
    }
}

/// A tool call of a `work`, whose texts are invented at its place.
fn tool_draft(tool: &str) -> Draft {
    Draft::Tool {
        name: tool.to_owned(),
        input: None,
        result: None,
        fails: false,
    }
}

/// The name of a slot, where a text is one slot and nothing else.
pub(super) fn slot(text: &str) -> Option<&str> {
    let name = text.strip_prefix("${")?.strip_suffix('}')?;
    let valid = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    valid.then_some(name)
}

/// A part with each slot taking its value.
fn fill(
    value: &Value,
    with: &BTreeMap<String, Value>,
    used: &mut BTreeSet<String>,
) -> Result<Value, String> {
    Ok(match value {
        Value::String(text) => match slot(text) {
            Some(name) => {
                let Some(given) = with.get(name) else {
                    return Err(format!("its slot `${{{name}}}` has no value"));
                };
                used.insert(name.to_owned());
                given.clone()
            }
            None if text.contains("${") => {
                return Err(format!(
                    "the text `{text}` holds a slot inside it, where a slot is a whole text"
                ));
            }
            None => value.clone(),
        },
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| fill(item, with, used))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| Ok((key.clone(), fill(item, with, used)?)))
                .collect::<Result<_, String>>()?,
        ),
        _ => value.clone(),
    })
}

/// The sessions of the file, each of a `count` expanded, in the order of the file.
fn entries(scenario: &Scenario) -> Result<Vec<Entry<'_>>, NotPlanned> {
    let mut entries: Vec<Entry<'_>> = Vec::new();
    for of in &scenario.sessions {
        let count = of.count.unwrap_or(1);
        if count == 0 {
            return refuse(format!(
                "the session {} has a count of 0, which stands for no session",
                of.id
            ));
        }
        if count > 1 && !of.id.contains("${n}") {
            return refuse(format!(
                "the session {} stands for {count} sessions, and its id has no `${{n}}` to tell \
                 them apart",
                of.id
            ));
        }
        if let Some(node) = &of.node
            && !scenario.world.nodes.contains(node)
        {
            return refuse(format!(
                "the session {} runs on the node {node}, which is none of the nodes of the world",
                of.id
            ));
        }
        for n in 1..=count {
            let id = of.id.replace("${n}", &n.to_string());
            if id.is_empty() || id.contains(['.', '#', '$', ' ', '+']) {
                return refuse(format!(
                    "the session `{id}` has an id that a `when` cannot name: an id holds no `.`, \
                     `#`, `$`, `+` or space"
                ));
            }
            if entries.iter().any(|entry| entry.id == id) {
                return refuse(format!("two sessions are named {id}"));
            }
            let start_ms = of
                .every
                .0
                .checked_mul(u64::from(n - 1))
                .and_then(|later| later.checked_add(of.starts.0))
                .ok_or_else(|| NotPlanned(format!("the session {id} starts too late")))?;
            entries.push(Entry {
                id,
                of,
                n: of.count.map(|_| n),
                start_ms,
            });
        }
    }
    Ok(entries)
}

/// Holds the world and the runs of a scenario to each other.
fn world(scenario: &Scenario) -> Result<(), NotPlanned> {
    let projects = &scenario.world.projects;
    for (at, project) in projects.iter().enumerate() {
        if projects[..at]
            .iter()
            .any(|other| other.name == project.name)
        {
            return refuse(format!("two projects are named {}", project.name));
        }
        if let Some(parent) = &project.parent
            && !projects[..at].iter().any(|other| other.name == *parent)
        {
            return refuse(format!(
                "the project {} has the parent {parent}, which no project before it is named",
                project.name
            ));
        }
        for moved in &project.moves {
            if let Some(parent) = &moved.parent
                && (*parent == project.name || !projects.iter().any(|other| other.name == *parent))
            {
                return refuse(format!(
                    "the project {} moves under {parent}, which is no other project of the world",
                    project.name
                ));
            }
        }
    }
    for (at, run) in scenario.runs.iter().enumerate() {
        if scenario.runs[..at].iter().any(|other| other.id == run.id) {
            return refuse(format!("two runs are named {}", run.id));
        }
        if !projects.iter().any(|project| project.name == run.project) {
            return refuse(format!(
                "the run {} is of the project {}, which the world does not have",
                run.id, run.project
            ));
        }
        if !["prompt", "schedule", "ticket"].contains(&run.trigger.as_str()) {
            return refuse(format!(
                "the run {} is started by `{}`, where a run is started by a `prompt`, a \
                 `schedule` or a `ticket`",
                run.id, run.trigger
            ));
        }
    }
    Ok(())
}

/// The run of an entry: its own, else its parent's, else the one run of the scenario.
fn run_of(
    scenario: &Scenario,
    entries: &[Entry<'_>],
    entry: usize,
) -> Result<Option<String>, NotPlanned> {
    let mut at = entry;
    for _ in 0..=entries.len() {
        let of = entries[at].of;
        if let Some(run) = &of.run {
            if !scenario.runs.iter().any(|known| known.id == *run) {
                return refuse(format!(
                    "the session {} is of the run {run}, which the file does not have",
                    entries[at].id
                ));
            }
            return Ok(Some(run.clone()));
        }
        let Some(parent) = &of.parent else {
            break;
        };
        let Some(parent) = entries.iter().position(|other| other.id == *parent) else {
            return refuse(format!(
                "the session {} has the parent {parent}, and no session is named {parent}",
                entries[at].id
            ));
        };
        at = parent;
    }
    if entries[at].of.parent.is_some() {
        return refuse(format!(
            "the session {} is its own parent, through the parents of its parents",
            entries[entry].id
        ));
    }
    match scenario.runs.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.id.clone())),
        _ => refuse(format!(
            "the scenario has {} runs, and neither the session {} nor a session that it works \
             for names one",
            scenario.runs.len(),
            entries[entry].id
        )),
    }
}

/// The surfaces of a session.
fn surfaces_of(entry: &Entry<'_>) -> Result<Surfaces, NotPlanned> {
    let Some(names) = &entry.of.surfaces else {
        return Ok(Surfaces(vec![
            Surface::HookHttp,
            Surface::StatusLine,
            Surface::Telemetry,
        ]));
    };
    let mut surfaces = Vec::new();
    for name in names {
        let Some(one) = surface(name) else {
            return refuse(format!(
                "the session {} has the surface `{name}`, where a surface is `hook_http`, \
                 `hook_command`, `status_line`, `stream`, `transcript` or `telemetry`",
                entry.id
            ));
        };
        if surfaces.contains(&one) {
            return refuse(format!(
                "the session {} names the surface `{name}` twice",
                entry.id
            ));
        }
        surfaces.push(one);
    }
    surfaces.sort();
    Ok(Surfaces(surfaces))
}

/// What a `when` points at, or why it points at nothing.
fn when(plays: &Plays<'_>, text: &str, of: &str) -> Result<When, NotPlanned> {
    if let Some(time) = text.strip_prefix('+') {
        return Span::parse(time)
            .map(|span| When::At(span.0))
            .ok_or_else(|| {
                NotPlanned(format!(
                    "{of}: `{text}` is no time: write `+` and a span, as `+3h12m`"
                ))
            });
    }
    let (name, nth) = match text.split_once('#') {
        Some((name, nth)) => match nth.parse::<usize>() {
            Ok(nth) if nth >= 1 => (name, Some(nth)),
            _ => {
                return refuse(format!(
                    "{of}: `{text}` names no number after `#`: the first is `#1`"
                ));
            }
        },
        None => (text, None),
    };
    let Some((session, play)) = name.split_once('.') else {
        return refuse(format!(
            "{of}: `{text}` is neither a time, as `+3h12m`, nor a step, as `developer.permission`"
        ));
    };
    let Some(entry) = plays.entry_of(session) else {
        return refuse(format!(
            "{of}: `{text}` names the session {session}, and no session is named {session}"
        ));
    };
    let found = plays
        .named
        .iter()
        .find(|((at, name), _)| *at == entry && *name == play)
        .map(|(_, steps)| steps);
    let Some(steps) = found else {
        return refuse(format!(
            "{of}: `{text}` names a play `{play}`, and the session {session} has none"
        ));
    };
    let nth = match nth {
        Some(nth) => nth,
        None if steps.len() == 1 => 1,
        None => {
            return refuse(format!(
                "{of}: the session {session} has {} plays `{play}`: name one as \
                 `{session}.{play}#1` to `#{}`",
                steps.len(),
                steps.len()
            ));
        }
    };
    match steps.get(nth - 1) {
        Some(Some(step)) => Ok(When::After(*step)),
        Some(None) => refuse(format!(
            "{of}: `{text}` names a play that gives no step, and so has no place"
        )),
        None => refuse(format!(
            "{of}: the session {session} has {} plays `{play}`, and `{text}` names number {nth}",
            steps.len()
        )),
    }
}

/// A thing that has a place.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Node {
    Step(StepAt),
    Hive(usize),
    Drive(usize),
}

/// Expands a scenario.
pub fn expand(scenario: &Scenario) -> Result<Plan, NotPlanned> {
    let start_ms = start_ms(&scenario.start)?;
    world(scenario)?;
    let entries = entries(scenario)?;
    let mut runs = Vec::new();
    let mut surfaces = Vec::new();
    for entry in 0..entries.len() {
        runs.push(run_of(scenario, &entries, entry)?);
        surfaces.push(surfaces_of(&entries[entry])?);
    }
    let mut plays = Plays {
        scenario,
        entries,
        draws: Vec::new(),
        named: BTreeMap::new(),
        steers: BTreeMap::new(),
    };
    for entry in 0..plays.entries.len() {
        plays.draws.push(Draw {
            entry,
            generation: 1,
            rotated: None,
            steps: vec![Pending {
                draft: Draft::Start,
                takes: 0,
                pause: 0,
                awaits: None,
                play: "start",
            }],
        });
        let mut pause = 0;
        let of = plays.entries[entry].of;
        plays.plays(entry, &of.plays, &mut pause, 0)?;
        if pause > 0 {
            return refuse(format!(
                "the session {} ends its plays with {} of pause that no step follows",
                plays.entries[entry].id,
                Span(pause)
            ));
        }
    }

    // Where each event of Hive and each drive stands.
    let mut anchored: BTreeMap<StepAt, Vec<Node>> = BTreeMap::new();
    let mut timed: Vec<(u64, Node)> = Vec::new();
    for (at, says) in scenario.hive.iter().enumerate() {
        let of = format!("the event {} of Hive", says.kind);
        if let Some(session) = &says.session
            && plays.entry_of(session).is_none()
        {
            return refuse(format!(
                "{of} is about the session {session}, and no session is named {session}"
            ));
        }
        if let Some(run) = &says.run
            && !scenario.runs.iter().any(|known| known.id == *run)
        {
            return refuse(format!(
                "{of} is about the run {run}, and the file has no run {run}"
            ));
        }
        if let Some(project) = says.actor.as_ref().and_then(|actor| actor.project.as_ref())
            && !scenario
                .world
                .projects
                .iter()
                .any(|known| known.name == *project)
        {
            return refuse(format!(
                "{of} names a rule of the project {project}, and the world has no project {project}"
            ));
        }
        match when(&plays, &says.when, &of)? {
            When::At(time) => timed.push((time, Node::Hive(at))),
            When::After(step) => anchored.entry(step).or_default().push(Node::Hive(at)),
        }
    }
    // The drives that steer each session, by kind, in the order of the file.
    let mut steered: BTreeMap<(usize, &'static str), Vec<usize>> = BTreeMap::new();
    for (at, drive) in scenario.drive.iter().enumerate() {
        let of = drive_named(drive);
        let does = [
            drive.run.is_some(),
            drive.api.is_some(),
            drive.steer.is_some(),
        ]
        .into_iter()
        .filter(|does| *does)
        .count();
        if does != 1 {
            return refuse(format!(
                "{of} does {does} things, where a drive does one: `run` a command line, call the \
                 `api`, or `steer` a session"
            ));
        }
        if drive.steer == Some(Awaited::Workers) {
            return refuse(format!(
                "{of} steers with `workers`, which no drive sends: the end of the workers of a \
                 session comes by itself, and a drive sends `follow_up`, `interrupt` or `stop`"
            ));
        }
        match (&drive.session, drive.steer) {
            (Some(session), steer) => {
                let Some(entry) = plays.entry_of(session) else {
                    return refuse(format!(
                        "{of} is sent to the session {session}, and no session is named {session}"
                    ));
                };
                if let Some(steer) = steer {
                    steered
                        .entry((entry, awaited_name(steer)))
                        .or_default()
                        .push(at);
                }
            }
            (None, Some(_)) => {
                return refuse(format!("{of} steers no session: name it in `session`"));
            }
            (None, None) => {}
        }
        match when(&plays, &drive.when, &of)? {
            When::At(time) => timed.push((time, Node::Drive(at))),
            When::After(step) => anchored.entry(step).or_default().push(Node::Drive(at)),
        }
    }
    for ((entry, kind), drives) in &steered {
        let waits = plays.steers.get(&(*entry, *kind)).copied().unwrap_or(0);
        if let Some(surplus) = drives.get(waits)
            && *kind != awaited_name(Awaited::Stop)
        {
            let session = &plays.entries[*entry].id;
            return refuse(format!(
                "{} sends the session {session} `{kind}`, which no wait takes: the session waits \
                 {waits} times for `{kind}`, and each follow-up and each interrupt goes to a wait",
                drive_named(&scenario.drive[*surplus])
            ));
        }
    }
    for list in anchored.values_mut() {
        // The events of Hive before the drives, each in the order of the file.
        list.sort();
    }
    let checkpoints = scenario
        .checkpoints
        .iter()
        .map(|text| when(&plays, text, &format!("the checkpoint `{text}`")))
        .collect::<Result<Vec<_>, _>>()?;
    let mut moves = Vec::new();
    for project in &scenario.world.projects {
        for moved in &project.moves {
            let of = format!("the move of the project {}", project.name);
            let at = when(&plays, &moved.when, &of)?;
            let moved = Moved {
                project: project.name.clone(),
                parent: moved.parent.clone(),
            };
            moves.push((at, moved));
        }
    }

    let needs = needs(&plays, &steered)?;
    let ordered = order(&plays, &needs, &timed, &anchored)?;
    in_time(&plays, &steered, &ordered)?;
    let steers = steers(&plays, &steered, &ordered)?;
    let made = Made {
        runs,
        surfaces,
        ordered,
        steers,
    };
    let plan = made.plan(scenario, start_ms, &plays, &checkpoints, &moves, &anchored);
    tree_holds(&scenario.world, &plan.moves)?;
    Ok(plan)
}

/// How a refusal names a drive: by its line, where it was read from a file, and its `when`.
fn drive_named(drive: &Drive) -> String {
    match drive.line {
        Some(line) => format!("line {line}: the drive at `{}`", drive.when),
        None => format!("the drive at `{}`", drive.when),
    }
}

/// Refuses the drives of one session and kind that the file writes out of the order of their
/// places: the plan pairs them with the waits of the session in the order of the file, and the
/// waits take them in the order of their places.
fn in_time(
    plays: &Plays<'_>,
    steered: &BTreeMap<(usize, &'static str), Vec<usize>>,
    ordered: &Ordered,
) -> Result<(), NotPlanned> {
    for ((entry, kind), drives) in steered {
        for pair in drives.windows(2) {
            let (above, below) = (pair[0], pair[1]);
            let (above_at, above_ms) = ordered.places[&Node::Drive(above)];
            let (below_at, below_ms) = ordered.places[&Node::Drive(below)];
            if below_at < above_at {
                return refuse(format!(
                    "{} sends the session {} `{kind}` at +{}, before the drive above it, which \
                     sends `{kind}` at +{}: write the drives of a session and kind in the order \
                     of their times, the order in which its waits take them",
                    drive_named(&plays.scenario.drive[below]),
                    plays.entries[*entry].id,
                    Span(below_ms),
                    Span(above_ms)
                ));
            }
        }
    }
    Ok(())
}

/// Where the steer of each drive goes: a follow-up and an interrupt to the wait that the plan
/// pairs with it, a stop to its wait where the generation of that wait started at the place of
/// the stop, and any other stop to the session that it ends.
fn steers(
    plays: &Plays<'_>,
    steered: &BTreeMap<(usize, &'static str), Vec<usize>>,
    ordered: &Ordered,
) -> Result<Vec<Option<Steered>>, NotPlanned> {
    let place = |step: StepAt| ordered.places[&Node::Step(step)].0;
    let mut waits: BTreeMap<(usize, &'static str), Vec<StepAt>> = BTreeMap::new();
    for (script, draw) in plays.draws.iter().enumerate() {
        for (index, step) in draw.steps.iter().enumerate() {
            if let Some(Awaits::Steer(awaited, _)) = step.awaits {
                let key = (draw.entry, awaited_name(awaited));
                waits.entry(key).or_default().push((script, index));
            }
        }
    }
    let mut steers = vec![None; plays.scenario.drive.len()];
    for ((entry, kind), drives) in steered {
        let taking = waits.get(&(*entry, *kind)).map_or(&[][..], Vec::as_slice);
        for (k, drive) in drives.iter().enumerate() {
            let at = ordered.places[&Node::Drive(*drive)].0;
            steers[*drive] = Some(match taking.get(k) {
                Some(&(script, step))
                    if *kind != awaited_name(Awaited::Stop) || place((script, 0)) < at =>
                {
                    Steered::Wait { script, step }
                }
                _ => stopped(plays, *entry, *drive, at, &place)?,
            });
        }
    }
    Ok(steers)
}

/// Where a stop that no wait takes goes: the generation of its session that runs at its place, or
/// where none runs the next one to start, or nowhere after the session ended.
fn stopped(
    plays: &Plays<'_>,
    entry: usize,
    drive: usize,
    at: u64,
    place: &dyn Fn(StepAt) -> u64,
) -> Result<Steered, NotPlanned> {
    for (script, draw) in plays.draws.iter().enumerate() {
        if draw.entry != entry || place((script, draw.steps.len() - 1)) < at {
            continue;
        }
        if place((script, 0)) > at {
            return Ok(Steered::Ends { script });
        }
        let next = (0..draw.steps.len()).find(|index| place((script, *index)) > at);
        if next.is_some_and(|index| draw.steps[index].draft == Draft::Await(Awaited::Stop)) {
            return refuse(format!(
                "{} stops the session {} on its way to a wait for a stop that an earlier drive \
                 sends: the session keeps a stop for the wait that comes next, so send a stop that \
                 ends a session where it goes on to no such wait",
                drive_named(&plays.scenario.drive[drive]),
                plays.entries[entry].id
            ));
        }
        return Ok(Steered::Ends { script });
    }
    Ok(Steered::Unheard)
}

/// Holds the project tree to being a tree after each move, in the order of the places.
fn tree_holds(world: &World, moves: &[(Place, Moved)]) -> Result<(), NotPlanned> {
    let mut parents: BTreeMap<&str, Option<&str>> = world
        .projects
        .iter()
        .map(|project| (project.name.as_str(), project.parent.as_deref()))
        .collect();
    for (_, moved) in moves {
        parents.insert(moved.project.as_str(), moved.parent.as_deref());
        let mut up = moved.parent.as_deref();
        for _ in 0..=parents.len() {
            let Some(parent) = up else {
                break;
            };
            if parent == moved.project {
                return refuse(format!(
                    "the project {} moves under {}, which lies under it",
                    moved.project,
                    moved.parent.as_deref().unwrap_or_default()
                ));
            }
            up = parents.get(parent).copied().flatten();
        }
    }
    Ok(())
}

/// What has to have its place before each step.
struct Needs {
    /// What comes before a step in its session: the step before it in its script, the end of the
    /// generation before it, and the step that spawns it. A pause runs from the end of the latest.
    before: BTreeMap<Node, Vec<Node>>,
    /// What a wait waits for: the drive that it takes, or the last step of each of its workers.
    awaited: BTreeMap<Node, Vec<Node>>,
}

/// For each step, what has to have its place before it: what comes before it in its session, and
/// for a wait what it waits for. What a decision waits for, the answer to its ask, is found as the
/// order places the answers ([`order`]).
fn needs(
    plays: &Plays<'_>,
    steered: &BTreeMap<(usize, &'static str), Vec<usize>>,
) -> Result<Needs, NotPlanned> {
    let last_of = |entry: usize| {
        let script = plays
            .draws
            .iter()
            .rposition(|draw| draw.entry == entry)
            .expect("every session of the file has a script");
        Node::Step((script, plays.draws[script].steps.len() - 1))
    };
    let mut needs: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    let mut awaits: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    let mut spawned: BTreeMap<usize, StepAt> = BTreeMap::new();
    for (script, draw) in plays.draws.iter().enumerate() {
        let id = &plays.entries[draw.entry].id;
        for (index, step) in draw.steps.iter().enumerate() {
            let mut before = Vec::new();
            if index > 0 {
                before.push(Node::Step((script, index - 1)));
            } else if draw.generation > 1 {
                before.push(Node::Step((
                    script - 1,
                    plays.draws[script - 1].steps.len() - 1,
                )));
            }
            if let Draft::Spawn(worker) = step.draft
                && spawned.insert(worker, (script, index)).is_some()
            {
                return refuse(format!(
                    "the session {id} spawns {} a second time",
                    plays.entries[worker].id
                ));
            }
            let mut comes = Vec::new();
            match step.awaits {
                Some(Awaits::Workers) => {
                    let workers: Vec<usize> = (0..plays.entries.len())
                        .filter(|other| {
                            plays.entries[*other].of.parent.as_deref() == Some(id.as_str())
                        })
                        .collect();
                    if workers.is_empty() {
                        return refuse(format!(
                            "the session {id} waits for its workers, and no session names it as \
                             its parent"
                        ));
                    }
                    comes.extend(workers.into_iter().map(last_of));
                }
                Some(Awaits::Steer(awaited, k)) => {
                    let drives = steered
                        .get(&(draw.entry, awaited_name(awaited)))
                        .map_or(&[][..], Vec::as_slice);
                    let Some(drive) = drives.get(k) else {
                        let name = awaited_name(awaited);
                        return refuse(if drives.is_empty() {
                            format!("the session {id} waits for a `{name}` that no drive sends")
                        } else {
                            format!(
                                "the session {id} waits {} times for a `{name}`, and the drives \
                                 send it {} times",
                                k + 1,
                                drives.len()
                            )
                        });
                    };
                    comes.push(Node::Drive(*drive));
                }
                Some(Awaits::Answer) | None => {}
            }
            needs.insert(Node::Step((script, index)), before);
            if !comes.is_empty() {
                awaits.insert(Node::Step((script, index)), comes);
            }
        }
    }
    for (worker, spawn) in spawned {
        let first = plays
            .draws
            .iter()
            .position(|draw| draw.entry == worker)
            .expect("every session of the file has a script");
        needs
            .entry(Node::Step((first, 0)))
            .or_default()
            .push(Node::Step(spawn));
    }
    Ok(Needs {
        before: needs,
        awaited: awaits,
    })
}

/// The name of what a session waits for, as the file writes it.
fn awaited_name(awaited: Awaited) -> &'static str {
    match awaited {
        Awaited::FollowUp => "follow_up",
        Awaited::Interrupt => "interrupt",
        Awaited::Workers => "workers",
        Awaited::Stop => "stop",
        Awaited::Answer => "answer",
    }
}

/// The things of a plan in their one order.
struct Ordered {
    /// Each thing in its order, with its time: the place of the `i`-th is `i + 1`.
    order: Vec<(Node, u64)>,
    /// The place and the time of each thing.
    places: BTreeMap<Node, (u64, u64)>,
}

/// The key of a thing in the one order: its time, then at one time the events of Hive and the
/// drives that stand at that time before the steps, then the order of the file.
fn key(node: Node, time: u64) -> (u64, u8, usize, usize) {
    match node {
        Node::Hive(at) => (time, 0, 0, at),
        Node::Drive(at) => (time, 0, 1, at),
        Node::Step((script, index)) => (time, 1, script, index),
    }
}

/// The thing whose key this is.
fn node_of((_, class, a, b): (u64, u8, usize, usize)) -> Node {
    match (class, a) {
        (0, 0) => Node::Hive(b),
        (0, _) => Node::Drive(b),
        _ => Node::Step((a, b)),
    }
}

/// Orders everything by its key, each thing after what it needs, the events and the drives that
/// name a step right after that step, and each decision after the answer that reaches its ask.
fn order(
    plays: &Plays<'_>,
    needs: &Needs,
    timed: &[(u64, Node)],
    anchored: &BTreeMap<StepAt, Vec<Node>>,
) -> Result<Ordered, NotPlanned> {
    let mut waiting: BTreeMap<Node, usize> = BTreeMap::new();
    let mut needed_by: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for (node, before) in &needs.before {
        let Node::Step((script, index)) = *node else {
            unreachable!("only a step needs anything");
        };
        let awaited = needs.awaited.get(node).map_or(&[][..], Vec::as_slice);
        // A decision waits for the answer to its ask as well, which is found as it is placed.
        let answer = usize::from(plays.draws[script].steps[index].awaits == Some(Awaits::Answer));
        waiting.insert(*node, before.len() + awaited.len() + answer);
        for need in before.iter().chain(awaited) {
            needed_by.entry(*need).or_default().push(*node);
        }
    }
    let mut ready = BinaryHeap::new();
    for (time, node) in timed {
        ready.push(Reverse(key(*node, *time)));
    }
    // When each placed thing ended: a step after what it takes, an event or a drive at its time.
    let mut ends: BTreeMap<Node, u64> = BTreeMap::new();
    // The time of the answer that each decision took.
    let mut answers: BTreeMap<Node, u64> = BTreeMap::new();
    let time_of = |node: Node,
                   ends: &BTreeMap<Node, u64>,
                   answers: &BTreeMap<Node, u64>|
     -> Result<u64, NotPlanned> {
        let Node::Step((script, index)) = node else {
            unreachable!("only a step waits to be ready");
        };
        let draw = &plays.draws[script];
        let entry = &plays.entries[draw.entry];
        // The first step of a session is at its start, and every other step after all that comes
        // before it, with its pause after the latest: so a pause after a wait runs from the end
        // of the wait. A wait and a decision are then at the later of that and what came.
        let first = index == 0 && draw.generation == 1;
        let mut time = if first { entry.start_ms } else { 0 };
        for need in &needs.before[&node] {
            let end = ends[need];
            if first && end > entry.start_ms {
                let Node::Step((spawner, _)) = need else {
                    unreachable!("a first step needs only the step that spawns it");
                };
                return refuse(format!(
                    "the session {} starts at +{}, before {} spawns it at +{}",
                    entry.id,
                    Span(entry.start_ms),
                    plays.entries[plays.draws[*spawner].entry].id,
                    Span(end)
                ));
            }
            time = time.max(end);
        }
        let mut time = time.saturating_add(draw.steps[index].pause);
        for need in needs.awaited.get(&node).into_iter().flatten() {
            time = time.max(ends[need]);
        }
        Ok(answers.get(&node).map_or(time, |answer| time.max(*answer)))
    };
    for (node, count) in &waiting {
        if *count == 0 {
            ready.push(Reverse(key(*node, time_of(*node, &ends, &answers)?)));
        }
    }
    let mut order: Vec<(Node, u64)> = Vec::new();
    let mut places: BTreeMap<Node, (u64, u64)> = BTreeMap::new();
    let mut inbox = Inbox::default();
    while let Some(Reverse(next)) = ready.pop() {
        let node = node_of(next);
        let time = next.0;
        let mut done = vec![node];
        match node {
            Node::Step(step) => {
                let takes = plays.draws[step.0].steps[step.1].takes;
                ends.insert(node, time.saturating_add(takes));
                for other in anchored.get(&step).into_iter().flatten() {
                    ends.insert(*other, time);
                    done.push(*other);
                }
            }
            Node::Hive(_) | Node::Drive(_) => {
                ends.insert(node, time);
            }
        }
        for thing in done {
            order.push((thing, time));
            places.insert(thing, (order.len() as u64, time));
            let mut freed = needed_by.get(&thing).cloned().unwrap_or_default();
            match thing {
                Node::Step(step) => {
                    let draw = &plays.draws[step.0];
                    if matches!(
                        draw.steps[step.1].draft,
                        Draft::Permission { .. } | Draft::Question(_)
                    ) {
                        inbox
                            .asks
                            .entry(draw.entry)
                            .or_default()
                            .push((step, false));
                    }
                }
                Node::Hive(at) => {
                    if let Some(decision) = inbox.hive_says(plays, at)? {
                        answers.insert(decision, time);
                        freed.push(decision);
                    }
                }
                Node::Drive(_) => {}
            }
            for dependent in freed {
                let count = waiting
                    .get_mut(&dependent)
                    .expect("a thing that needs another waits for it");
                *count -= 1;
                if *count == 0 {
                    let at = time_of(dependent, &ends, &answers)?;
                    ready.push(Reverse(key(dependent, at)));
                }
            }
        }
    }
    let unplaced: Vec<&Node> = waiting
        .keys()
        .filter(|node| !places.contains_key(*node))
        .collect();
    let undecided = unplaced.iter().find(|node| {
        matches!(node, Node::Step((script, index))
            if plays.draws[*script].steps[*index].awaits == Some(Awaits::Answer)
                && !answers.contains_key(**node))
    });
    if let Some(Node::Step((script, index))) = undecided.or(unplaced.first()).copied() {
        let draw = &plays.draws[*script];
        let session = &plays.entries[draw.entry].id;
        if undecided.is_some()
            && let Some(Draft::Permission { input, .. }) =
                index.checked_sub(1).map(|ask| &draw.steps[ask].draft)
        {
            return refuse(format!(
                "the session {session} decides its permission for `{input}` at the person's \
                 answer, and no event `needs_you.answered` of Hive about {session} answers an \
                 item about that ask: write a `needs_you.raised` and a `needs_you.answered` \
                 about {session} after it"
            ));
        }
        return refuse(format!(
            "the plan has no place for the play `{}` of the session {session}: what it waits for \
             waits for it in turn",
            draw.steps[*index].play
        ));
    }
    Ok(Ordered { order, places })
}

/// The asks of the sessions and the items of the inbox about them, as the order places them, so
/// that an answer reaches the ask that the bench answers: an item that Hive raises about a session
/// with no data of the file is about the latest ask of the session that has no item yet, and an
/// answer about a session answers its latest item that has no answer.
#[derive(Default)]
struct Inbox {
    /// The asks of each session, each with whether an item is about it, in the order of places.
    asks: BTreeMap<usize, Vec<(StepAt, bool)>>,
    /// The items of each session, each with the ask that it is about and whether it is answered.
    items: BTreeMap<usize, Vec<(Option<StepAt>, bool)>>,
}

impl Inbox {
    /// An event of Hive at its place, and the decision that it lets go on, where it answers an
    /// item about a permission that is decided. An answer that reaches a permission that decides
    /// nothing is refused.
    fn hive_says(&mut self, plays: &Plays<'_>, at: usize) -> Result<Option<Node>, NotPlanned> {
        let says = &plays.scenario.hive[at];
        let Some(entry) = says
            .session
            .as_deref()
            .and_then(|name| plays.entry_of(name))
        else {
            return Ok(None);
        };
        match says.kind.as_str() {
            "needs_you.raised" => {
                let ask = says
                    .data
                    .is_null()
                    .then(|| self.asks.get_mut(&entry))
                    .flatten()
                    .and_then(|asks| asks.iter_mut().rev().find(|(_, itemed)| !*itemed))
                    .map(|(ask, itemed)| {
                        *itemed = true;
                        *ask
                    });
                self.items.entry(entry).or_default().push((ask, false));
                Ok(None)
            }
            "needs_you.answered" => {
                let Some((ask, answered)) = self
                    .items
                    .get_mut(&entry)
                    .and_then(|items| items.iter_mut().rev().find(|(_, answered)| !*answered))
                else {
                    return Ok(None);
                };
                *answered = true;
                let Some((script, index)) = *ask else {
                    return Ok(None);
                };
                let steps = &plays.draws[script].steps;
                let Draft::Permission { input, .. } = &steps[index].draft else {
                    // A question: nothing of the session follows its answer.
                    return Ok(None);
                };
                // The answer frees the step that waits for it, the one that `waiting` counts the
                // answer for: the decision of the ask.
                match steps.get(index + 1) {
                    Some(next) if next.awaits == Some(Awaits::Answer) => {
                        Ok(Some(Node::Step((script, index + 1))))
                    }
                    _ => refuse(format!(
                        "the event needs_you.answered of Hive at `{}` answers the permission of \
                         the session {} for `{input}`, which decides nothing: a harness decides \
                         each permission that it asked for, so give it `decided: allow` or \
                         `decided: deny`",
                        says.when, plays.entries[entry].id
                    )),
                }
            }
            _ => Ok(None),
        }
    }
}

/// What the plan is made of once everything has its place.
struct Made {
    runs: Vec<Option<String>>,
    surfaces: Vec<Surfaces>,
    ordered: Ordered,
    /// Where the steer of each drive goes, in the order of the file.
    steers: Vec<Option<Steered>>,
}

impl Made {
    /// Where a checkpoint or a move stands: after the last place at or before its time, or after
    /// its step and the events that Hive writes at that step.
    fn place_of(&self, point: When, anchored: &BTreeMap<StepAt, Vec<Node>>) -> Place {
        let places = &self.ordered.places;
        match point {
            When::At(time) => Place {
                turn_of: self
                    .ordered
                    .order
                    .iter()
                    .rposition(|(_, at)| *at <= time)
                    .map_or(0, |at| at as u64 + 1),
                at_ms: time,
            },
            When::After(step) => {
                let (turn_of, at_ms) = places[&Node::Step(step)];
                let events = anchored
                    .get(&step)
                    .into_iter()
                    .flatten()
                    .filter(|node| matches!(node, Node::Hive(_)))
                    .map(|node| places[node].0);
                Place {
                    turn_of: events.fold(turn_of, u64::max),
                    at_ms,
                }
            }
        }
    }

    fn plan(
        self,
        scenario: &Scenario,
        start_ms: i64,
        plays: &Plays<'_>,
        checkpoints: &[When],
        moves: &[(When, Moved)],
        anchored: &BTreeMap<StepAt, Vec<Node>>,
    ) -> Plan {
        let places = &self.ordered.places;
        let mut scripts = Vec::new();
        let mut sessions = Vec::new();
        let mut held = BTreeSet::new();
        for (script, draw) in plays.draws.iter().enumerate() {
            let entry = &plays.entries[draw.entry];
            let session = if draw.generation == 1 {
                entry.id.clone()
            } else {
                format!("{}.g{}", entry.id, draw.generation)
            };
            let mut calls = 0;
            let mut call_id = || {
                calls += 1;
                format!("{session}.t{calls}")
            };
            // The id, the tool and the input of the last permission asked: its decision and its
            // call are under its id.
            let mut asked = (String::new(), String::new(), String::new());
            let steps = draw
                .steps
                .iter()
                .enumerate()
                .map(|(index, pending)| {
                    let (turn_of, at_ms) = places[&Node::Step((script, index))];
                    if let Draft::Prompt { held: true, .. } = pending.draft {
                        held.insert(turn_of);
                    }
                    let step = match &pending.draft {
                        Draft::Start => Step::Start { resumed_from: None },
                        Draft::Prompt { text, nobody, .. } => Step::Prompt {
                            text: text.clone(),
                            nobody: *nobody,
                        },
                        Draft::Spawn(worker) => Step::Spawn {
                            session: plays.entries[*worker].id.clone(),
                            role: None,
                        },
                        Draft::Request {
                            input,
                            cache_read,
                            cache_write,
                            output,
                        } => Step::Request(Usage {
                            input: *input,
                            cache_read: *cache_read,
                            cache_write: *cache_write,
                            output: *output,
                            takes_ms: pending.takes,
                            model: None,
                        }),
                        Draft::Tool {
                            name,
                            input,
                            result,
                            fails,
                        } => {
                            let text = result.clone().unwrap_or_else(|| invented(turn_of, 3));
                            Step::Tool {
                                id: call_id(),
                                name: name.clone(),
                                input: input.clone().unwrap_or_else(|| invented(turn_of, 2)),
                                takes_ms: pending.takes,
                                ends: if *fails {
                                    ToolEnd::Failure { text }
                                } else {
                                    ToolEnd::Result { text }
                                },
                            }
                        }
                        Draft::Permission { tool, input } => {
                            asked = (call_id(), tool.clone(), input.clone());
                            Step::Permission {
                                id: asked.0.clone(),
                                tool: tool.clone(),
                                input: input.clone(),
                            }
                        }
                        Draft::Decided(verdict) => Step::Decided {
                            id: asked.0.clone(),
                            tool: asked.1.clone(),
                            verdict: *verdict,
                        },
                        Draft::Call { result } => Step::Tool {
                            id: asked.0.clone(),
                            name: asked.1.clone(),
                            input: asked.2.clone(),
                            takes_ms: pending.takes,
                            ends: ToolEnd::Result {
                                text: result.clone().unwrap_or_else(|| invented(turn_of, 3)),
                            },
                        },
                        Draft::Question(text) => Step::Question {
                            id: call_id(),
                            text: text.clone(),
                        },
                        Draft::Limit {
                            window,
                            used_percent,
                            resets_in,
                        } => Step::Limit {
                            window: window.clone(),
                            used_percent: *used_percent,
                            resets_at_ms: at_ms.saturating_add(*resets_in),
                        },
                        Draft::Compact => Step::Compact,
                        Draft::Status => Step::Status,
                        Draft::Await(awaited) => Step::Await(*awaited),
                        Draft::Stop => Step::Stop,
                        Draft::End => Step::End { exit: 0 },
                    };
                    Timed {
                        at_ms,
                        turn_of,
                        step,
                    }
                })
                .collect();
            scripts.push(Script {
                script: SCRIPT,
                harness: entry
                    .of
                    .harness
                    .clone()
                    .unwrap_or_else(|| HARNESS.to_owned()),
                version: entry.of.version.clone(),
                session: session.clone(),
                parent: entry.of.parent.clone(),
                model: entry.of.model.clone().unwrap_or_else(|| MODEL.to_owned()),
                workspace: entry.id.clone(),
                start_ms,
                steps,
            });
            sessions.push(Planned {
                entry: entry.id.clone(),
                generation: draw.generation,
                run: self.runs[draw.entry].clone(),
                surfaces: self.surfaces[draw.entry].clone(),
                node: entry.of.node.clone(),
                rotated: draw.rotated.clone(),
            });
        }
        let mut hive = Vec::new();
        let mut drives = Vec::new();
        let mut steers = Vec::new();
        for (node, _) in &self.ordered.order {
            let (turn_of, at_ms) = places[node];
            let place = Place { turn_of, at_ms };
            match node {
                Node::Hive(at) => hive.push((place, scenario.hive[*at].clone())),
                Node::Drive(at) => {
                    drives.push((place, scenario.drive[*at].clone()));
                    steers.push(self.steers[*at]);
                }
                Node::Step(_) => {}
            }
        }
        let last = self.ordered.order.len() as u64;
        let last_ms = self.ordered.order.last().map_or(0, |(_, time)| *time);
        let mut points = vec![
            Place {
                turn_of: 0,
                at_ms: 0,
            },
            Place {
                turn_of: last,
                at_ms: last_ms,
            },
        ];
        for point in checkpoints {
            points.push(self.place_of(*point, anchored));
        }
        let mut moved: Vec<(Place, Moved)> = moves
            .iter()
            .map(|(point, what)| (self.place_of(*point, anchored), what.clone()))
            .collect();
        // In the order of the places, and at one place in the order of the file.
        moved.sort_by_key(|(place, _)| *place);
        points.extend(moved.iter().map(|(place, _)| *place));
        points.sort();
        points.dedup_by(|later, earlier| {
            let same = later.turn_of == earlier.turn_of;
            if same {
                earlier.at_ms = earlier.at_ms.max(later.at_ms);
            }
            same
        });
        Plan {
            start_ms,
            seed: scenario.seed,
            scripts,
            sessions,
            world: scenario.world.clone(),
            runs: scenario.runs.clone(),
            hive,
            drives,
            steers,
            checkpoints: points,
            moves: moved,
            last,
            held,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use proptest::prelude::*;

    use super::*;
    use crate::scenario::read::{read, read_file, scenarios};
    use crate::scenario::{ClockOf, Expect, ToolOf, UsageOf, WorkOf};

    const HEAD: &str = "scenario: 1\nname: a test\nclock: simulated\nstart: 2030-01-07T08:00:00Z\n";

    fn scenario(text: &str) -> Scenario {
        read(Path::new("test.yaml"), text).unwrap_or_else(|why| panic!("{why}"))
    }

    fn planned(text: &str) -> Plan {
        expand(&scenario(text)).unwrap_or_else(|why| panic!("{why}"))
    }

    fn refused(text: &str) -> String {
        match expand(&scenario(text)) {
            Ok(plan) => panic!("the scenario expands: {plan:?}"),
            Err(NotPlanned(what)) => what,
        }
    }

    fn script<'p>(plan: &'p Plan, session: &str) -> &'p Script {
        plan.scripts
            .iter()
            .find(|script| script.session == session)
            .unwrap_or_else(|| panic!("the plan has a script {session}"))
    }

    fn steps(script: &Script) -> Vec<&Step> {
        script.steps.iter().map(|timed| &timed.step).collect()
    }

    /// Every thing of a plan with its place and time, in the order of the places, named as a test
    /// reads it.
    fn places(plan: &Plan) -> Vec<(u64, u64, String)> {
        let mut all = Vec::new();
        for script in &plan.scripts {
            for timed in &script.steps {
                let step = serde_json::to_value(&timed.step).expect("a step is written as JSON");
                let name = step
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| step.as_object().and_then(|map| map.keys().next().cloned()))
                    .expect("a step has a name");
                all.push((
                    timed.turn_of,
                    timed.at_ms,
                    format!("{} {name}", script.session),
                ));
            }
        }
        for (place, says) in &plan.hive {
            all.push((place.turn_of, place.at_ms, format!("hive {}", says.kind)));
        }
        for (place, drive) in &plan.drives {
            let what = drive
                .run
                .clone()
                .or(drive.api.clone())
                .unwrap_or_else(|| "steer".to_owned());
            all.push((place.turn_of, place.at_ms, format!("drive {what}")));
        }
        all.sort();
        all
    }

    #[test]
    fn the_sketch_of_the_testing_page_reads() {
        let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/testing.md");
        let page = std::fs::read_to_string(&page).expect("the testing page reads");
        let sketch = page
            .split_once("\n### A scenario\n")
            .and_then(|(_, after)| after.split_once("```yaml\n"))
            .and_then(|(_, block)| block.split_once("```"))
            .map(|(block, _)| block)
            .expect("the testing page holds a sketch in YAML under its heading `A scenario`");
        let scenario = read(Path::new("docs/testing.md"), sketch)
            .unwrap_or_else(|why| panic!("the sketch of the testing page reads: {why}\n{sketch}"));
        let plan = expand(&scenario).unwrap_or_else(|why| panic!("the sketch expands: {why}"));
        assert_eq!(
            steps(script(&plan, "coordinator")),
            [
                &Step::Start { resumed_from: None },
                &Step::Prompt {
                    text: "Deliver the ticket.".to_owned(),
                    nobody: false
                },
                &Step::Spawn {
                    session: "developer".to_owned(),
                    role: None
                },
                &Step::Request(Usage {
                    input: 1200,
                    cache_read: 48000,
                    cache_write: 0,
                    output: 900,
                    takes_ms: 0,
                    model: None
                }),
                &Step::Await(Awaited::Workers),
                &Step::Stop,
            ]
        );
        assert_eq!(
            steps(script(&plan, "developer"))[3..6],
            [
                &Step::Permission {
                    id: "developer.t2".to_owned(),
                    tool: "Bash".to_owned(),
                    input: "git push".to_owned(),
                },
                &Step::Decided {
                    id: "developer.t2".to_owned(),
                    tool: "Bash".to_owned(),
                    verdict: Decision::Allow,
                },
                &Step::Tool {
                    id: "developer.t2".to_owned(),
                    name: "Bash".to_owned(),
                    input: "git push".to_owned(),
                    takes_ms: 0,
                    ends: ToolEnd::Result {
                        text: invented(script(&plan, "developer").steps[5].turn_of, 3)
                    },
                },
            ],
            "the harness decides at the answer, and the call that it allows runs under the id of the ask"
        );
        let names: Vec<String> = places(&plan).into_iter().map(|(_, _, name)| name).collect();
        assert_eq!(
            names[names.len() - 9..],
            [
                "developer permission",
                "hive needs_you.raised",
                "hive needs_you.answered",
                "drive hive answer 1 yes",
                "developer decided",
                "developer tool",
                "developer stop",
                "coordinator await",
                "coordinator stop"
            ],
            "the person answers after the ask, the harness decides at the answer, and the coordinator stops after its worker"
        );
        assert_eq!(
            (
                scenario.expect.events.as_deref(),
                scenario.expect.tree.as_deref()
            ),
            (None, None),
            "the sketch names no golden log of its own and no tree"
        );
        // A play of the sketch gives the end that it expects, and the log of a decided permission.
        let log = crate::runner::bench::play(&plan)
            .unwrap_or_else(|why| panic!("the sketch plays on the bench: {why}"));
        assert_eq!(
            (
                scenario.expect.inbox.as_deref(),
                crate::runner::bench::inbox(&log).len()
            ),
            (Some("empty"), 0),
            "the sketch expects an empty inbox at the end, and its play leaves one"
        );
        let kinds: Vec<String> = log
            .texts
            .iter()
            .map(|text| {
                let event: Value = serde_json::from_str(text)
                    .unwrap_or_else(|error| panic!("{text} is no event of JSON: {error}"));
                event["kind"].as_str().unwrap_or_default().to_owned()
            })
            .filter(|kind| kind.starts_with("permission.") || kind.starts_with("needs_you."))
            .collect();
        assert_eq!(
            kinds,
            [
                "permission.requested",
                "needs_you.raised",
                "needs_you.answered",
                "permission.decided"
            ],
            "the log of the sketch reads requested, raised, answered, decided"
        );
        // Each source of a call writes the one event of its key: the calls by the harness's ids.
        let mut calls: Vec<String> = log
            .texts
            .iter()
            .filter_map(|text| serde_json::from_str::<Value>(text).ok())
            .filter(|event| event["kind"] == "tool.called")
            .map(|event| {
                event["data"]["harness_id"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        calls.dedup();
        assert_eq!(
            calls,
            ["developer.t1", "developer.t2"],
            "the tests run, and the call that the person allowed runs under the id of its ask"
        );
    }

    #[test]
    fn the_permission_scenario_has_its_places() {
        let scenario = read_file("permission.yaml").unwrap_or_else(|why| panic!("{why}"));
        let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
        let s = 1000;
        let expected = [
            (1, 0, "hive run.started"),
            (2, 0, "coordinator start"),
            (3, 0, "coordinator prompt"),
            (4, 0, "coordinator spawn"),
            (5, 0, "coordinator request"),
            (6, 5 * s, "developer start"),
            (7, 5 * s, "developer prompt"),
            (8, 5 * s, "developer tool"),
            (9, 45 * s, "developer permission"),
            (10, 45 * s, "hive needs_you.raised"),
            (11, 60 * s, "hive needs_you.answered"),
            (12, 60 * s, "drive hive answer 1 yes"),
            (13, 60 * s, "developer decided"),
            (14, 60 * s, "developer tool"),
            (15, 75 * s, "developer stop"),
            (16, 75 * s, "coordinator await"),
            (17, 75 * s, "coordinator stop"),
        ]
        .map(|(place, at, name)| (place, at, name.to_owned()));
        assert_eq!(
            places(&plan),
            expected,
            "the harness decides at the person's answer and the call runs then, and the wait for the workers comes after the last step of the developer"
        );
        assert_eq!(plan.last, 17);
        assert_eq!(
            plan.checkpoints,
            [(0, 0), (10, 45 * s), (17, 75 * s)].map(|(turn_of, at_ms)| Place { turn_of, at_ms }),
            "the checkpoint at the ask stands after the event that Hive writes at it"
        );
        assert_eq!(
            plan.sessions[1],
            Planned {
                entry: "developer".to_owned(),
                generation: 1,
                run: Some("export".to_owned()),
                surfaces: Surfaces(vec![
                    Surface::HookHttp,
                    Surface::StatusLine,
                    Surface::Telemetry
                ]),
                node: None,
                rotated: None,
            }
        );
        let developer = script(&plan, "developer");
        assert_eq!(
            (
                developer.parent.as_deref(),
                developer.harness.as_str(),
                developer.model.as_str()
            ),
            (Some("coordinator"), HARNESS, MODEL)
        );
        assert_eq!(
            steps(developer)[2..6],
            [
                &Step::Tool {
                    id: "developer.t1".to_owned(),
                    name: "Bash".to_owned(),
                    input: "cargo test".to_owned(),
                    takes_ms: 40_000,
                    ends: ToolEnd::Result {
                        text: invented(8, 3)
                    },
                },
                &Step::Permission {
                    id: "developer.t2".to_owned(),
                    tool: "Bash".to_owned(),
                    input: "git push".to_owned(),
                },
                &Step::Decided {
                    id: "developer.t2".to_owned(),
                    tool: "Bash".to_owned(),
                    verdict: Decision::Allow,
                },
                &Step::Tool {
                    id: "developer.t2".to_owned(),
                    name: "Bash".to_owned(),
                    input: "git push".to_owned(),
                    takes_ms: 5_000,
                    ends: ToolEnd::Result {
                        text: invented(14, 3)
                    },
                },
            ],
            "an ask counts with the tool calls, a call without a result gives invented words, and \
             the call that the decision allows runs under the id of the ask"
        );
        assert_eq!(plan.start_ms, 1_894_003_200_000, "2030-01-07T08:00:00Z");
    }

    #[test]
    fn a_move_stands_where_a_checkpoint_with_its_time_would() {
        let world = "world:\n  projects:\n    - name: a\n    - name: b\n    - name: c\n      parent: a\n      moves:\n        - when: \"+10m\"\n          parent: b\n        - when: one.stop\n";
        let sessions = "sessions:\n  - id: one\n    plays:\n      - usage: { input: 1, takes: 20m }\n      - stop\n";
        let plan = planned(&format!("{HEAD}{world}{sessions}"));
        let minute = 60_000;
        let moved = |parent: Option<&str>| Moved {
            project: "c".to_owned(),
            parent: parent.map(str::to_owned),
        };
        assert_eq!(
            plan.moves,
            [
                (
                    Place {
                        turn_of: 2,
                        at_ms: 10 * minute
                    },
                    moved(Some("b"))
                ),
                (
                    Place {
                        turn_of: 3,
                        at_ms: 20 * minute
                    },
                    moved(None)
                ),
            ],
            "a move at a time stands after the last place at or before it, and one at a step after the step"
        );
        assert_eq!(
            plan.checkpoints,
            [(0, 0), (2, 10 * minute), (3, 20 * minute)]
                .map(|(turn_of, at_ms)| Place { turn_of, at_ms }),
            "a checkpoint stands at each move"
        );
    }

    #[test]
    fn a_move_keeps_the_projects_a_tree() {
        let world = |moves: &str| {
            format!(
                "{HEAD}world:\n  projects:\n    - name: a\n    - name: b\n      parent: a\n      moves:\n{moves}sessions:\n  - id: one\n    plays:\n      - stop\n"
            )
        };
        let nowhere = refused(&world(
            "        - when: \"+0s\"\n          parent: nowhere\n",
        ));
        assert!(
            nowhere.contains("moves under nowhere, which is no other project"),
            "{nowhere}"
        );
        let itself = refused(&world("        - when: \"+0s\"\n          parent: b\n"));
        assert!(
            itself.contains("moves under b, which is no other project"),
            "{itself}"
        );
        let under = format!(
            "{HEAD}world:\n  projects:\n    - name: a\n      moves:\n        - when: \"+0s\"\n          parent: b\n    - name: b\n      parent: a\nsessions:\n  - id: one\n    plays:\n      - stop\n"
        );
        let cycle = refused(&under);
        assert!(
            cycle.contains("moves under b, which lies under it"),
            "{cycle}"
        );
    }

    #[test]
    fn a_part_takes_each_slot_with_its_type() {
        let parts = "parts:\n  step:\n    - prompt: \"${what}\"\n    - work: { requests: \"${requests}\", usage: { input: \"${input}\" }, over: \"${over}\" }\n    - limit: { window: five_hour, used_percent: \"${used}\", resets_in: 1h }\n";
        let using = |with: &str| {
            format!(
                "{HEAD}{parts}sessions:\n  - id: one\n    plays:\n      - part: {{ name: step, times: 2, with: {{ {with} }} }}\n"
            )
        };
        let plan = planned(&using(
            "what: a text, requests: 2, input: 5, over: 10s, used: 40",
        ));
        let one = script(&plan, "one");
        let request = |input| {
            Step::Request(Usage {
                input,
                cache_read: 0,
                cache_write: 0,
                output: 0,
                takes_ms: 5000,
                model: None,
            })
        };
        let prompt = Step::Prompt {
            text: "a text".to_owned(),
            nobody: false,
        };
        let limit = |at: u64| Step::Limit {
            window: "five_hour".to_owned(),
            used_percent: 40,
            resets_at_ms: at + 3_600_000,
        };
        assert_eq!(
            steps(one),
            [
                &Step::Start { resumed_from: None },
                &prompt,
                &request(3),
                &request(2),
                &limit(10_000),
                &prompt,
                &request(3),
                &request(2),
                &limit(20_000),
            ]
        );
        for (with, what) in [
            (
                "what: a text, requests: 2, input: 5, used: 40",
                "its slot `${over}` has no value",
            ),
            (
                "what: a text, requests: 2, input: 5, over: 10s, used: 40, colour: red",
                "the slot `colour`, which it does not have",
            ),
            (
                "what: a text, requests: many, input: 5, over: 10s, used: 40",
                "does not read as plays",
            ),
            (
                "what: 7, requests: 2, input: 5, over: 10s, used: 40",
                "does not read as plays",
            ),
        ] {
            let refusal = refused(&using(with));
            assert!(refusal.contains(what), "{with}: {refusal}");
        }
        let inside = refused(
            &using("what: a text, requests: 2, input: 5, over: 10s, used: 40")
                .replace("\"${what}\"", "\"say ${what}\""),
        );
        assert!(inside.contains("a slot is a whole text"), "{inside}");
    }

    #[test]
    fn a_count_stands_for_that_many_sessions() {
        let text = format!(
            "{HEAD}parts:\n  each:\n    - usage: {{ input: \"${{n}}\" }}\nsessions:\n  - id: coordinator\n    plays:\n      - stop\n  - id: \"w-${{n}}\"\n    parent: coordinator\n    count: 3\n    starts: 5m\n    every: 10m\n    plays:\n      - part: {{ name: each }}\n      - stop\n"
        );
        let plan = planned(&text);
        let ids: Vec<&str> = plan
            .scripts
            .iter()
            .map(|script| script.session.as_str())
            .collect();
        assert_eq!(ids, ["coordinator", "w-1", "w-2", "w-3"]);
        for n in 1..=3u64 {
            let worker = script(&plan, &format!("w-{n}"));
            assert_eq!(worker.steps[0].at_ms, (5 + 10 * (n - 1)) * 60_000);
            assert_eq!(worker.parent.as_deref(), Some("coordinator"));
            assert_eq!(
                worker.steps[1].step,
                Step::Request(Usage {
                    input: n,
                    cache_read: 0,
                    cache_write: 0,
                    output: 0,
                    takes_ms: 0,
                    model: None
                }),
                "`${{n}}` of a part takes the number of the session in its count"
            );
        }
        let none = refused(&text.replace("count: 3", "count: 0"));
        assert!(none.contains("count of 0"), "{none}");
        let alike = refused(&text.replace("\"w-${n}\"", "w"));
        assert!(alike.contains("no `${n}`"), "{alike}");
    }

    #[test]
    fn a_rotation_ends_a_generation_and_starts_the_next() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - usage: {{ input: 1, takes: 1m }}\n      - rotate: {{ why: context, from: handoff }}\n      - usage: {{ input: 2, takes: 1m }}\n      - rotate: {{ why: cache, from: pack }}\n      - stop\nhive:\n  - when: one.rotate#2\n    kind: session.launched\n    session: one\n"
        );
        let plan = planned(&text);
        let ids: Vec<&str> = plan
            .scripts
            .iter()
            .map(|script| script.session.as_str())
            .collect();
        assert_eq!(ids, ["one", "one.g2", "one.g3"]);
        let generations: Vec<(u32, Option<&str>)> = plan
            .sessions
            .iter()
            .map(|planned| {
                (
                    planned.generation,
                    planned.rotated.as_ref().map(|rotated| rotated.why.as_str()),
                )
            })
            .collect();
        assert_eq!(
            generations,
            [(1, None), (2, Some("context")), (3, Some("cache"))]
        );
        for (session, end) in [("one", true), ("one.g2", true), ("one.g3", false)] {
            let script = script(&plan, session);
            assert_eq!(script.steps[0].step, Step::Start { resumed_from: None });
            assert_eq!(
                script.steps.last().map(|timed| &timed.step) == Some(&Step::End { exit: 0 }),
                end,
                "{session}"
            );
        }
        let names: Vec<String> = places(&plan)
            .into_iter()
            .map(|(_, at, name)| format!("{at} {name}"))
            .collect();
        assert_eq!(
            names,
            [
                "0 one start",
                "0 one request",
                "60000 one end",
                "60000 one.g2 start",
                "60000 one.g2 request",
                "120000 one.g2 end",
                "120000 hive session.launched",
                "120000 one.g3 start",
                "120000 one.g3 stop",
            ]
        );
        let why = refused(&text.replace("why: cache", "why: boredom"));
        assert!(why.contains("rotates for `boredom`"), "{why}");
    }

    #[test]
    fn a_checkpoint_stands_after_its_time_or_after_its_step_and_its_events() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - usage: {{ input: 1, takes: 1m }}\n      - rotate: {{ why: context, from: handoff }}\n      - usage: {{ input: 2, takes: 1m }}\n      - stop\nhive:\n  - when: one.rotate\n    kind: session.launched\n    session: one\ndrive:\n  - when: one.rotate\n    run: hive status\ncheckpoints:\n  - \"+30s\"\n  - \"+1m\"\n  - one.rotate\n  - \"+10m\"\n"
        );
        let plan = planned(&text);
        let names: Vec<String> = places(&plan)
            .into_iter()
            .map(|(place, at, name)| format!("{place} {at} {name}"))
            .collect();
        assert_eq!(
            names,
            [
                "1 0 one start",
                "2 0 one request",
                "3 60000 one end",
                "4 60000 hive session.launched",
                "5 60000 drive hive status",
                "6 60000 one.g2 start",
                "7 60000 one.g2 request",
                "8 120000 one.g2 stop",
            ]
        );
        assert_eq!(
            plan.checkpoints,
            [(0, 0), (2, 30_000), (4, 60_000), (7, 60_000), (8, 600_000)]
                .map(|(turn_of, at_ms)| Place { turn_of, at_ms }),
            "a time stands after the last place at or before it, a step after its events of Hive \
             and before its drives, and of two checkpoints at one place the later time stays"
        );
    }

    #[test]
    fn a_wait_goes_on_after_what_it_waits_for() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - wait: follow_up\n      - prompt: again\n  - id: two\n    starts: 10m\n    plays:\n      - stop\ndrive:\n  - when: \"+1h\"\n    steer: follow_up\n    session: one\n    text: again\n"
        );
        let plan = planned(&text);
        let names: Vec<String> = places(&plan)
            .into_iter()
            .map(|(_, at, name)| format!("{at} {name}"))
            .collect();
        assert_eq!(
            names,
            [
                "0 one start",
                "600000 two start",
                "600000 two stop",
                "3600000 drive steer",
                "3600000 one await",
                "3600000 one prompt",
            ],
            "the wait has the place and the time of the drive that it takes"
        );
        let unsent = refused(&text.replace(
            "    steer: follow_up\n    session: one\n    text: again\n",
            "    run: hive status\n",
        ));
        assert!(
            unsent.contains("waits for a `follow_up` that no drive sends"),
            "{unsent}"
        );
        let surplus = refused(&text.replace("steer: follow_up", "steer: interrupt"));
        assert!(
            surplus.contains(
                "line 15: the drive at `+1h` sends the session one `interrupt`, which no wait takes"
            ),
            "{surplus}"
        );
        let workers = refused(&text.replace("steer: follow_up", "steer: workers"));
        assert!(
            workers.contains("steers with `workers`, which no drive sends"),
            "{workers}"
        );
        let alone = refused(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - wait: workers\n      - stop\n"
        ));
        assert!(
            alone.contains("no session names it as its parent"),
            "{alone}"
        );
        let circle = refused(&format!(
            "{HEAD}sessions:\n  - id: coordinator\n    plays:\n      - wait: workers\n      - stop\n  - id: worker\n    parent: coordinator\n    plays:\n      - wait: follow_up\n      - stop\ndrive:\n  - when: coordinator.stop\n    steer: follow_up\n    session: worker\n"
        ));
        assert!(circle.contains("waits for it in turn"), "{circle}");
        let early = refused(&format!(
            "{HEAD}sessions:\n  - id: coordinator\n    plays:\n      - pause: 1m\n      - spawn: worker\n  - id: worker\n    parent: coordinator\n    plays:\n      - stop\n"
        ));
        assert!(
            early.contains("starts at +0s, before coordinator spawns it at +1m"),
            "{early}"
        );
    }

    #[test]
    fn a_pause_moves_the_next_step_and_needs_one() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - pause: 2m\n      - prompt: go\n      - wait: follow_up\n      - pause: 1m\n      - prompt: again\ndrive:\n  - when: \"+1h\"\n    steer: follow_up\n    session: one\n"
        );
        let plan = planned(&text);
        let times: Vec<u64> = script(&plan, "one")
            .steps
            .iter()
            .map(|timed| timed.at_ms)
            .collect();
        assert_eq!(
            times,
            [0, 120_000, 3_600_000, 3_660_000],
            "a pause runs from the end of the step before it, a wait is at the time of the drive \
             that it takes, and a pause after a wait runs from the end of the wait"
        );
        let trailing = refused(&text.replace("      - prompt: again\n", ""));
        assert!(
            trailing
                .contains("the session one ends its plays with 1m of pause that no step follows"),
            "{trailing}"
        );
    }

    /// A prompt that nobody typed is put in as a prompt of its script that says so, and a prompt
    /// that the person typed as one that does not. One that its hook holds begins no turn: only a
    /// pause, a prompt, a wait, a rotation or the end may follow it.
    #[test]
    fn a_prompt_that_nobody_typed_is_put_and_one_held_begins_no_turn() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\n      - pause: 6m\n      - put: {{ text: Warm the cache., answer: held }}\n      - pause: 1m\n      - put: {{ text: Go on. }}\n      - tool: {{ name: Bash, input: ls }}\n      - stop\n      - end\n"
        );
        let plan = planned(&text);
        let prompts: Vec<(&str, bool)> = steps(script(&plan, "one"))
            .into_iter()
            .filter_map(|step| match step {
                Step::Prompt { text, nobody } => Some((text.as_str(), *nobody)),
                _ => None,
            })
            .collect();
        assert_eq!(
            prompts,
            [
                ("Begin.", false),
                ("Warm the cache.", true),
                ("Go on.", true)
            ]
        );
        for after in [
            "      - tool: { name: Bash, input: pwd }\n",
            "      - stop\n",
            "      - usage: { input: 1 }\n",
        ] {
            let refusal = refused(&text.replace(
                "      - pause: 1m\n",
                &format!("      - pause: 1m\n{after}"),
            ));
            assert!(
                refusal.contains("after a prompt that its hook holds, which begins no turn"),
                "{refusal}"
            );
        }
        let waits = format!(
            "{}drive:\n  - when: \"+10m\"\n    steer: stop\n    session: one\n",
            text.replace(
                "      - pause: 1m\n",
                "      - pause: 1m\n      - wait: stop\n"
            )
        );
        planned(&waits);
        let unknown = scenario_refused(&text.replace("answer: held", "answer: refused"));
        assert!(unknown.contains("refused"), "{unknown}");
    }

    /// The refusal of the reader of a scenario.
    fn scenario_refused(text: &str) -> String {
        match read(Path::new("test.yaml"), text) {
            Ok(scenario) => panic!("the scenario reads: {scenario:?}"),
            Err(why) => why.to_string(),
        }
    }

    /// The index of the script of a session, by its id, in a plan.
    fn index_of(plan: &Plan, session: &str) -> usize {
        plan.scripts
            .iter()
            .position(|script| script.session == session)
            .unwrap_or_else(|| panic!("the plan has a script {session}"))
    }

    /// The first wait of a session for a follow-up takes the first follow-up to it in the order of
    /// the places, across the generations of its agent, and the plan says so: each wait has the
    /// place and the time of the later of its drive and the step before it, so a follow-up sent
    /// while the first generation still runs waits for the wait of the second. Drives of one
    /// session and kind that the file writes out of the order of their times are refused with the
    /// line of the drive.
    #[test]
    fn a_wait_takes_the_drive_that_the_plan_pairs_with_it() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Go.\n      - wait: follow_up\n      - usage: {{ input: 10, takes: 1m }}\n      - rotate: {{ why: context, from: handoff }}\n      - prompt: Go on.\n      - wait: follow_up\n      - stop\ndrive:\n  - when: \"+30s\"\n    steer: follow_up\n    session: one\n    text: First.\n  - when: \"+1m\"\n    steer: follow_up\n    session: one\n    text: Second.\n"
        );
        let plan = planned(&text);
        let (first, second) = (index_of(&plan, "one"), index_of(&plan, "one.g2"));
        assert_eq!(
            plan.steers,
            [
                Some(Steered::Wait {
                    script: first,
                    step: 2
                }),
                Some(Steered::Wait {
                    script: second,
                    step: 2
                }),
            ],
            "each follow-up goes to the wait of its count, the second to the second generation"
        );
        let wait_of = |script: usize| &plan.scripts[script].steps[2];
        let drives: Vec<Place> = plan.drives.iter().map(|(place, _)| *place).collect();
        assert_eq!(
            (wait_of(first).turn_of, wait_of(first).at_ms),
            (drives[0].turn_of + 1, 30_000),
            "the first wait comes right after its follow-up, at its time"
        );
        let start = &plan.scripts[second].steps[0];
        assert!(
            drives[1].turn_of < start.turn_of
                && wait_of(second).turn_of > start.turn_of
                && wait_of(second).at_ms == 90_000,
            "the second follow-up comes at the place {} before the second generation starts at {}, and its wait at {} once the generation runs, at +1m30s: {:?}",
            drives[1].turn_of,
            start.turn_of,
            wait_of(second).turn_of,
            wait_of(second)
        );
        let swapped = text
            .replace("\"+30s\"", "\"+later\"")
            .replace("\"+1m\"", "\"+30s\"")
            .replace("\"+later\"", "\"+1m\"");
        assert!(
            swapped.lines().nth(19) == Some("  - when: \"+30s\""),
            "the second drive is on line 20:\n{swapped}"
        );
        let refusal = refused(&swapped);
        assert!(
            refusal.contains(
                "line 20: the drive at `+30s` sends the session one `follow_up` at +30s, before \
                 the drive above it, which sends `follow_up` at +1m"
            ),
            "{refusal}"
        );
    }

    /// A stop that a wait takes goes to it where the generation of the wait started before the
    /// stop. Any other stop ends the generation that runs at its place, or where none runs the
    /// next one to start, and no later generation of the session starts; a stop after the end of
    /// its session reaches nothing. A stop that would end a session on its way to a wait for a
    /// stop that an earlier drive sends is refused, since the session keeps a stop for that wait.
    #[test]
    fn a_stop_goes_to_a_wait_of_a_generation_that_runs_or_ends_its_session() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Go.\n      - usage: {{ input: 10, takes: 2m }}\n      - rotate: {{ why: context, from: handoff }}\n      - prompt: Go on.\n      - wait: stop\n      - end\n  - id: two\n    starts: 10m\n    plays:\n      - stop\n  - id: three\n    plays:\n      - stop\ndrive:\n  - when: \"+1m\"\n    steer: stop\n    session: one\n  - when: \"+5m\"\n    steer: stop\n    session: two\n  - when: \"+5m\"\n    steer: stop\n    session: three\n"
        );
        let plan = planned(&text);
        let (one, two) = (index_of(&plan, "one"), index_of(&plan, "two"));
        assert_eq!(
            plan.steers,
            [
                Some(Steered::Ends { script: one }),
                Some(Steered::Ends { script: two }),
                Some(Steered::Unheard),
            ],
            "the stop at +1m ends the first generation of one, whose second generation has not started; two is ended before its start; three ended before +5m"
        );
        assert_eq!(
            plan.ended_with(one).collect::<Vec<_>>(),
            [one, index_of(&plan, "one.g2")],
            "a stop that ends one ends its later generation with it"
        );
        let late = planned(&text.replace("\"+1m\"", "\"+3m\""));
        let wait = index_of(&late, "one.g2");
        assert_eq!(
            late.steers[0],
            Some(Steered::Wait {
                script: wait,
                step: 2
            }),
            "a stop that comes once the second generation runs goes to its wait"
        );
        assert_eq!(
            late.scripts[wait].steps[2].at_ms, 180_000,
            "the wait for the stop is at the time of the stop"
        );
        let kept = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Go.\n      - usage: {{ input: 10, takes: 5m }}\n      - wait: stop\n      - end\ndrive:\n  - when: \"+1m\"\n    steer: stop\n    session: one\n  - when: \"+2m\"\n    steer: stop\n    session: one\n"
        );
        assert!(
            kept.lines().nth(15) == Some("  - when: \"+2m\""),
            "the second drive is on line 16:\n{kept}"
        );
        let refusal = refused(&kept);
        assert!(
            refusal.contains(
                "line 16: the drive at `+2m` stops the session one on its way to a wait for a \
                 stop that an earlier drive sends"
            ),
            "{refusal}"
        );
    }

    /// A permission that is decided has its decision at the answer that reaches its ask, the
    /// steps after it after the decision, and where it is allowed the call, under the id of the
    /// ask. A decision that no answer reaches, an answer that reaches a permission that decides
    /// nothing, and a call of a permission that is not allowed are refused.
    #[test]
    fn a_permission_is_decided_at_the_answer_that_reaches_its_ask() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Go.\n      - permission: {{ tool: Bash, input: rm -rf build, decided: deny }}\n      - permission: {{ tool: Bash, input: git push, decided: allow, takes: 10s, result: pushed }}\n      - stop\nhive:\n  - when: one.permission#1\n    kind: needs_you.raised\n    session: one\n  - when: \"+1m\"\n    kind: needs_you.answered\n    session: one\n  - when: one.permission#2\n    kind: needs_you.raised\n    session: one\n  - when: \"+3m\"\n    kind: needs_you.answered\n    session: one\n"
        );
        let plan = planned(&text);
        let one = script(&plan, "one");
        let ask = |id: &str, input: &str| Step::Permission {
            id: id.to_owned(),
            tool: "Bash".to_owned(),
            input: input.to_owned(),
        };
        let decided = |id: &str, verdict: Decision| Step::Decided {
            id: id.to_owned(),
            tool: "Bash".to_owned(),
            verdict,
        };
        assert_eq!(
            one.steps
                .iter()
                .map(|timed| (timed.at_ms, timed.step.clone()))
                .collect::<Vec<_>>()[2..],
            [
                (0, ask("one.t1", "rm -rf build")),
                (60_000, decided("one.t1", Decision::Deny)),
                (60_000, ask("one.t2", "git push")),
                (180_000, decided("one.t2", Decision::Allow)),
                (
                    180_000,
                    Step::Tool {
                        id: "one.t2".to_owned(),
                        name: "Bash".to_owned(),
                        input: "git push".to_owned(),
                        takes_ms: 10_000,
                        ends: ToolEnd::Result {
                            text: "pushed".to_owned()
                        },
                    }
                ),
                (190_000, Step::Stop),
            ],
            "each decision is at the answer to its own ask, a denied call never runs, and an \
             allowed one runs then"
        );
        let unanswered = refused(&text.replace(
            "  - when: \"+3m\"\n    kind: needs_you.answered\n    session: one\n",
            "",
        ));
        assert!(
            unanswered.contains(
                "the session one decides its permission for `git push` at the person's answer, \
                 and no event `needs_you.answered` of Hive about one answers an item about that ask"
            ),
            "{unanswered}"
        );
        // Without decisions both asks come at once, each with its item, and the first answer
        // answers the latest item, as the bench answers it.
        let undecided = refused(
            &text
                .replace(", decided: deny", "")
                .replace(", decided: allow, takes: 10s, result: pushed", ""),
        );
        assert!(
            undecided.contains(
                "the event needs_you.answered of Hive at `+1m` answers the permission of the \
                 session one for `git push`, which decides nothing"
            ),
            "{undecided}"
        );
        let denied_call = refused(&text.replace("decided: allow", "decided: deny"));
        assert!(
            denied_call.contains(
                "the session one gives the call of its permission for `git push` a `takes` or a \
                 `result`, and a call runs only where its permission is `decided: allow`"
            ),
            "{denied_call}"
        );
    }

    #[test]
    fn a_tree_names_the_file_of_what_hive_tree_prints() {
        let text = format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - stop\nexpect:\n  tree: one.tree\n"
        );
        assert_eq!(
            scenario(&text).expect.tree.as_deref(),
            Some("one.tree"),
            "the scenario keeps the name of the file of the tree"
        );
        let plan = planned(&text);
        assert_eq!(
            plan.scripts.len(),
            1,
            "a scenario that names the file of its tree expands as one that names none"
        );
    }

    #[test]
    fn a_session_keeps_its_node_through_its_generations_and_names_one_of_the_world() {
        let text = format!(
            "{HEAD}world:\n  nodes: [w1]\nsessions:\n  - id: one\n    node: w1\n    plays:\n      - prompt: \"Go.\"\n      - rotate: {{ why: context, from: handoff }}\n      - prompt: \"Go on.\"\n      - stop\n"
        );
        let plan = planned(&text);
        let nodes: Vec<(u32, Option<&str>)> = plan
            .sessions
            .iter()
            .map(|planned| (planned.generation, planned.node.as_deref()))
            .collect();
        assert_eq!(nodes, [(1, Some("w1")), (2, Some("w1"))]);
        let refusal = refused(&text.replace("node: w1", "node: w9"));
        assert!(
            refusal.contains(
                "the session one runs on the node w9, which is none of the nodes of the world"
            ),
            "{refusal}"
        );
    }

    #[test]
    fn a_name_that_no_session_has_is_refused() {
        let base = format!(
            "{HEAD}sessions:\n  - id: coordinator\n    plays:\n      - spawn: worker\n      - stop\n  - id: worker\n    parent: coordinator\n    plays:\n      - tool: {{ name: Bash, input: ls }}\n      - tool: {{ name: Bash, input: ls }}\n      - stop\n"
        );
        planned(&base);
        for (change, what) in [
            (
                ("spawn: worker", "spawn: stranger"),
                "no session is named stranger",
            ),
            (
                ("parent: coordinator", "parent: chief"),
                "no session is named chief",
            ),
            (
                ("spawn: worker", "spawn: coordinator"),
                "spawns coordinator, whose parent is none",
            ),
        ] {
            let refusal = refused(&base.replace(change.0, change.1));
            assert!(refusal.contains(what), "{change:?}: {refusal}");
        }
        for (added, what) in [
            (
                "hive:\n  - when: stranger.stop\n    kind: run.ended\n",
                "names the session stranger, and no session is named stranger",
            ),
            (
                "hive:\n  - when: \"+0s\"\n    kind: needs_you.raised\n    session: stranger\n",
                "is about the session stranger, and no session is named stranger",
            ),
            (
                "drive:\n  - when: worker.question\n    run: hive answer 1 yes\n",
                "names a play `question`, and the session worker has none",
            ),
            (
                "drive:\n  - when: worker.tool\n    run: hive answer 1 yes\n",
                "has 2 plays `tool`: name one as `worker.tool#1` to `#2`",
            ),
            (
                "drive:\n  - when: worker.tool#3\n    run: hive answer 1 yes\n",
                "has 2 plays `tool`, and `worker.tool#3` names number 3",
            ),
            (
                "drive:\n  - when: \"+1m\"\n    steer: stop\n    session: stranger\n",
                "is sent to the session stranger, and no session is named stranger",
            ),
            (
                "checkpoints:\n  - stranger.stop\n",
                "the checkpoint `stranger.stop`: `stranger.stop` names the session stranger",
            ),
        ] {
            let refusal = refused(&format!("{base}{added}"));
            assert!(refusal.contains(what), "{added}: {refusal}");
        }
    }

    #[test]
    fn every_scenario_file_of_the_kit_reads_and_expands() {
        let mut names: Vec<String> = std::fs::read_dir(scenarios())
            .expect("the folder of the scenarios reads")
            .map(|entry| {
                entry
                    .expect("an entry of the folder")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.ends_with(".yaml"))
            .collect();
        names.sort();
        assert!(
            names.iter().any(|name| name == "permission.yaml"),
            "the kit holds the scenario permission.yaml: {names:?}"
        );
        for name in names {
            let scenario = read_file(&name).unwrap_or_else(|why| panic!("{why}"));
            let plan = expand(&scenario).unwrap_or_else(|why| panic!("{name}: {why}"));
            assert!(plan.last > 0, "{name} plans no step");
        }
    }

    /// A scenario of one session with these plays.
    fn one_session(plays: Vec<Play>) -> Scenario {
        Scenario {
            scenario: 1,
            name: "a test".to_owned(),
            clock: ClockOf::Simulated,
            seed: 0,
            start: "2030-01-07T08:00:00Z".to_owned(),
            world: World::default(),
            runs: Vec::new(),
            parts: BTreeMap::new(),
            sessions: vec![session("one", 0, plays)],
            hive: Vec::new(),
            drive: Vec::new(),
            checkpoints: Vec::new(),
            expect: Expect::default(),
        }
    }

    fn session(id: &str, starts: u64, plays: Vec<Play>) -> SessionOf {
        SessionOf {
            id: id.to_owned(),
            parent: None,
            run: None,
            harness: None,
            version: None,
            model: None,
            node: None,
            starts: Span(starts),
            count: None,
            every: Span(0),
            surfaces: None,
            plays,
        }
    }

    /// A play that a property test draws: one that waits for nothing.
    fn simple_play() -> BoxedStrategy<Play> {
        let takes = prop::sample::select(vec![0u64, 1000, 5000]);
        prop_oneof![
            Just(Play::Prompt("go".to_owned())),
            takes.clone().prop_map(|takes| Play::Usage(UsageOf {
                input: 1,
                takes: Span(takes),
                ..UsageOf::default()
            })),
            takes.clone().prop_map(|takes| Play::Tool(ToolOf {
                name: "Bash".to_owned(),
                input: "ls".to_owned(),
                takes: Span(takes),
                result: None,
                fails: false,
            })),
            takes.prop_map(|takes| Play::Pause(Span(takes))),
            Just(Play::Status),
            Just(Play::Compact),
            Just(Play::Stop),
        ]
        .boxed()
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn work_spreads_to_its_sums_exactly(
            requests in 0u32..20,
            tools in 0u32..30,
            sums in prop::array::uniform4(0u64..1_000_000_000),
            over in 0u64..100_000_000,
        ) {
            let sums = if requests == 0 { [0; 4] } else { sums };
            let work = WorkOf {
                requests,
                tools,
                usage: UsageOf {
                    input: sums[0],
                    cache_read: sums[1],
                    cache_write: sums[2],
                    output: sums[3],
                    takes: Span(0),
                },
                over: Span(over),
                tool: None,
            };
            let plan = expand(&one_session(vec![Play::Work(work), Play::Stop]))
                .unwrap_or_else(|why| panic!("{why}"));
            let steps = &plan.scripts[0].steps;
            let work = &steps[1..steps.len() - 1];
            let mut asked = Vec::new();
            let mut calls = 0;
            let mut takes = Vec::new();
            for timed in work {
                match &timed.step {
                    Step::Request(usage) => {
                        asked.push([usage.input, usage.cache_read, usage.cache_write, usage.output]);
                        takes.push(usage.takes_ms);
                    }
                    Step::Tool { takes_ms, .. } => {
                        calls += 1;
                        takes.push(*takes_ms);
                    }
                    other => panic!("a work makes requests and calls, not {other:?}"),
                }
            }
            prop_assert_eq!(asked.len(), requests as usize);
            prop_assert_eq!(calls, tools);
            for class in 0..4 {
                let shares: Vec<u64> = asked.iter().map(|tokens| tokens[class]).collect();
                prop_assert_eq!(shares.iter().sum::<u64>(), sums[class]);
                prop_assert!(shares.windows(2).all(|pair| pair[0] >= pair[1] && pair[0] - pair[1] <= 1));
            }
            if !work.is_empty() {
                prop_assert_eq!(takes.iter().sum::<u64>(), over);
                prop_assert!(takes.windows(2).all(|pair| pair[0] >= pair[1] && pair[0] - pair[1] <= 1));
            }
            prop_assert_eq!(steps[steps.len() - 1].at_ms, over, "the step after a work starts where it ended");
        }

        #[test]
        fn the_places_of_a_plan_have_no_gap_and_follow_time_then_file_order(
            sessions in prop::collection::vec(
                (0u64..4, prop::collection::vec(simple_play(), 0..6)),
                1..4,
            ),
            hive in prop::collection::vec(0u64..4, 0..3),
            drives in prop::collection::vec(0u64..4, 0..3),
        ) {
            let mut scenario = one_session(Vec::new());
            scenario.sessions = sessions
                .into_iter()
                .enumerate()
                .map(|(at, (starts, mut plays))| {
                    // A pause that no step follows is refused, so each session ends with a step.
                    plays.push(Play::Status);
                    session(&format!("s{at}"), starts * 5000, plays)
                })
                .collect();
            scenario.hive = hive
                .into_iter()
                .enumerate()
                .map(|(n, at)| HiveSays {
                    when: format!("+{}", Span(at * 5000)),
                    kind: format!("note.n{n}"),
                    session: None,
                    run: None,
                    data: Value::Null,
                    actor: None,
                    version: None,
                })
                .collect();
            scenario.drive = drives
                .into_iter()
                .enumerate()
                .map(|(n, at)| Drive {
                    when: format!("+{}", Span(at * 5000)),
                    run: Some(format!("hive status {n}")),
                    api: None,
                    body: None,
                    steer: None,
                    session: None,
                    text: None,
                    line: None,
                })
                .collect();
            let plan = expand(&scenario).unwrap_or_else(|why| panic!("{why}"));
            // Each thing with its place and its key: its time, a time's events and drives before
            // its steps, then the order of the file and of the steps.
            let mut all: Vec<(u64, (u64, u8, usize, usize))> = Vec::new();
            for (at, script) in plan.scripts.iter().enumerate() {
                for (index, timed) in script.steps.iter().enumerate() {
                    all.push((timed.turn_of, (timed.at_ms, 1, at, index)));
                }
            }
            // Each event and each drive tells its place in the file by its text, and stands at the
            // time that the file gives it.
            for (place, says) in &plan.hive {
                let at = scenario.hive.iter().position(|other| other.kind == says.kind);
                prop_assert_eq!(format!("+{}", Span(place.at_ms)), says.when.clone());
                all.push((place.turn_of, (place.at_ms, 0, 0, at.expect("an event of the file"))));
            }
            for (place, drive) in &plan.drives {
                let at = scenario.drive.iter().position(|other| other.run == drive.run);
                prop_assert_eq!(format!("+{}", Span(place.at_ms)), drive.when.clone());
                all.push((place.turn_of, (place.at_ms, 0, 1, at.expect("a drive of the file"))));
            }
            all.sort();
            let numbers: Vec<u64> = all.iter().map(|(place, _)| *place).collect();
            prop_assert_eq!(numbers, (1..=plan.last).collect::<Vec<_>>());
            prop_assert!(all.windows(2).all(|pair| pair[0].1 < pair[1].1), "{all:?}");
            prop_assert_eq!(plan.checkpoints.first().map(|place| place.turn_of), Some(0));
            prop_assert_eq!(plan.checkpoints.last().map(|place| place.turn_of), Some(plan.last));
        }
    }
}
