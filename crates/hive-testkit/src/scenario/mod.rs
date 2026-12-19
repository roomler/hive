//! The scenario: a file that says what the sessions of a test play, what Hive writes itself, what
//! drives Hive from outside, and what the end is held to.
//!
//! A scenario is a YAML file under `crates/hive-testkit/scenarios/`, or among the fixtures of the
//! crate whose test plays it where its log needs what the kit cannot name, such as the adapter of a
//! harness. It is read into [`Scenario`] by [`read::read`]. [`expand::expand`] turns it into a
//! [`expand::Plan`]: one script for each session, and one order of every step of the scenario.
//! Everything after the plan is the same on every system, since a plan holds no clock, no random
//! value and no order that a system decides.
//!
//! # Its version
//!
//! The first key of a file is `scenario: 1` or `scenario: 2`. A reader reads every version that a
//! build ever read, and a file is never written again for a change of the format. A later version
//! that only adds keys reads into the same types, and a file of an earlier version that writes one
//! of those keys is refused with its line: version 2 adds `actor` and `version` to an entry of
//! `hive:` (below). A later version that changes what a key says has a type of its own and one
//! function that brings the earlier one up to it. A file without the key, or of a later version
//! than the build knows, is refused with the versions that it reads.
//!
//! # How many sessions stay short
//!
//! - **`parts`** names a list of plays once, with slots written `"${name}"`, and the play `part`
//!   uses it, as often as `times` says, with a value for each slot.
//! - **`count`** on a session makes one entry stand for that many sessions. Each has the id of
//!   the entry with the slot `${n}` filled from 1 on, and starts `every` after the one before.
//! - **`work`** is one play that stands for many requests and tool calls: their counts, the sum
//!   of their tokens and the span that they take. It spreads them evenly, by whole division with
//!   the rest on the first ones, so that the sums of the scenario are the sums of its log.
//! - **`rotate`** ends the session and goes on in the next generation of the same agent.
//!
//! # What Hive writes
//!
//! A scenario states each event that Hive writes, in `hive:`, by its kind, its place, and what it
//! is about: a `session` or a `run`. Whoever plays it composes the rest from the plan, so that a
//! file says nothing twice:
//!
//! - **The envelope.** A made id, the time of the place, the home node, the source `hive`, and the
//!   tree of the session or of the run that the entry names, as deep as the kind goes. A session
//!   is named by its id in the file, and stands for its latest generation that Hive knows. The
//!   actor is the one that the entry names in `actor`, from version 2: a rule, by its name and
//!   the project of the world that declares it, or none for a rule of the installation's own, such
//!   as a detector of the analyser that records a finding. Where the entry names none, the actor
//!   is none where the kind may have none. Where the kind needs one, it is the schedule of the
//!   run's own name for `schedule.fired` and for the start of a run that a schedule started, and
//!   the person otherwise.
//! - **The data**, for the three kinds whose facts the plan holds, where the entry gives none:
//!
//! | Kind | Its data |
//! |---|---|
//! | `run.started` | the project, the name, the trigger and the shape of the run in `runs:`, its ticket, and the person as its owner |
//! | `needs_you.raised` | an item about the last ask of the session that has no item yet: a `permission` about the event of its request, or a `question`, with an invented question and two invented options, none recommended |
//! | `needs_you.answered` | the first option of the last item that is not answered, of the session, else of the run, else of the scenario |
//!
//! Every other kind gives its `data`, as the version of its kind that the entry names in
//! `version` writes it, from version 2 of the format, and as version 1 of its kind where it names
//! none. The event is read as the reader of the core reads a stored one, so data of an earlier
//! version of a kind is brought up and written as the latest. A text that is one slot
//! stands for an id of the play: `${run}`, `${agent}`, `${session}` and `${workspace}` of what the
//! entry names, `${ask}` the request of the last permission of its session, `${item}` the last
//! item raised that is not answered, `${person}` and `${node}`, and by a name of the file
//! `${run:<id>}`, `${agent:<session>}`, `${session:<session>}`, `${project:<name>}`,
//! `${account:<name>}` and `${node:<name>}`. Two slots stand for what no name of the file gives:
//! `${made:<name>}` for an id that the play makes the first time the name is used and gives again
//! for each later use, such as the id of a task that a later entry updates, and `${body}` for an
//! invented body, a new one at each use. Where the kind keys its id by an occurrence or by the
//! event that a report is about, the id is derived as the kind says.
//!
//! What Hive does around a session needs no entry, but around a session that the person started
//! by hand (below). A session of a run that no `spawn` starts is a session that Hive launched:
//! Hive writes `agent.started` for its first generation and `session.launched` for each
//! generation, at the place of its start, and for a rotation `session.ended` as `rotated`, with
//! `session.launched` of the next generation, at the place of the end. The actor of a launch and
//! of a rotation is the agent of the parent session. A session without a parent is launched by
//! nobody, as the run itself launches it, and rotated by the person. A session that a `spawn`
//! starts is the harness's own worker, and Hive writes nothing around it. A stop that a drive
//! sends and that no wait of its session takes ends the session at once, through Hive: Hive
//! writes `session.ended` as `stopped`, by the person, and no later generation of it starts
//! ([`expand::Steered`]).
//!
//! This keeps a file short. The data of these three kinds is mostly ids that the play makes (the
//! project, the owner, the item, the request that it is about) and bodies that a test does not
//! read, so data written in the file would be a slot for each, saying again what `runs:` and the
//! sessions say once.
//!
//! A session of no run is one that the person started by hand. Hive writes the run and its root
//! agent around it, as the ingest of the daemon does: `run.started` and `agent.started`, from the
//! source `hive`, at the time of the session's start and before it, in the tree that the adapter
//! derives for the session. Whoever plays the file composes neither, so the file states both
//! under `hive:`, each about the `session`, with the data that the ingest gives them: the run of
//! the shape `one_agent` and the trigger `person`, with the person as its owner, and the agent
//! `coordinator` in a session of its own. The skeleton of the daemon
//! (`crates/hive/fixtures/skeleton/scenario.yaml`) is such a file. The check of a golden log
//! (`crate::golden::check`) holds a log to it: the start of a session that states the id that its
//! harness gave it lies in a run that the log starts.

pub mod expand;
pub mod read;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::fake::script::{Awaited, Decision};

/// The version of the format that this build writes, and the latest that it reads.
pub const VERSION: u32 = 2;

/// A span of time as a scenario writes it: `40s`, `20m`, `3h12m`, `250ms`. It holds milliseconds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Serialize)]
pub struct Span(pub u64);

impl Span {
    /// Reads a span: one or more counts, each with its unit, `h`, `m`, `s` or `ms`, the larger
    /// unit first.
    pub fn parse(text: &str) -> Option<Self> {
        let mut rest = text;
        let mut sum = 0u64;
        let mut last = u64::MAX;
        if rest.is_empty() {
            return None;
        }
        while !rest.is_empty() {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            let count: u64 = rest.get(..digits)?.parse().ok()?;
            rest = rest.get(digits..)?;
            let (unit, len) = if rest.starts_with("ms") {
                (1, 2)
            } else if rest.starts_with('h') {
                (3_600_000, 1)
            } else if rest.starts_with('m') {
                (60_000, 1)
            } else if rest.starts_with('s') {
                (1_000, 1)
            } else {
                return None;
            };
            if unit >= last {
                return None;
            }
            last = unit;
            sum = sum.checked_add(count.checked_mul(unit)?)?;
            rest = rest.get(len..)?;
        }
        Some(Self(sum))
    }
}

impl std::fmt::Display for Span {
    /// Writes the span as a scenario writes it, the larger units first: `3h12m`, `40s`, `0s`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0 == 0 {
            return f.write_str("0s");
        }
        let mut rest = self.0;
        for (unit, name) in [(3_600_000, "h"), (60_000, "m"), (1_000, "s"), (1, "ms")] {
            if rest >= unit {
                write!(f, "{}{name}", rest / unit)?;
                rest %= unit;
            }
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for Span {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "`{text}` is no span: write counts with the units h, m, s and ms, as `3h12m`"
            ))
        })
    }
}

/// A scenario, version 1.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// The version of the format, [`VERSION`].
    pub scenario: u32,
    /// What the scenario shows, as one sentence.
    pub name: String,
    /// The clock. A scenario names it so that a file says that it waits for nothing.
    pub clock: ClockOf,
    /// The seed of every random value of the play.
    #[serde(default)]
    pub seed: u64,
    /// The start, as a time of day in UTC: `2030-01-07T08:00:00Z`.
    pub start: String,
    /// The installation that the scenario plays in.
    #[serde(default)]
    pub world: World,
    /// The runs.
    #[serde(default)]
    pub runs: Vec<RunOf>,
    /// Lists of plays that the play `part` uses, each kept as it is written until it is used: a
    /// text that is one slot, as `"${requests}"`, takes the value that the use gives it, with the
    /// type of that value, and the list is then read as plays.
    #[serde(default)]
    pub parts: BTreeMap<String, serde_json::Value>,
    /// The sessions that the fake harness plays.
    pub sessions: Vec<SessionOf>,
    /// The events that Hive writes itself: stated here, since the kit decides nothing in Hive's
    /// name. The bench writes them as stated, as the module doc says. A daemon under test writes
    /// them itself, and they are then what its log is held to, kind by kind.
    #[serde(default)]
    pub hive: Vec<HiveSays>,
    /// What drives Hive from outside.
    #[serde(default)]
    pub drive: Vec<Drive>,
    /// The places where the log of the scenario states its standing.
    #[serde(default)]
    pub checkpoints: Vec<String>,
    /// What the end is held to.
    #[serde(default)]
    pub expect: Expect,
}

/// The clock of a scenario.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClockOf {
    /// The clock that the scenario drives. The one clock of version 1.
    Simulated,
}

/// The installation that a scenario plays in. Every name in it is invented.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    /// The home node.
    #[serde(default)]
    pub node: String,
    /// The person.
    #[serde(default)]
    pub person: String,
    /// The time zone of the person.
    #[serde(default)]
    pub zone: String,
    /// The projects, a parent before its children.
    #[serde(default)]
    pub projects: Vec<ProjectOf>,
    /// The accounts, in the account order.
    #[serde(default)]
    pub accounts: Vec<String>,
    /// The execution nodes beside the home node.
    #[serde(default)]
    pub nodes: Vec<String>,
}

/// One project of a world.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectOf {
    pub name: String,
    #[serde(default)]
    pub parent: Option<String>,
    /// Where the project moves in the project tree while the scenario plays. No event says a
    /// move: the plan states a checkpoint at each, whose views show the tree after it.
    #[serde(default)]
    pub moves: Vec<MoveOf>,
}

/// A move of a project to another parent.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveOf {
    /// When, as [`HiveSays::when`].
    pub when: String,
    /// The new parent, or none for the top of the tree.
    #[serde(default)]
    pub parent: Option<String>,
}

/// One run of a scenario.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunOf {
    pub id: String,
    pub project: String,
    pub goal: String,
    /// What started it: `prompt`, `schedule`, `ticket`.
    pub trigger: String,
    #[serde(default)]
    pub ticket: Option<String>,
    /// The shape of the run where its start names one, as `run.started` writes it: a run that a
    /// schedule starts has the shape of the workflow that the schedule names,
    /// `{ kind: workflow, workflow: nightly-import }`.
    #[serde(default)]
    pub shape: Option<hive_core::spine::Shape>,
}

/// One session of a scenario, or as many as `count` says.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionOf {
    /// The name of the session in this file, which `drive`, `hive` and `expect` name it by.
    pub id: String,
    /// The session that starts this one, for a worker.
    #[serde(default)]
    pub parent: Option<String>,
    /// The run of the session, where the scenario has more than one.
    #[serde(default)]
    pub run: Option<String>,
    /// The harness that the fake harness reports to be.
    #[serde(default)]
    pub harness: Option<String>,
    /// The version that it reports.
    #[serde(default)]
    pub version: Option<String>,
    /// The model that it reports.
    #[serde(default)]
    pub model: Option<String>,
    /// The node that it runs on, by its name among the `nodes` of the world, where it is not the
    /// home node. What it says is reported from that node, and every generation keeps it.
    #[serde(default)]
    pub node: Option<String>,
    /// When it starts, after the start of the scenario.
    #[serde(default)]
    pub starts: Span,
    /// How many sessions this entry stands for.
    #[serde(default)]
    pub count: Option<u32>,
    /// The span between the starts of two sessions of one entry.
    #[serde(default)]
    pub every: Span,
    /// The surfaces that the session has, by name: `hook_http`, `hook_command`, `status_line`,
    /// `stream`, `transcript`, `telemetry`. A session that names none has an HTTP hook, the status
    /// line and telemetry, as a session started by hand has.
    #[serde(default)]
    pub surfaces: Option<Vec<String>>,
    /// What it plays.
    pub plays: Vec<Play>,
}

/// One play of a session.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Play {
    /// A prompt begins a turn.
    Prompt(String),
    /// A prompt that nobody typed: Hive, an agent, a schedule or a replay put it in.
    Put(PutOf),
    /// The session starts the worker session of this name.
    Spawn(String),
    /// One model request.
    Usage(UsageOf),
    /// One tool call.
    Tool(ToolOf),
    /// The session asks for a permission, and where it is `decided`, decides it at the person's
    /// answer.
    Permission(AskOf),
    /// The session asks the person a question, and goes on at once: nothing of it follows the
    /// answer, which is an event of Hive alone.
    Question(String),
    /// Many requests and tool calls as one play.
    Work(WorkOf),
    /// A named list of plays.
    Part(PartOf),
    /// The session ends and its agent goes on in the next generation.
    Rotate(RotateOf),
    /// The harness reports a limit of its account.
    Limit(LimitOf),
    /// The harness compacts its context.
    Compact,
    /// The harness draws its status line.
    Status,
    /// Time passes for this session.
    Pause(Span),
    /// The session waits for something from outside.
    Wait(Awaited),
    /// The turn ends.
    Stop,
    /// The process ends.
    End,
}

/// A prompt that nobody typed, and the answer that its hook gives.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PutOf {
    pub text: String,
    /// The answer that the hook before the prompt gives, where it keeps the prompt out: `held`.
    /// A prompt that names none is one that its hook lets in.
    #[serde(default)]
    pub answer: Option<PutAnswer>,
}

/// The answer to a prompt that nobody typed, where it keeps the prompt out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PutAnswer {
    /// The hook holds it, as the cache guard holds a prompt for a large cold session: the prompt
    /// begins no turn.
    Held,
}

/// The tokens of one request.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageOf {
    #[serde(default)]
    pub input: u64,
    #[serde(default)]
    pub cache_read: u64,
    #[serde(default)]
    pub cache_write: u64,
    #[serde(default)]
    pub output: u64,
    #[serde(default)]
    pub takes: Span,
}

/// One tool call.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolOf {
    pub name: String,
    pub input: String,
    #[serde(default)]
    pub takes: Span,
    /// The result. A tool call without one gives a short invented result.
    #[serde(default)]
    pub result: Option<String>,
    /// Whether the call fails.
    #[serde(default)]
    pub fails: bool,
}

/// One ask for a permission, and what the harness decides of it.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskOf {
    pub tool: String,
    pub input: String,
    /// What the harness decides, `allow` or `deny`, at the person's answer: the plan puts the
    /// decision after the event `needs_you.answered` of Hive that answers the item about this ask.
    /// A permission that decides nothing is one that nobody answers.
    #[serde(default)]
    pub decided: Option<Decision>,
    /// How long the call takes once it is allowed.
    #[serde(default)]
    pub takes: Span,
    /// The result of the call once it is allowed. A call without one gives a short invented
    /// result.
    #[serde(default)]
    pub result: Option<String>,
}

/// Many requests and tool calls, spread evenly over a span.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkOf {
    /// The count of model requests.
    pub requests: u32,
    /// The count of tool calls.
    #[serde(default)]
    pub tools: u32,
    /// The sum of the tokens of the requests.
    pub usage: UsageOf,
    /// The span that the work takes.
    pub over: Span,
    /// The tool of the calls, where it is not the first tool of the kit's list.
    #[serde(default)]
    pub tool: Option<String>,
}

/// The use of a named list of plays.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartOf {
    pub name: String,
    #[serde(default)]
    pub times: Option<u32>,
    /// The slots of the part, each with its value.
    #[serde(default)]
    pub with: BTreeMap<String, serde_json::Value>,
}

/// A rotation.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RotateOf {
    /// Why: `context`, `account_limit`, `cache`.
    pub why: String,
    /// What the next session starts from: `handoff` or `pack`.
    pub from: String,
}

/// A limit that the harness reports.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitOf {
    pub window: String,
    pub used_percent: u32,
    pub resets_in: Span,
}

/// One event that Hive writes itself.
#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiveSays {
    /// When: a time after the start, written `+3h12m`, or a step of a session, written
    /// `developer.permission`, with a number after `#` where the session has more than one.
    pub when: String,
    /// The kind of the event, as `run.started`.
    pub kind: String,
    /// The session that it is about, where it is about one.
    #[serde(default)]
    pub session: Option<String>,
    /// The run that it is about, where it is about one and names no session.
    #[serde(default)]
    pub run: Option<String>,
    /// The data of the event, as the version of its kind in [`HiveSays::version`] writes it, or
    /// none for a kind whose data the plan holds. A slot, such as `${session}`, stands for an id
    /// that the play gave: the module doc lists them.
    #[serde(default)]
    pub data: serde_json::Value,
    /// The actor of the event, where the entry names it: from version 2 of the format. Where it
    /// names none, the actor is the one that the kind needs, as the module doc says.
    #[serde(default)]
    pub actor: Option<ActorOf>,
    /// The version of the kind that the data is written in, from version 2 of the format, and 1
    /// where the entry names none.
    #[serde(default)]
    pub version: Option<u32>,
}

impl HiveSays {
    /// The keys of an entry that version 2 of the format added, which a file of version 1 does not
    /// write.
    pub const SINCE_2: [&'static str; 2] = ["actor", "version"];

    /// The keys of [`HiveSays::SINCE_2`] that the entry writes.
    pub fn since_2(&self) -> Vec<&'static str> {
        let [actor, version] = Self::SINCE_2;
        [
            self.actor.is_some().then_some(actor),
            self.version.is_some().then_some(version),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// The actor that an entry of `hive:` names: a rule, such as a detector of the analyser, by its
/// name, and the project of the world whose files declare it, or none for a rule of the
/// installation's own.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorOf {
    /// The name of the rule.
    pub rule: String,
    /// The project of the world that declares the rule, or none for a rule of the installation's
    /// own.
    #[serde(default)]
    pub project: Option<String>,
}

/// One thing that drives Hive from outside.
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drive {
    /// When, as [`HiveSays::when`].
    pub when: String,
    /// A command line of `hive`.
    #[serde(default)]
    pub run: Option<String>,
    /// A request to the API: its method and its path, as `POST /v1/...`.
    #[serde(default)]
    pub api: Option<String>,
    /// The body of that request.
    #[serde(default)]
    pub body: Option<serde_json::Value>,
    /// Something sent to a session: `follow_up`, `interrupt` or `stop`.
    #[serde(default)]
    pub steer: Option<Awaited>,
    /// The session that it is sent to.
    #[serde(default)]
    pub session: Option<String>,
    /// The text of a follow-up.
    #[serde(default)]
    pub text: Option<String>,
    /// The line of the file where the drive starts, where it was read from a file: a refusal
    /// names it.
    #[serde(skip)]
    pub line: Option<u64>,
}

/// What the end of a scenario is held to.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// The file that holds what `hive tree` prints at the end, beside the scenario: a snapshot
    /// that a test of a live play holds what the command line printed to
    /// ([`crate::golden::hold::snapshot`]). The bench runs no command line, and holds nothing to
    /// it.
    #[serde(default)]
    pub tree: Option<String>,
    /// The golden log, by its name: for a scenario of the kit, the name of its folder under
    /// `crates/hive-testkit/logs/`. A scenario of another crate keeps its log beside it, where the
    /// test that plays it holds it.
    #[serde(default)]
    pub events: Option<String>,
    /// The inbox at the end: `empty`, or the count of its items.
    #[serde(default)]
    pub inbox: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::Span;

    #[test]
    fn a_span_reads_its_units_the_larger_first() {
        assert_eq!(Span::parse("3h12m"), Some(Span(11_520_000)));
        assert_eq!(Span::parse("40s"), Some(Span(40_000)));
        assert_eq!(Span::parse("250ms"), Some(Span(250)));
        assert_eq!(Span::parse("12m3h"), None);
        assert_eq!(Span::parse("12"), None);
        assert_eq!(Span::parse(""), None);
    }

    proptest::proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn a_span_is_written_as_it_is_read(ms in proptest::prelude::any::<u64>()) {
            let written = Span(ms).to_string();
            proptest::prop_assert_eq!(Span::parse(&written), Some(Span(ms)), "{}", written);
        }
    }
}
