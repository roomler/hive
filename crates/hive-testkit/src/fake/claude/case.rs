//! The cases of Claude Code that the fake harness plays to order: what one process of the
//! harness sends to its hooks and to its status line, in the order in which it sends it.
//!
//! A script of the kit says what a session does in the steps that every harness shares, and the
//! dialect says each step as Claude Code would. A case says what those steps cannot: the orders of
//! arrival that the harness gives, the points that it fires twice or not at all, and the inputs
//! that the adapter of Claude Code has to read whatever comes around them. Each case is one
//! process of the harness, from its start to its end, and the program plays it where
//! `HIVE_FAKE_CASE` names it (`play.rs`). A test of the adapter can read the same beats in its
//! own process ([`Case::beats`]).
//!
//! # The inputs
//!
//! Every input holds `session_id`, `transcript_path`, `cwd` and `hook_event_name`, and the keys
//! that a reading does not take beside those that it takes, in the order in which release
//! [`RELEASE`] writes them: so a reading that leans on the keys it knows is held to all of them.
//! An interactive session states its `scratchpad_dir` in every input and its `model` at its start,
//! and a headless one states neither. `prompt_id` stands from the first input on: a prompt, or a
//! command such as `/compact`, `/model` or `/exit`, which gets an id of its own and fires no
//! `UserPromptSubmit`. The points of a worker hold its `agent_id` and `agent_type`, and the
//! `prompt_id` of the session's turn that runs then. The values are invented: the ids are named
//! after the session, how it started and a count, so that a resume and a fork give new ones, and
//! the texts are of a small shop. The recording holds no `PermissionDenied` and no `StopFailure`:
//! their keys stand in the order of the page "Hooks reference", after the keys that every point of
//! a tool holds.
//!
//! # How a case starts and ends
//!
//! The flags of Claude Code say how a case starts: `SessionStart` says `startup`, `resume` where
//! `--resume` takes a session up again, and `fork` where `--fork-session` forks it under a new
//! `--session-id`. `-p` makes the session headless: it has no status line, and its end is a
//! `SessionEnd` with `other` after the last turn. An interactive session runs its status line
//! once after its start, and ends by `/exit`, with `prompt_input_exit` and the id of that command.
//! A case whose end is its subject ends as its name says. A `/clear` and a `/resume` end the
//! session and start another in the same process, under a `session_id` of its own, with a
//! transcript and a scratch folder of its own beside those of the first, and with no `prompt_id`
//! until its first command; the debug file of the process stays the one named after the first
//! session.
//!
//! A headless session ends the hooks that still run in the background at its teardown
//! (`hooks.rs`). Release 2.1.347 was recorded to tear down at the end of its last turn, right
//! after its result and before `SessionEnd` fires ([`Beat::Teardown`]), which the case `teardown`
//! plays; every other case tears down after its last point, as the fake did before that
//! recording.
//!
//! # Orders of arrival
//!
//! Where the harness fires points side by side, and their hooks may arrive in either order, a case
//! fires them together ([`Beat::Together`]): their processes start in the order in which the
//! harness fired them, and they arrive in that order, or the other way round where the run says
//! [`Order::Reversed`]. So the hook that fired first can arrive last, as a slow start of its
//! process makes it arrive on a real node. An `Interrupt` and the turn that the harness starts
//! while its hook runs are the one exception: the harness waits for the hook of that turn's
//! `UserPromptSubmit` before it goes on with the turn, so the other way round the points of the
//! turn arrive first, in the order in which the harness fired them, and the `Interrupt` after
//! them. The table names where each order that the adapter has to hold stands:
//!
//! | Points | Case |
//! |---|---|
//! | `PostToolUse` of `Agent` and `SubagentStart` | `worker-background` |
//! | `Stop` and `MessageDisplay` | every turn that ends with both, as in `prompt` |
//! | `Stop` of a turn and the points of a worker that it launched | `worker-background` |
//! | `PreToolUse` and `PermissionRequest` of one call | `allowed` |
//! | `PostToolUse` and `PostToolBatch` of one call | `allowed` |
//! | a point that waits and an `async` point fired just before it | `PermissionRequest` and `Interrupt` in `refused-by-person`, and `PermissionRequest` and `PostToolUse` in `allowed-by-hook` |
//! | `Interrupt` and the `UserPromptSubmit` of the task notification that the harness starts at once after it, without waiting for its hook | `interrupted-then-notified` |
//! | `Interrupt` and the `UserPromptSubmit`, `Stop` and `MessageDisplay` of the turn that follows it, which the harness starts while the hook of `Interrupt` still runs | `interrupted-beside-next-turn` |
//!
//! # The cases
//!
//! | Case | What it plays |
//! |---|---|
//! | `prompt` | a prompt and no tool; with `--resume` a resume, with `--fork-session` a fork |
//! | `closed-at-once` | a start closed before any input: `SessionEnd` with `other` and no `prompt_id` |
//! | `init-only` | a start without a conversation: `Setup`, `SessionStart`, `SessionEnd` with no `prompt_id` |
//! | `exit` | an end by `/exit`, at a `prompt_id` that no `UserPromptSubmit` gave |
//! | `clear` | a `/clear`: `SessionEnd` with `clear`, then `SessionStart` with `clear` under a new `session_id` |
//! | `switched` | a `/resume` in a running session: `SessionEnd` with `resume`, then `SessionStart` with `resume` under the `session_id` that the person picked |
//! | `logout` | an end by `/logout`: `SessionEnd` with `logout` |
//! | `tree-ended` | a tree ended from outside while its command runs: nothing after `PreToolUse`, and the process gone |
//! | `terminal-closed` | a terminal closed under a running command: `SessionEnd` with `other`, and nothing else |
//! | `worker-waited` | a worker that the session waits for, nested in the call of `Agent` that ends `completed` |
//! | `worker-background` | a worker in the background: `async_launched`, `Stop` naming it under `background_tasks`, its points after that, and its report as a new turn |
//! | `worker-background-in-turn` | the same, whose points and report come while a later turn runs, under that turn's `prompt_id` |
//! | `own-agents` | the harness's own agents: `SubagentStop` with an empty `agent_type` and no start, after a turn and in a compaction |
//! | `typed-while-running` | a prompt typed while a call runs: two `UserPromptSubmit` of one `prompt_id` and one `Stop` |
//! | `allowed` | a call that the person allows |
//! | `allowed-by-hook` | a call that a hook of the person allows at once |
//! | `refused-by-person` | a call that the person refuses: `Interrupt` with `permission_denied`, and nothing of the call after it |
//! | `refused-unasked` | a call refused where nobody can be asked: `PermissionRequest`, `PostToolBatch`, `Stop` |
//! | `refused-auto` | a call refused in auto mode: `PermissionDenied` |
//! | `refused-by-rule` | a call refused by a deny rule or by a `PreToolUse` hook: no point after `PreToolUse` but the batch |
//! | `interrupted` | an interrupt of a call that runs: `Interrupt` with `stop`, and no `PostToolUseFailure` |
//! | `interrupted-beside-worker` | an interrupt of a call that runs and asked no question, while a call of a worker in the background is open: the worker's call ends after the `Interrupt` |
//! | `interrupted-then-notified` | the turn of the task notification of a command in the background, which follows the interrupt of a call of another turn at once: its `UserPromptSubmit` with a new `prompt_id` beside the `Interrupt`, and its own `Stop` after both, a `Stop` after an `Interrupt` of another turn |
//! | `interrupted-beside-next-turn` | the same, with the `Interrupt` and the `UserPromptSubmit`, `Stop` and `MessageDisplay` of the notification's turn side by side, so that the `Stop` of the next turn can arrive before the `Interrupt`, and never before its own `UserPromptSubmit` |
//! | `web-search` | a call of `WebSearch` that the person allows, whose search the harness makes as a request of its own, which no transcript holds (`transcript.rs`) |
//! | `failed` | a call that fails |
//! | `aborted` | a call that is aborted: `is_interrupt` true |
//! | `batch` | two calls in one batch, of which one asks |
//! | `connector` | a tool of an MCP server, found through `ToolSearch` |
//! | `skill-by-model` | a skill that the model loads, with its question and its shell command |
//! | `skill-refused` | the same, refused |
//! | `skill-typed` | a skill that the person types, and a prompt of an MCP server |
//! | `compaction` | a compaction by `/compact` |
//! | `model-switch` | a change of the model: in the picker with two runs of the status line after it, or headless as the command of the prompt |
//! | `service-error` | a turn that ends on an error of the service: `StopFailure` with `rate_limit` |
//! | `status` | the readings of the status line: a first one that lacks keys, the windows, a reading after a compaction, a window that goes once it reset, a share past the whole, an update held back and a run cancelled |
//! | `trust` | the question of trust of a new folder, which stands on "No" and after whose yes alone `SessionStart` runs |
//! | `teardown` | a turn with one call, whose headless teardown cancels the `async` hooks that still run at the end of the turn, before `SessionEnd`; interactive, the same turn and an end by `/exit` |
//!
//! The keys of a command in the background, `run_in_background` in its input, `backgroundTaskId`
//! and `backgroundOutputPath` in the answer to its launch, and the keys of a task of the type
//! `shell` among the `background_tasks` of a `Stop`, `id`, `type`, `status`, `description` and
//! `command`, are those of B12's recording of release 2.1.347. No recording that a test reads
//! holds them yet: the fixtures of the hooks on the main branch hold no such command, and B13's
//! recording of 2.1.347 holds tasks of workers alone. So no test holds these keys against a
//! recording until B12's fixtures of 2.1.347 land.
//!
//! The points that no reading takes are sent so that a skip is held: `Setup`, `PostToolBatch`,
//! `MessageDisplay`, `Notification`, `PreSkillShellCommand`, `PreCompact`, `PreModelSwitch` and
//! `PostModelSwitch`.

use std::path::Path;

use super::json::{Json, Object, null};

/// The release of Claude Code whose inputs the cases speak: the keys and their order are those of
/// its recording.
pub const RELEASE: &str = "2.1.346";

/// The model of a session, as the harness names it.
pub(super) const MODEL: (&str, &str) = ("claude-haiku-5-5", "Haiku 5.5");

/// The model that `model-switch` switches to.
const SWITCHED: (&str, &str, &str) = ("claude-sonnet-5-5", "Sonnet 5.5", "sonnet");

/// The size of the context window of the model.
const WINDOW: u64 = 200_000;

/// How the process of a case was started, from the flags of Claude Code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    /// A new session.
    New,
    /// A session taken up again, with `--resume`.
    Resumed,
    /// A session forked from another, with `--resume` and `--fork-session`.
    Forked,
}

impl Start {
    /// The `source` of its `SessionStart`.
    pub fn source(self) -> &'static str {
        match self {
            Self::New => "startup",
            Self::Resumed => "resume",
            Self::Forked => "fork",
        }
    }

    /// The word that the ids of the run carry.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::New => "start",
            Self::Resumed => "resume",
            Self::Forked => "fork",
        }
    }
}

/// In which order the points that the harness fires side by side arrive.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Order {
    /// In the order in which the harness fired them.
    #[default]
    Harness,
    /// The other way round.
    Reversed,
}

impl Order {
    /// The order of a word: `harness` or `reversed`.
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "harness" => Some(Self::Harness),
            "reversed" => Some(Self::Reversed),
            _ => None,
        }
    }
}

/// The transcript of the session `session` in the folder `cwd`, as the harness lays it out in
/// the folder of its transcripts `folder`: in a folder named after `cwd`, each character that is
/// no ASCII letter or digit written `-`, in a file named after the session.
pub fn transcript_in(folder: &Path, cwd: &str, session: &str) -> String {
    let named: String = cwd
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    folder
        .join(named)
        .join(format!("{session}.jsonl"))
        .display()
        .to_string()
}

/// One process of the harness that plays a case.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Run {
    /// The harness's id of the session.
    pub session: String,
    /// How the process started.
    pub start: Start,
    /// Whether it runs headless, with `-p`.
    pub headless: bool,
    /// The folder of the session, its `cwd`.
    pub cwd: String,
    /// The transcript of the session, as the harness names it in `transcript_path`.
    pub transcript: String,
    /// The scratch folder of the session, as an interactive session names it in
    /// `scratchpad_dir`.
    pub scratchpad: String,
    /// The order of arrival of the points that the harness fires side by side.
    pub order: Order,
}

impl Run {
    /// A run of a session in a folder, with its files in the configuration folder `config` as
    /// the harness lays them out: the transcript under `projects/`, in a folder named after the
    /// folder of the session, in a file named after the session, and the scratch folder under
    /// `scratchpad/`, named after the session. The fake makes neither.
    pub fn at(session: &str, start: Start, headless: bool, cwd: &str, config: &str) -> Self {
        let config = Path::new(config);
        Self {
            session: session.to_owned(),
            start,
            headless,
            cwd: cwd.to_owned(),
            transcript: transcript_in(&config.join("projects"), cwd, session),
            scratchpad: config
                .join("scratchpad")
                .join(session)
                .display()
                .to_string(),
            order: Order::Harness,
        }
    }
}

/// One point as the harness fires it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fired {
    /// The name of the point.
    pub point: &'static str,
    /// The value that a matcher of the point is tested against, where the point has a matcher.
    pub matched: Option<String>,
    /// The input, one line of JSON with its keys in the harness's order.
    pub input: String,
}

/// How the session goes on after it asked for a run of its status line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then {
    /// Once the run ended: the next beat comes after it.
    Ran,
    /// Once the run started, so that the next update finds it in flight.
    Started,
    /// At once, so that the next update comes within the time that holds it back.
    Soon,
}

/// One beat of a case.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Beat {
    /// One point fires.
    Fire(Fired),
    /// Points that the harness fires side by side, in the order in which it fired them. They
    /// arrive in the order that `arrival` gives (the module doc).
    Together {
        /// The points, in the order in which the harness fired them.
        fired: Vec<Fired>,
        /// The places in `fired` of the points, in the order in which they arrive.
        arrival: Vec<usize>,
    },
    /// The status line is updated with this input.
    Status {
        /// The input.
        input: String,
        /// How the session goes on.
        then: Then,
    },
    /// The question of trust of a new folder, which stands on "No". The session goes on after a
    /// yes, and ends after anything else.
    Trust,
    /// The tree of the process is ended from outside: nothing more is said, and the process is
    /// gone.
    Gone,
    /// The teardown of a headless session at the end of its last turn: the hooks that still run
    /// in the background are cancelled, before the session's last point.
    Teardown,
}

impl Beat {
    /// The points of the beat, in the order in which they arrive.
    pub fn arriving(&self) -> Vec<&Fired> {
        match self {
            Self::Fire(fired) => vec![fired],
            Self::Together { fired, arrival } => {
                arrival.iter().filter_map(|at| fired.get(*at)).collect()
            }
            Self::Status { .. } | Self::Trust | Self::Gone | Self::Teardown => Vec::new(),
        }
    }

    /// The points of the beat, in the order in which the harness fires them.
    pub fn fired(&self) -> &[Fired] {
        match self {
            Self::Fire(fired) => std::slice::from_ref(fired),
            Self::Together { fired, .. } => fired,
            Self::Status { .. } | Self::Trust | Self::Gone | Self::Teardown => &[],
        }
    }
}

/// A case that the fake harness plays (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Case {
    /// A prompt and no tool.
    Prompt,
    /// A start closed before any input.
    ClosedAtOnce,
    /// A start without a conversation.
    InitOnly,
    /// An end by `/exit`.
    Exit,
    /// A `/clear`, which ends the session and starts a new one in the same process.
    Clear,
    /// A `/resume` in a running session, which ends it and starts the one that the person picks.
    Switched,
    /// An end by `/logout`.
    Logout,
    /// A tree ended from outside.
    TreeEnded,
    /// A terminal closed.
    TerminalClosed,
    /// A worker that the session waits for.
    WorkerWaited,
    /// A worker in the background.
    WorkerBackground,
    /// A worker in the background whose points come in a later turn.
    WorkerBackgroundInTurn,
    /// The harness's own agents.
    OwnAgents,
    /// A prompt typed while a call runs.
    TypedWhileRunning,
    /// A call that the person allows.
    Allowed,
    /// A call that a hook of the person allows at once.
    AllowedByHook,
    /// A call that the person refuses.
    RefusedByPerson,
    /// A call refused where nobody can be asked.
    RefusedUnasked,
    /// A call refused in auto mode.
    RefusedAuto,
    /// A call refused by a deny rule or a hook.
    RefusedByRule,
    /// An interrupt of a call that runs.
    Interrupted,
    /// An interrupt of a call that runs and asked no question, while a call of a worker in the
    /// background is open.
    InterruptedBesideWorker,
    /// The turn of a task notification that follows an interrupt at once.
    InterruptedThenNotified,
    /// An interrupt beside the prompt and the end of the turn that follows it.
    InterruptedBesideNextTurn,
    /// A search of the web.
    WebSearch,
    /// A call that fails.
    Failed,
    /// A call that is aborted.
    Aborted,
    /// Two calls in one batch, of which one asks.
    Batch,
    /// A tool of an MCP server.
    Connector,
    /// A skill that the model loads.
    SkillByModel,
    /// A skill that the model loads, refused.
    SkillRefused,
    /// A skill that the person types.
    SkillTyped,
    /// A compaction.
    Compaction,
    /// A change of the model.
    ModelSwitch,
    /// An error of the service.
    ServiceError,
    /// The readings of the status line.
    Status,
    /// The question of trust.
    Trust,
    /// A headless teardown at the end of the last turn.
    Teardown,
}

/// Every case with its name.
const NAMES: &[(Case, &str)] = &[
    (Case::Prompt, "prompt"),
    (Case::ClosedAtOnce, "closed-at-once"),
    (Case::InitOnly, "init-only"),
    (Case::Exit, "exit"),
    (Case::Clear, "clear"),
    (Case::Switched, "switched"),
    (Case::Logout, "logout"),
    (Case::TreeEnded, "tree-ended"),
    (Case::TerminalClosed, "terminal-closed"),
    (Case::WorkerWaited, "worker-waited"),
    (Case::WorkerBackground, "worker-background"),
    (Case::WorkerBackgroundInTurn, "worker-background-in-turn"),
    (Case::OwnAgents, "own-agents"),
    (Case::TypedWhileRunning, "typed-while-running"),
    (Case::Allowed, "allowed"),
    (Case::AllowedByHook, "allowed-by-hook"),
    (Case::RefusedByPerson, "refused-by-person"),
    (Case::RefusedUnasked, "refused-unasked"),
    (Case::RefusedAuto, "refused-auto"),
    (Case::RefusedByRule, "refused-by-rule"),
    (Case::Interrupted, "interrupted"),
    (Case::InterruptedBesideWorker, "interrupted-beside-worker"),
    (Case::InterruptedThenNotified, "interrupted-then-notified"),
    (
        Case::InterruptedBesideNextTurn,
        "interrupted-beside-next-turn",
    ),
    (Case::WebSearch, "web-search"),
    (Case::Failed, "failed"),
    (Case::Aborted, "aborted"),
    (Case::Batch, "batch"),
    (Case::Connector, "connector"),
    (Case::SkillByModel, "skill-by-model"),
    (Case::SkillRefused, "skill-refused"),
    (Case::SkillTyped, "skill-typed"),
    (Case::Compaction, "compaction"),
    (Case::ModelSwitch, "model-switch"),
    (Case::ServiceError, "service-error"),
    (Case::Status, "status"),
    (Case::Trust, "trust"),
    (Case::Teardown, "teardown"),
];

impl Case {
    /// Every case.
    pub fn all() -> impl Iterator<Item = Self> {
        NAMES.iter().map(|(case, _)| *case)
    }

    /// The name of the case, as `HIVE_FAKE_CASE` gives it.
    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(case, _)| *case == self)
            .map_or("", |(_, name)| name)
    }

    /// The case of a name.
    pub fn named(name: &str) -> Option<Self> {
        NAMES
            .iter()
            .find(|(_, named)| *named == name)
            .map(|(case, _)| *case)
    }

    /// The names of every case, for a message.
    pub fn names() -> String {
        NAMES
            .iter()
            .map(|(_, name)| *name)
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The beats of the case in one run, in their order.
    pub fn beats(self, run: &Run) -> Vec<Beat> {
        let mut play = Play::new(run);
        match self {
            Self::Prompt => play.prompted(),
            Self::ClosedAtOnce => play.closed_at_once(),
            Self::InitOnly => play.init_only(),
            Self::Exit => play.exit(),
            Self::Clear => play.clear(),
            Self::Switched => play.switched(),
            Self::Logout => play.logout(),
            Self::TreeEnded => play.tree_ended(),
            Self::TerminalClosed => play.terminal_closed(),
            Self::WorkerWaited => play.worker_waited(),
            Self::WorkerBackground => play.worker_background(),
            Self::WorkerBackgroundInTurn => play.worker_background_in_turn(),
            Self::OwnAgents => play.own_agents(),
            Self::TypedWhileRunning => play.typed_while_running(),
            Self::Allowed => play.allowed(),
            Self::AllowedByHook => play.allowed_by_hook(),
            Self::RefusedByPerson => play.refused_by_person(),
            Self::RefusedUnasked => play.refused_unasked(),
            Self::RefusedAuto => play.refused_auto(),
            Self::RefusedByRule => play.refused_by_rule(),
            Self::Interrupted => play.interrupted(),
            Self::InterruptedBesideWorker => play.interrupted_beside_worker(),
            Self::InterruptedThenNotified => play.interrupted_then_notified(),
            Self::InterruptedBesideNextTurn => play.interrupted_beside_next_turn(),
            Self::WebSearch => play.web_search(),
            Self::Failed => play.failed(),
            Self::Aborted => play.aborted(),
            Self::Batch => play.batch(),
            Self::Connector => play.connector(),
            Self::SkillByModel => play.skill_by_model(),
            Self::SkillRefused => play.skill_refused(),
            Self::SkillTyped => play.skill_typed(),
            Self::Compaction => play.compaction(),
            Self::ModelSwitch => play.switches_model(),
            Self::ServiceError => play.service_error(),
            Self::Status => play.status_readings(),
            Self::Trust => play.trust(),
            Self::Teardown => play.teardown(),
        }
        play.beats
    }

    /// The points of the case in one run, in the order in which they arrive.
    pub fn points(self, run: &Run) -> Vec<Fired> {
        self.beats(run)
            .iter()
            .flat_map(|beat| beat.arriving().into_iter().cloned().collect::<Vec<_>>())
            .collect()
    }
}

/// A worker, or an agent of the harness's own, whose `agent_type` is empty.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Agent {
    id: String,
    kind: String,
}

/// A shell command that runs in the background.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Shell {
    id: String,
    command: &'static str,
    description: &'static str,
}

/// One tool call.
#[derive(Clone, PartialEq, Debug)]
struct Call {
    id: String,
    tool: &'static str,
    input: Object,
    /// The MCP server of the tool, where it has one.
    server: Option<&'static str>,
    /// The worker that makes the call, or `None` for the session's own agent.
    agent: Option<Agent>,
}

/// Which keys stand between the head of an input and its `hook_event_name`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    /// None.
    Bare,
    /// The permission mode.
    Prompted,
    /// The permission mode, the worker where one makes the call, and the effort, the model and the
    /// size of the window.
    Tooled,
    /// The worker alone.
    Agent,
}

/// The reading of the context window in a run of the status line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Usage {
    /// Before the first response: `null`.
    None,
    /// After a compaction: all zeros.
    Zeros,
    /// After a response.
    Some,
}

/// What one run of the status line holds.
#[derive(Clone, PartialEq, Debug)]
struct Reading {
    /// Whether it holds the `prompt_id` and the `session_name`, which stand from the first prompt.
    prompted: bool,
    usage: Usage,
    /// Whether it holds `prompt_cache`.
    cache: bool,
    /// The windows of `rate_limits`, each with its used percentage and the second at which it
    /// resets, or `None` where the key is not there.
    limits: Option<Vec<(&'static str, f64, u64)>>,
    cost: f64,
}

impl Reading {
    /// The first run, at the start of a session.
    fn first() -> Self {
        Self {
            prompted: false,
            usage: Usage::None,
            cache: false,
            limits: None,
            cost: 0.0,
        }
    }
}

/// The second, in Unix time, at which the five-hour window of the readings resets.
const FIVE_HOUR_RESETS: u64 = 1_894_021_200;
/// The second at which the seven-day window resets.
const SEVEN_DAY_RESETS: u64 = 1_894_521_600;
/// The second at which the window of the spending limit resets.
const SPEND_RESETS: u64 = 1_896_134_400;

/// A case being written: its beats so far, and the state of the session that the next input
/// states.
struct Play {
    /// The run, whose session a `/clear` or a `/resume` changes.
    run: Run,
    beats: Vec<Beat>,
    /// The `prompt_id` of the turn that runs, or of the last input.
    prompt: Option<String>,
    prompts: u32,
    calls: u32,
    agents: u32,
    shells: u32,
    messages: u32,
    model: (&'static str, &'static str),
    mode: &'static str,
}

impl Play {
    fn new(run: &Run) -> Self {
        Self {
            run: run.clone(),
            beats: Vec::new(),
            prompt: None,
            prompts: 0,
            calls: 0,
            agents: 0,
            shells: 0,
            messages: 0,
            model: MODEL,
            mode: "default",
        }
    }

    // ---- ids

    /// An id named after the session, how it started, a kind and a count.
    fn id(&self, kind: &str, count: u32) -> String {
        format!(
            "{}.{}.{kind}-{count}",
            self.run.session,
            self.run.start.label()
        )
    }

    /// A new `prompt_id`, for a prompt or a command, which the turn that runs takes from now on.
    fn next_prompt(&mut self) -> String {
        self.prompts += 1;
        let id = self.id("prompt", self.prompts);
        self.prompt = Some(id.clone());
        id
    }

    /// A new call of a tool.
    fn call(&mut self, tool: &'static str, input: Object, agent: Option<&Agent>) -> Call {
        self.calls += 1;
        Call {
            id: self.id("call", self.calls),
            tool,
            input,
            server: None,
            agent: agent.cloned(),
        }
    }

    /// A new shell command in the background.
    fn shell(&mut self, command: &'static str, description: &'static str) -> Shell {
        self.shells += 1;
        Shell {
            id: self.id("shell", self.shells),
            command,
            description,
        }
    }

    /// A new worker of the type `general-purpose`, or of the harness's own with an empty type.
    fn agent(&mut self, own: bool) -> Agent {
        self.agents += 1;
        Agent {
            id: self.id(if own { "own" } else { "worker" }, self.agents),
            kind: if own { "" } else { "general-purpose" }.to_owned(),
        }
    }

    // ---- beats

    fn fire(&mut self, fired: Fired) {
        self.beats.push(Beat::Fire(fired));
    }

    /// Points that the harness fires side by side, which arrive in the order in which it fired
    /// them, or the other way round where the run says [`Order::Reversed`].
    fn together(&mut self, fired: Vec<Fired>) {
        let mut arrival: Vec<usize> = (0..fired.len()).collect();
        if self.run.order == Order::Reversed {
            arrival.reverse();
        }
        self.beats.push(Beat::Together { fired, arrival });
    }

    /// An `Interrupt` and the points of the turn that the harness starts while its hook runs,
    /// which it fires side by side: they arrive in the order in which the harness fired them, or,
    /// where the run says [`Order::Reversed`], the points of the turn first in that order and the
    /// `Interrupt` after them (the module doc).
    fn interrupt_beside_turn(&mut self, stopped: Fired, turn: Vec<Fired>) {
        let mut fired = vec![stopped];
        fired.extend(turn);
        let mut arrival: Vec<usize> = (0..fired.len()).collect();
        if self.run.order == Order::Reversed {
            arrival.rotate_left(1);
        }
        self.beats.push(Beat::Together { fired, arrival });
    }

    /// A run of the status line, in an interactive session alone.
    fn status(&mut self, reading: &Reading, then: Then) {
        if !self.run.headless {
            let input = self.reading(reading);
            self.beats.push(Beat::Status { input, then });
        }
    }

    /// The start: `SessionStart` with the source that the flags give, and the first run of the
    /// status line in an interactive session.
    fn start(&mut self) {
        let fired = self.session_start(self.run.start.source());
        self.fire(fired);
        self.status(&Reading::first(), Then::Ran);
    }

    /// A prompt that begins a turn.
    fn prompt(&mut self, text: &str) {
        self.next_prompt();
        let fired = self.user_prompt(text);
        self.fire(fired);
    }

    /// The end of a turn: `Stop` and `MessageDisplay`, which the harness fires side by side, the
    /// end first in an interactive session and the message first in a headless one, as it was
    /// recorded.
    fn turn_ends(&mut self, background: &[Agent]) {
        self.turn_ends_beside(background, Vec::new());
    }

    /// The end of a turn, beside points that the harness fires at the same time and that it
    /// fired after it: those of a worker in the background.
    fn turn_ends_beside(&mut self, background: &[Agent], beside: Vec<Fired>) {
        let mut fired = self.ending(background.iter().map(Self::task).collect());
        fired.extend(beside);
        self.together(fired);
    }

    /// The points of the end of a turn, `Stop` with these tasks in the background and
    /// `MessageDisplay`, in the order in which the harness fires them side by side: the end
    /// first in an interactive session and the message first in a headless one.
    fn ending(&mut self, tasks: Vec<Json>) -> Vec<Fired> {
        let stop = self.stop_listing(tasks);
        let shown = self.message(true);
        if self.run.headless {
            vec![shown, stop]
        } else {
            vec![stop, shown]
        }
    }

    /// The session that the process runs from now on, with its own transcript and scratch
    /// folder beside those of the one before, and no `prompt_id` yet.
    fn becomes(&mut self, session: &str) {
        let transcript = Path::new(&self.run.transcript).with_file_name(format!("{session}.jsonl"));
        let scratchpad = Path::new(&self.run.scratchpad).with_file_name(session);
        self.run.transcript = transcript.display().to_string();
        self.run.scratchpad = scratchpad.display().to_string();
        self.run.session = session.to_owned();
        self.prompt = None;
    }

    /// A command of the person that ends the session with `reason` and starts another in the same
    /// process, `session`, with the source `source`: `/clear` or `/resume`.
    fn starts_again(&mut self, reason: &'static str, session: &str, source: &'static str) {
        self.next_prompt();
        let end = self.session_end(reason);
        self.fire(end);
        self.becomes(session);
        let start = self.session_start(source);
        self.fire(start);
        self.status(&Reading::first(), Then::Ran);
    }

    /// The end of the process: after the last turn in a headless session, by `/exit` in an
    /// interactive one.
    fn end(&mut self) {
        let fired = if self.run.headless {
            self.session_end("other")
        } else {
            self.next_prompt();
            self.session_end("prompt_input_exit")
        };
        self.fire(fired);
    }

    // ---- the inputs

    fn scratchpad(&self) -> &str {
        &self.run.scratchpad
    }

    /// The head of an input: the keys before its `hook_event_name`, and that name.
    fn head(&self, point: &str, form: Form, agent: Option<&Agent>) -> Object {
        let mut input = Object::new()
            .with("session_id", &self.run.session)
            .with("transcript_path", &self.run.transcript)
            .with("cwd", &self.run.cwd);
        if !self.run.headless {
            input.put("scratchpad_dir", self.scratchpad());
        }
        if let Some(prompt) = &self.prompt {
            input.put("prompt_id", prompt);
        }
        match form {
            Form::Bare => {}
            Form::Prompted => input.put("permission_mode", self.mode),
            Form::Tooled => {
                input.put("permission_mode", self.mode);
                if let Some(agent) = agent {
                    input.put("agent_id", &agent.id);
                    input.put("agent_type", &agent.kind);
                }
                input.put("effort", Object::new().with("level", "medium"));
                input.put("model", self.model.0);
                input.put(
                    "context_window",
                    Object::new().with("context_window_size", WINDOW),
                );
            }
            Form::Agent => {
                if let Some(agent) = agent {
                    input.put("agent_id", &agent.id);
                    input.put("agent_type", &agent.kind);
                }
            }
        }
        input.with("hook_event_name", point)
    }

    fn fired(point: &'static str, matched: Option<&str>, input: &Object) -> Fired {
        Fired {
            point,
            matched: matched.map(str::to_owned),
            input: input.text(),
        }
    }

    fn setup(&self) -> Fired {
        let input = self.head("Setup", Form::Bare, None).with("trigger", "init");
        Self::fired("Setup", Some("init"), &input)
    }

    fn session_start(&self, source: &'static str) -> Fired {
        let mut input = self
            .head("SessionStart", Form::Bare, None)
            .with("source", source);
        if matches!(source, "resume" | "fork") {
            input.put("seconds_since_last_response", 5400_u64);
            input.put("context_tokens", 18_000_u64);
            input.put("prompt_cache_likely_expired", true);
            input.put("estimated_cache_write_usd", 0.0225);
        }
        if !self.run.headless {
            input.put("model", self.model.0);
        }
        Self::fired("SessionStart", Some(source), &input)
    }

    fn session_end(&self, reason: &'static str) -> Fired {
        let input = self
            .head("SessionEnd", Form::Bare, None)
            .with("reason", reason);
        Self::fired("SessionEnd", Some(reason), &input)
    }

    fn user_prompt(&self, text: &str) -> Fired {
        let input = self
            .head("UserPromptSubmit", Form::Prompted, None)
            .with("prompt", text);
        Self::fired("UserPromptSubmit", None, &input)
    }

    fn expansion(&self, kind: &str, name: &str, prompt: &str) -> Fired {
        let input = self
            .head("UserPromptExpansion", Form::Prompted, None)
            .with("expansion_type", kind)
            .with("command_name", name)
            .with("command_args", "")
            .with("command_source", "projectSettings")
            .with("prompt", prompt);
        Self::fired("UserPromptExpansion", Some(name), &input)
    }

    fn server(input: &mut Object, call: &Call) {
        if let Some(server) = call.server {
            input.put(
                "mcp_server",
                Object::new().with("name", server).with("source", "dynamic"),
            );
        }
    }

    fn pre_tool(&self, call: &Call) -> Fired {
        let mut input = self
            .head("PreToolUse", Form::Tooled, call.agent.as_ref())
            .with("tool_name", call.tool)
            .with("tool_input", call.input.clone())
            .with("tool_use_id", &call.id);
        Self::server(&mut input, call);
        Self::fired("PreToolUse", Some(call.tool), &input)
    }

    fn permission_request(&self, call: &Call) -> Fired {
        let mut input = self
            .head("PermissionRequest", Form::Tooled, call.agent.as_ref())
            .with("tool_name", call.tool)
            .with("tool_input", call.input.clone());
        let suggestion = if call.tool == "Write" {
            Object::new()
                .with("type", "setMode")
                .with("mode", "acceptEdits")
                .with("destination", "session")
        } else {
            Object::new()
                .with("type", "addRules")
                .with(
                    "rules",
                    vec![Json::from(Object::new().with("toolName", call.tool))],
                )
                .with("behavior", "allow")
                .with("destination", "localSettings")
        };
        input.put("permission_suggestions", vec![Json::from(suggestion)]);
        Self::server(&mut input, call);
        Self::fired("PermissionRequest", Some(call.tool), &input)
    }

    fn post_tool(&self, call: &Call, response: impl Into<Json>, duration_ms: u64) -> Fired {
        let mut input = self
            .head("PostToolUse", Form::Tooled, call.agent.as_ref())
            .with("tool_name", call.tool)
            .with("tool_input", call.input.clone())
            .with("tool_response", response)
            .with("tool_use_id", &call.id)
            .with("duration_ms", duration_ms);
        Self::server(&mut input, call);
        Self::fired("PostToolUse", Some(call.tool), &input)
    }

    fn post_failure(&self, call: &Call, error: &str, interrupt: bool) -> Fired {
        let input = self
            .head("PostToolUseFailure", Form::Tooled, call.agent.as_ref())
            .with("tool_name", call.tool)
            .with("tool_input", call.input.clone())
            .with("tool_use_id", &call.id)
            .with("error", error)
            .with("is_interrupt", interrupt)
            .with("duration_ms", 180_u64);
        Self::fired("PostToolUseFailure", Some(call.tool), &input)
    }

    fn denied(&self, call: &Call, reason: &str) -> Fired {
        let input = self
            .head("PermissionDenied", Form::Tooled, call.agent.as_ref())
            .with("tool_name", call.tool)
            .with("tool_input", call.input.clone())
            .with("tool_use_id", &call.id)
            .with("reason", reason);
        Self::fired("PermissionDenied", Some(call.tool), &input)
    }

    /// `PostToolBatch` of calls of one agent, each with what the model got of it, as a string.
    fn tool_batch(&self, calls: &[(&Call, &str)]) -> Fired {
        let agent = calls.first().and_then(|(call, _)| call.agent.as_ref());
        let items = calls
            .iter()
            .map(|(call, response)| {
                Json::from(
                    Object::new()
                        .with("tool_name", call.tool)
                        .with("tool_input", call.input.clone())
                        .with("tool_use_id", &call.id)
                        .with("tool_response", *response),
                )
            })
            .collect::<Vec<_>>();
        let input = self
            .head("PostToolBatch", Form::Tooled, agent)
            .with("tool_calls", items);
        Self::fired("PostToolBatch", None, &input)
    }

    fn subagent_start(&self, agent: &Agent) -> Fired {
        let input = self.head("SubagentStart", Form::Agent, Some(agent));
        Self::fired("SubagentStart", Some(&agent.kind), &input)
    }

    /// A background task as `Stop` and `SubagentStop` list it.
    fn task(agent: &Agent) -> Json {
        Json::from(
            Object::new()
                .with("id", &agent.id)
                .with("type", "subagent")
                .with("status", "running")
                .with("description", "Look at the orders")
                .with("agent_type", &agent.kind),
        )
    }

    fn subagent_stop(&self, agent: &Agent, background: &[Agent]) -> Fired {
        let mut input = self
            .head("SubagentStop", Form::Tooled, Some(agent))
            .with("stop_hook_active", false)
            .with(
                "agent_transcript_path",
                Path::new(self.run.transcript.trim_end_matches(".jsonl"))
                    .join("subagents")
                    .join(format!("agent-{}.jsonl", agent.id))
                    .display()
                    .to_string(),
            );
        // An agent of the harness's own ends with no message of its own.
        if !agent.kind.is_empty() {
            input.put(
                "last_assistant_message",
                "The orders module keeps one list.",
            );
        }
        input.put(
            "background_tasks",
            background.iter().map(Self::task).collect::<Vec<_>>(),
        );
        input.put("session_crons", Vec::<Json>::new());
        Self::fired("SubagentStop", Some(&agent.kind), &input)
    }

    fn stop(&self, background: &[Agent]) -> Fired {
        self.stop_listing(background.iter().map(Self::task).collect())
    }

    /// `Stop`, with these tasks in the background.
    fn stop_listing(&self, tasks: Vec<Json>) -> Fired {
        let input = self
            .head("Stop", Form::Tooled, None)
            .with("stop_hook_active", false)
            .with("last_assistant_message", "Done.")
            .with("background_tasks", tasks)
            .with("session_crons", Vec::<Json>::new());
        Self::fired("Stop", None, &input)
    }

    /// A shell command in the background as `Stop` lists it, in the keys of release 2.1.347.
    fn shell_task(shell: &Shell) -> Json {
        Json::from(
            Object::new()
                .with("id", &shell.id)
                .with("type", "shell")
                .with("status", "running")
                .with("description", shell.description)
                .with("command", shell.command),
        )
    }

    fn stop_failure(&self, error: &str) -> Fired {
        let input = self
            .head("StopFailure", Form::Tooled, None)
            .with("error", error)
            .with("error_details", "The limit of the window was reached.")
            .with("last_assistant_message", "");
        Self::fired("StopFailure", Some(error), &input)
    }

    fn interrupt(&self, reason: &str) -> Fired {
        let input = self
            .head("Interrupt", Form::Tooled, None)
            .with("source", "user")
            .with("reason", reason)
            .with("via", "terminal");
        Self::fired("Interrupt", Some("user"), &input)
    }

    fn message(&mut self, last: bool) -> Fired {
        self.messages += 1;
        let input = self
            .head("MessageDisplay", Form::Bare, None)
            .with("turn_id", self.id("turn", self.prompts))
            .with("message_id", self.id("message", self.messages))
            .with("index", 0_u64)
            .with("final", last)
            .with("delta", "Done.");
        Self::fired("MessageDisplay", None, &input)
    }

    fn notification(&self, kind: &str, message: &str) -> Fired {
        let input = self
            .head("Notification", Form::Bare, None)
            .with("message", message)
            .with("notification_type", kind);
        Self::fired("Notification", Some(kind), &input)
    }

    fn skill_shell(&mut self, invoked_by: &str) -> Fired {
        self.calls += 1;
        let input = self
            .head("PreSkillShellCommand", Form::Tooled, None)
            .with("tool_name", "Bash")
            .with(
                "tool_input",
                Object::new().with("command", "git status --short"),
            )
            .with("tool_use_id", self.id("call", self.calls))
            .with("command_name", "tidy")
            .with("command_source", "projectSettings")
            .with("invoked_by", invoked_by);
        Self::fired("PreSkillShellCommand", Some("Bash"), &input)
    }

    fn compact(&self, point: &'static str) -> Fired {
        let mut input = self.head(point, Form::Bare, None).with("trigger", "manual");
        if point == "PreCompact" {
            input.put("custom_instructions", null());
        } else {
            input.put("compact_summary", "The shop's readme was tidied.");
        }
        Self::fired(point, Some("manual"), &input)
    }

    fn model_switch(&self, point: &'static str, source: &str) -> Fired {
        let input = self
            .head(point, Form::Bare, None)
            .with("from_model", MODEL.0)
            .with("to_model", SWITCHED.0)
            .with("requested_model", SWITCHED.2)
            .with("source", source)
            .with("context_tokens", 18_000_u64)
            .with("prompt_cache_warm", true)
            .with("cache_ttl", "5m")
            .with("estimated_cache_write_usd", 0.0675)
            .with("pricing", "standard");
        Self::fired(point, Some(SWITCHED.0), &input)
    }

    /// The input of one run of the status line.
    fn reading(&self, reading: &Reading) -> String {
        let mut input = Object::new()
            .with("session_id", &self.run.session)
            .with("transcript_path", &self.run.transcript)
            .with("cwd", &self.run.cwd)
            .with("scratchpad_dir", self.scratchpad());
        if reading.prompted
            && let Some(prompt) = &self.prompt
        {
            input.put("prompt_id", prompt);
        }
        input.put("effort", Object::new().with("level", "medium"));
        if reading.prompted {
            input.put("session_name", "Tidy the readme");
        }
        input.put(
            "model",
            Object::new()
                .with("id", self.model.0)
                .with("display_name", self.model.1),
        );
        input.put(
            "workspace",
            Object::new()
                .with("current_dir", &self.run.cwd)
                .with("project_dir", &self.run.cwd)
                .with("added_dirs", Vec::<Json>::new()),
        );
        input.put("version", RELEASE);
        input.put("output_style", Object::new().with("name", "default"));
        input.put(
            "cost",
            Object::new()
                .with("total_cost_usd", reading.cost)
                .with("total_duration_ms", 7300_u64)
                .with("total_api_duration_ms", 2100_u64)
                .with("total_lines_added", 0_u64)
                .with("total_lines_removed", 0_u64),
        );
        let usage = |input: u64, output: u64, write: u64, read: u64| {
            Object::new()
                .with("input_tokens", input)
                .with("output_tokens", output)
                .with("cache_creation_input_tokens", write)
                .with("cache_read_input_tokens", read)
        };
        let (current, used, remaining) = match reading.usage {
            Usage::None => (null(), null(), null()),
            Usage::Zeros => (
                Json::from(usage(0, 0, 0, 0)),
                Json::from(0_u64),
                Json::from(100_u64),
            ),
            Usage::Some => (
                Json::from(usage(1200, 300, 2000, 15_000)),
                Json::from(9_u64),
                Json::from(91_u64),
            ),
        };
        input.put(
            "context_window",
            Object::new()
                .with("total_input_tokens", 18_200_u64)
                .with("total_output_tokens", 300_u64)
                .with("context_window_size", WINDOW)
                .with("current_usage", current)
                .with("used_percentage", used)
                .with("remaining_percentage", remaining),
        );
        input.put("exceeds_200k_tokens", false);
        if reading.cache {
            input.put(
                "prompt_cache",
                Object::new()
                    .with("warm", true)
                    .with("caching_observed", true)
                    .with("ttl", "5m")
                    .with("expires_at", 1_894_003_500_u64)
                    .with("requests", 2_u64)
                    .with("misses", 0_u64)
                    .with("expected_rebuilds", 0_u64)
                    .with("hit_ratio", 0.5)
                    .with("cache_write_tokens", 2000_u64)
                    .with("miss_recache_tokens", 0_u64)
                    .with("last_miss_at", null())
                    .with("last_miss_cause", null())
                    .with("miss_causes", Object::new())
                    .with("recache_tokens_if_cold", 17_000_u64),
            );
        }
        input.put("fast_mode", false);
        input.put("thinking", Object::new().with("enabled", true));
        if let Some(limits) = &reading.limits {
            let mut windows = Object::new();
            for (window, used, resets_at) in limits {
                windows.put(
                    window,
                    Object::new()
                        .with("used_percentage", *used)
                        .with("resets_at", *resets_at),
                );
            }
            input.put("rate_limits", windows);
        }
        input.text()
    }

    // ---- the tools of the cases

    fn read(&self) -> Object {
        Object::new().with("file_path", format!("{}/README.md", self.run.cwd))
    }

    fn read_response(&self) -> Object {
        Object::new().with("type", "text").with(
            "file",
            Object::new()
                .with("filePath", format!("{}/README.md", self.run.cwd))
                .with("content", "# The shop\n")
                .with("numLines", 1_u64)
                .with("startLine", 1_u64)
                .with("totalLines", 1_u64),
        )
    }

    fn write_input(&self) -> Object {
        Object::new()
            .with("file_path", format!("{}/notes.md", self.run.cwd))
            .with("content", "A note on the orders.\n")
    }

    fn write_response(&self) -> Object {
        Object::new()
            .with("type", "create")
            .with("filePath", format!("{}/notes.md", self.run.cwd))
            .with("content", "A note on the orders.\n")
            .with("structuredPatch", Vec::<Json>::new())
            .with("originalFile", null())
            .with("userModified", false)
    }

    fn bash(command: &str) -> Object {
        Object::new()
            .with("command", command)
            .with("description", "Run the tests of the shop")
    }

    /// What the model gives `Bash` for a command in the background.
    fn bash_background(shell: &Shell) -> Object {
        Object::new()
            .with("command", shell.command)
            .with("description", shell.description)
            .with("run_in_background", true)
    }

    /// The answer to the launch of a command in the background, which `PostToolUse` gives at
    /// the launch, before the `Stop` of its turn, as release 2.1.347 was recorded to.
    fn shell_launched(shell: &Shell) -> Object {
        Object::new()
            .with("stdout", "")
            .with("stderr", "")
            .with("interrupted", false)
            .with("isImage", false)
            .with("noOutputExpected", false)
            .with("backgroundTaskId", &shell.id)
            .with("backgroundOutputPath", format!("{}.output", shell.id))
    }

    fn bash_response() -> Object {
        Object::new()
            .with("stdout", "test result: ok\n")
            .with("stderr", "")
            .with("interrupted", false)
            .with("isImage", false)
            .with("noOutputExpected", false)
    }

    /// What the model gives `Agent`: the recorded launch of a worker that the session waits for
    /// says `run_in_background` with `false`, and the launches in the background say nothing of
    /// it.
    fn agent_input(background: bool) -> Object {
        let input = Object::new()
            .with("description", "Look at the orders")
            .with("prompt", "Read the orders module and say what it keeps.")
            .with("subagent_type", "general-purpose");
        if background {
            input
        } else {
            input.with("run_in_background", false)
        }
    }

    fn launched(worker: &Agent) -> Object {
        Object::new()
            .with("isAsync", true)
            .with("status", "async_launched")
            .with("agentId", &worker.id)
            .with("description", "Look at the orders")
            .with("resolvedModel", MODEL.0)
            .with("prompt", "Read the orders module and say what it keeps.")
            .with("outputFile", format!("{}.output", worker.id))
            .with("canReadOutputFile", true)
            .with("canContinueAgent", true)
    }

    fn completed(worker: &Agent) -> Object {
        Object::new()
            .with("status", "completed")
            .with("prompt", "Read the orders module and say what it keeps.")
            .with("agentId", &worker.id)
            .with("agentType", &worker.kind)
            .with(
                "content",
                vec![Json::from(
                    Object::new()
                        .with("type", "text")
                        .with("text", "The orders module keeps one list."),
                )],
            )
            .with("resolvedModel", MODEL.0)
            .with("totalDurationMs", 9000_u64)
            .with("totalTokens", 24_000_u64)
            .with("totalToolUseCount", 1_u64)
            .with("canContinueAgent", true)
    }

    /// The points of a worker that reads one file: its call, its end and its batch.
    fn worker_reads(&mut self, worker: &Agent) -> [Fired; 3] {
        let input = self.read();
        let read = self.call("Read", input, Some(worker));
        let response = self.read_response();
        [
            self.pre_tool(&read),
            self.post_tool(&read, response, 12),
            self.tool_batch(&[(&read, "# The shop")]),
        ]
    }

    /// A report of a worker in the background, as the harness gives it to the session.
    fn report(worker: &Agent) -> String {
        format!(
            "<task-notification>\n<task-id>{}</task-id>\n<status>completed</status>\n<summary>The worker looked at the orders.</summary>\n</task-notification>",
            worker.id
        )
    }

    /// The notification of a command in the background that ended, as the harness gives it to
    /// the session in a turn of its own.
    fn notice(shell: &Shell) -> String {
        format!(
            "<task-notification>\n<task-id>{}</task-id>\n<status>completed</status>\n<summary>The command in the background ended.</summary>\n</task-notification>",
            shell.id
        )
    }

    // ---- the cases

    fn prompted(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        self.end();
    }

    fn closed_at_once(&mut self) {
        let start = self.session_start(self.run.start.source());
        self.fire(start);
        let end = self.session_end("other");
        self.fire(end);
    }

    fn init_only(&mut self) {
        let setup = self.setup();
        self.fire(setup);
        let start = self.session_start(self.run.start.source());
        self.fire(start);
        let end = self.session_end("other");
        self.fire(end);
    }

    fn exit(&mut self) {
        self.start();
        self.next_prompt();
        let end = self.session_end("prompt_input_exit");
        self.fire(end);
    }

    fn clear(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        let session = format!("{}.cleared", self.run.session);
        self.starts_again("clear", &session, "clear");
        self.prompt("Say what the shop sells, once more.");
        self.turn_ends(&[]);
        self.end();
    }

    fn switched(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        let session = format!("{}.earlier", self.run.session);
        self.starts_again("resume", &session, "resume");
        self.prompt("Go on with the readme.");
        self.turn_ends(&[]);
        self.end();
    }

    fn logout(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        self.next_prompt();
        let end = self.session_end("logout");
        self.fire(end);
    }

    /// A turn that runs a command that sleeps.
    fn sleeps(&mut self) {
        self.start();
        self.prompt("Wait for the build.");
        let call = self.call("Bash", Self::bash("sleep 600"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
    }

    fn tree_ended(&mut self) {
        self.sleeps();
        self.beats.push(Beat::Gone);
    }

    fn terminal_closed(&mut self) {
        self.sleeps();
        let end = self.session_end("other");
        self.fire(end);
    }

    fn worker_waited(&mut self) {
        self.start();
        self.prompt("Ask a worker what the orders module keeps, and wait for it.");
        let worker = self.agent(false);
        let launch = self.call("Agent", Self::agent_input(false), None);
        let pre = self.pre_tool(&launch);
        self.fire(pre);
        let start = self.subagent_start(&worker);
        self.fire(start);
        for fired in self.worker_reads(&worker) {
            self.fire(fired);
        }
        let stop = self.subagent_stop(&worker, &[]);
        self.fire(stop);
        let done = self.post_tool(&launch, Self::completed(&worker), 9100);
        self.fire(done);
        let batch = self.tool_batch(&[(&launch, "The orders module keeps one list.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    /// The launch of a worker in the background in the turn that runs: the call of `Agent`, and
    /// its end and the start of the worker side by side, then the batch.
    fn launch(&mut self) -> Agent {
        let worker = self.agent(false);
        let launch = self.call("Agent", Self::agent_input(true), None);
        let pre = self.pre_tool(&launch);
        self.fire(pre);
        let launched = self.post_tool(&launch, Self::launched(&worker), 40);
        let start = self.subagent_start(&worker);
        self.together(vec![launched, start]);
        let batch = self.tool_batch(&[(&launch, "The worker was launched.")]);
        self.fire(batch);
        worker
    }

    fn worker_background(&mut self) {
        self.start();
        self.prompt("Ask a worker in the background what the orders module keeps.");
        let worker = self.launch();
        let [pre, post, batch] = self.worker_reads(&worker);
        self.turn_ends_beside(std::slice::from_ref(&worker), vec![pre]);
        self.fire(post);
        self.fire(batch);
        let stopped = self.subagent_stop(&worker, std::slice::from_ref(&worker));
        self.fire(stopped);
        self.prompt(&Self::report(&worker));
        self.turn_ends(&[]);
        self.end();
    }

    fn worker_background_in_turn(&mut self) {
        self.start();
        self.prompt("Ask a worker in the background what the orders module keeps.");
        let worker = self.launch();
        self.turn_ends(std::slice::from_ref(&worker));
        self.prompt("Meanwhile, run the tests.");
        let tests = self.call("Bash", Self::bash("cargo test"), None);
        let pre = self.pre_tool(&tests);
        self.fire(pre);
        for fired in self.worker_reads(&worker) {
            self.fire(fired);
        }
        let stopped = self.subagent_stop(&worker, std::slice::from_ref(&worker));
        self.fire(stopped);
        // The report comes while the turn runs, under its `prompt_id`.
        let report = self.user_prompt(&Self::report(&worker));
        self.fire(report);
        let post = self.post_tool(&tests, Self::bash_response(), 21_000);
        self.fire(post);
        let batch = self.tool_batch(&[(&tests, "test result: ok")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    /// A compaction by `/compact`, with the `SubagentStop` of the harness's own agent that
    /// summarises.
    fn compacts(&mut self) {
        self.next_prompt();
        let pre = self.compact("PreCompact");
        self.fire(pre);
        let own = self.agent(true);
        let stopped = self.subagent_stop(&own, &[]);
        self.fire(stopped);
        let start = self.session_start("compact");
        self.fire(start);
        let post = self.compact("PostCompact");
        self.fire(post);
    }

    fn own_agents(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        let own = self.agent(true);
        let stopped = self.subagent_stop(&own, &[]);
        self.fire(stopped);
        self.compacts();
        self.end();
    }

    fn typed_while_running(&mut self) {
        self.start();
        self.prompt("Run the tests of the shop.");
        let call = self.call("Bash", Self::bash("cargo test"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        self.fire(asked);
        let typed = self.user_prompt("Then say how long they took.");
        self.fire(typed);
        let post = self.post_tool(&call, Self::bash_response(), 21_000);
        self.fire(post);
        let batch = self.tool_batch(&[(&call, "test result: ok")]);
        self.fire(batch);
        let first = self.message(false);
        self.fire(first);
        let last = self.message(true);
        self.fire(last);
        let stop = self.stop(&[]);
        self.fire(stop);
        self.end();
    }

    fn allowed(&mut self) {
        self.start();
        self.prompt("Write a note on the orders.");
        let input = self.write_input();
        let call = self.call("Write", input, None);
        let pre = self.pre_tool(&call);
        let asked = self.permission_request(&call);
        self.together(vec![pre, asked]);
        let shown = self.notification(
            "permission_prompt",
            "Claude needs your permission to use Write",
        );
        self.fire(shown);
        let response = self.write_response();
        let post = self.post_tool(&call, response, 30);
        let batch = self.tool_batch(&[(&call, "The file was written.")]);
        self.together(vec![post, batch]);
        self.turn_ends(&[]);
        self.end();
    }

    fn allowed_by_hook(&mut self) {
        self.start();
        self.prompt("Run the tests of the shop.");
        let call = self.call("Bash", Self::bash("cargo test"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        let post = self.post_tool(&call, Self::bash_response(), 21_000);
        self.together(vec![asked, post]);
        let batch = self.tool_batch(&[(&call, "test result: ok")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn refused_by_person(&mut self) {
        self.start();
        self.prompt("Write a note on the orders.");
        let input = self.write_input();
        let call = self.call("Write", input, None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        let refused = self.interrupt("permission_denied");
        self.together(vec![asked, refused]);
        self.end();
    }

    fn refused_unasked(&mut self) {
        self.start();
        self.prompt("Write a note on the orders.");
        let input = self.write_input();
        let call = self.call("Write", input, None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        self.fire(asked);
        let batch = self.tool_batch(&[(
            &call,
            "Claude requested permissions to use Write, but you haven't granted it yet.",
        )]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn refused_auto(&mut self) {
        self.mode = "auto";
        self.start();
        self.prompt("Clean the build folder.");
        let call = self.call("Bash", Self::bash("rm -r target"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let denied = self.denied(&call, "The command removes files outside the task.");
        self.fire(denied);
        let batch = self.tool_batch(&[(&call, "The call was denied.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn refused_by_rule(&mut self) {
        self.start();
        self.prompt("Push the branch.");
        let call = self.call("Bash", Self::bash("git push"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let batch = self.tool_batch(&[(
            &call,
            "Permission to use Bash with command git push has been denied.",
        )]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn interrupted(&mut self) {
        self.start();
        self.prompt("Run the slow tests.");
        let call = self.call("Bash", Self::bash("cargo test -- --ignored"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        self.fire(asked);
        let stopped = self.interrupt("stop");
        self.fire(stopped);
        self.end();
    }

    /// The interrupt stops the session's own call, which asked nothing, and leaves the call of the
    /// worker in the background, which ends after it, and the worker with it.
    fn interrupted_beside_worker(&mut self) {
        self.start();
        self.prompt("Ask a worker in the background to read the orders, and run the slow tests.");
        let worker = self.launch();
        let [read, read_ends, read_batch] = self.worker_reads(&worker);
        self.fire(read);
        let tests = self.call("Bash", Self::bash("cargo test -- --ignored"), None);
        let pre = self.pre_tool(&tests);
        self.fire(pre);
        let stopped = self.interrupt("stop");
        self.fire(stopped);
        self.fire(read_ends);
        self.fire(read_batch);
        let ended = self.subagent_stop(&worker, std::slice::from_ref(&worker));
        self.fire(ended);
        self.prompt(&Self::report(&worker));
        self.turn_ends(&[]);
        self.end();
    }

    /// A command in the background, launched in a turn of its own whose `Stop` names it, and a
    /// next turn whose slow call asked and that the person allowed, which no point says. The
    /// command ends while that call runs, and the harness holds its notification for the end of
    /// the turn. Gives the `Interrupt` of the call and the `UserPromptSubmit` of the
    /// notification's turn, with its own `prompt_id`, which the case fires.
    fn notified_while_running(&mut self) -> (Fired, Fired) {
        self.start();
        self.prompt("Build the shop in the background.");
        let shell = self.shell("cargo build --release", "Build the shop");
        let launch = self.call("Bash", Self::bash_background(&shell), None);
        let pre = self.pre_tool(&launch);
        self.fire(pre);
        let asked = self.permission_request(&launch);
        self.fire(asked);
        let launched = self.post_tool(&launch, Self::shell_launched(&shell), 80);
        self.fire(launched);
        let batch = self.tool_batch(&[(&launch, "The command runs in the background.")]);
        self.fire(batch);
        let ends = self.ending(vec![Self::shell_task(&shell)]);
        self.together(ends);
        self.prompt("Run the slow tests.");
        let tests = self.call("Bash", Self::bash("cargo test -- --ignored"), None);
        let pre = self.pre_tool(&tests);
        self.fire(pre);
        let asked = self.permission_request(&tests);
        self.fire(asked);
        let stopped = self.interrupt("stop");
        self.next_prompt();
        let notified = self.user_prompt(&Self::notice(&shell));
        (stopped, notified)
    }

    fn interrupted_then_notified(&mut self) {
        let (stopped, notified) = self.notified_while_running();
        self.together(vec![stopped, notified]);
        self.turn_ends(&[]);
        self.end();
    }

    fn interrupted_beside_next_turn(&mut self) {
        let (stopped, notified) = self.notified_while_running();
        let mut turn = vec![notified];
        turn.extend(self.ending(Vec::new()));
        self.interrupt_beside_turn(stopped, turn);
        self.end();
    }

    /// A call of `WebSearch`, with the keys of its input and of its answer as the recording of
    /// release 2.1.347 holds them. The recording scrubbed the keys inside a result of the search,
    /// so those of the case are invented.
    fn web_search(&mut self) {
        self.start();
        self.prompt("Find who supplies the shop.");
        let query = "suppliers of the shop";
        let call = self.call(
            "WebSearch",
            Object::new().with("query", query).with("mode", "standard"),
            None,
        );
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        self.fire(asked);
        let page = Object::new()
            .with("title", "The suppliers of the shop")
            .with("url", "https://shop.example/suppliers");
        let found = Object::new()
            .with("query", query)
            .with(
                "results",
                vec![
                    Json::from(
                        Object::new()
                            .with("tool_use_id", format!("{}.search", call.id))
                            .with("content", vec![Json::from(page)]),
                    ),
                    Json::from("The shop buys from two suppliers."),
                ],
            )
            .with("durationSeconds", 4.2)
            .with("searchCount", 1_u64);
        let post = self.post_tool(&call, found, 4200);
        self.fire(post);
        let batch = self.tool_batch(&[(&call, "The shop buys from two suppliers.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn failed(&mut self) {
        self.start();
        self.prompt("Read the notes.");
        let call = self.call(
            "Read",
            Object::new().with("file_path", format!("{}/missing.md", self.run.cwd)),
            None,
        );
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let failed = self.post_failure(&call, "File does not exist.", false);
        self.fire(failed);
        let batch = self.tool_batch(&[(&call, "File does not exist.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn aborted(&mut self) {
        self.start();
        self.prompt("Run the tests of the shop.");
        let call = self.call("Bash", Self::bash("cargo test"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let aborted = self.post_failure(&call, "The command was aborted.", true);
        self.fire(aborted);
        let batch = self.tool_batch(&[(&call, "The command was aborted.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn batch(&mut self) {
        self.start();
        self.prompt("Read the readme and run the tests.");
        let input = self.read();
        let read = self.call("Read", input, None);
        let tests = self.call("Bash", Self::bash("cargo test"), None);
        let pre_read = self.pre_tool(&read);
        self.fire(pre_read);
        let pre_tests = self.pre_tool(&tests);
        self.fire(pre_tests);
        let response = self.read_response();
        let post_read = self.post_tool(&read, response, 12);
        self.fire(post_read);
        let asked = self.permission_request(&tests);
        self.fire(asked);
        let post_tests = self.post_tool(&tests, Self::bash_response(), 21_000);
        self.fire(post_tests);
        let batch = self.tool_batch(&[(&read, "# The shop"), (&tests, "test result: ok")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn connector(&mut self) {
        self.start();
        self.prompt("Append a note to the notes server.");
        let search = self.call(
            "ToolSearch",
            Object::new()
                .with("query", "notes")
                .with("max_results", 5_u64),
            None,
        );
        let pre = self.pre_tool(&search);
        self.fire(pre);
        let found = Object::new()
            .with("matches", vec![Json::from("mcp__notes__append")])
            .with("query", "notes")
            .with("total_deferred_tools", 3_u64);
        let post = self.post_tool(&search, found, 8);
        self.fire(post);
        let batch = self.tool_batch(&[(&search, "mcp__notes__append")]);
        self.fire(batch);
        let mut append = self.call(
            "mcp__notes__append",
            Object::new().with("entry", "A note on the orders."),
            None,
        );
        append.server = Some("notes");
        let pre = self.pre_tool(&append);
        self.fire(pre);
        let asked = self.permission_request(&append);
        self.fire(asked);
        let response = vec![Json::from(
            Object::new().with("type", "text").with("text", "Appended."),
        )];
        let post = self.post_tool(&append, response, 60);
        self.fire(post);
        let batch = self.tool_batch(&[(&append, "Appended.")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn skill_call(&mut self) -> Call {
        self.start();
        self.prompt("Tidy the readme.");
        let call = self.call("Skill", Object::new().with("skill", "tidy"), None);
        let pre = self.pre_tool(&call);
        self.fire(pre);
        let asked = self.permission_request(&call);
        self.fire(asked);
        call
    }

    fn skill_by_model(&mut self) {
        let call = self.skill_call();
        let shell = self.skill_shell("claude");
        self.fire(shell);
        let loaded = Object::new()
            .with("success", true)
            .with("commandName", "tidy")
            .with("allowedTools", vec![Json::from("Bash")]);
        let post = self.post_tool(&call, loaded, 15);
        self.fire(post);
        let batch = self.tool_batch(&[(&call, "Launching skill: tidy")]);
        self.fire(batch);
        self.turn_ends(&[]);
        self.end();
    }

    fn skill_refused(&mut self) {
        self.skill_call();
        let refused = self.interrupt("permission_denied");
        self.fire(refused);
        self.end();
    }

    fn skill_typed(&mut self) {
        self.start();
        self.prompt("/tidy");
        let expanded = self.expansion("slash_command", "tidy", "/tidy");
        self.fire(expanded);
        let shell = self.skill_shell("user");
        self.fire(shell);
        self.turn_ends(&[]);
        self.prompt("/mcp__notes__summary");
        let expanded = self.expansion("mcp_prompt", "mcp__notes__summary", "/mcp__notes__summary");
        self.fire(expanded);
        self.turn_ends(&[]);
        self.end();
    }

    fn compaction(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        self.turn_ends(&[]);
        self.compacts();
        self.end();
    }

    fn switches_model(&mut self) {
        self.start();
        self.next_prompt();
        let source = if self.run.headless {
            "command"
        } else {
            "picker"
        };
        let before = self.model_switch("PreModelSwitch", source);
        self.fire(before);
        let after = self.model_switch("PostModelSwitch", source);
        self.fire(after);
        self.model = (SWITCHED.0, SWITCHED.1);
        let reading = Reading {
            prompted: true,
            ..Reading::first()
        };
        self.status(&reading, Then::Ran);
        self.status(&reading, Then::Ran);
        self.end();
    }

    fn service_error(&mut self) {
        self.start();
        self.prompt("Say what the shop sells.");
        let failed = self.stop_failure("rate_limit");
        self.fire(failed);
        self.end();
    }

    fn status_readings(&mut self) {
        self.start();
        let windows = vec![
            ("five_hour", 12.0, FIVE_HOUR_RESETS),
            ("seven_day", 31.0, SEVEN_DAY_RESETS),
        ];
        let mut reading = Reading {
            limits: Some(windows),
            ..Reading::first()
        };
        self.status(&reading, Then::Ran);
        self.prompt("Say what the shop sells.");
        reading.prompted = true;
        self.status(&reading, Then::Ran);
        self.turn_ends(&[]);
        reading.usage = Usage::Some;
        reading.cache = true;
        reading.cost = 0.0123;
        self.status(&reading, Then::Ran);
        self.compacts();
        reading.usage = Usage::Zeros;
        self.status(&reading, Then::Ran);
        // The five-hour window reset, and the harness drops it; the spending limit is past the
        // whole.
        reading.limits = Some(vec![
            ("seven_day", 32.0, SEVEN_DAY_RESETS),
            ("spend_limit", 112.5, SPEND_RESETS),
        ]);
        self.status(&reading, Then::Ran);
        // An update held back by the next, which alone runs, and a run cancelled in flight by an
        // update that runs after it.
        reading.cost = 0.0124;
        self.status(&reading, Then::Soon);
        reading.cost = 0.0125;
        self.status(&reading, Then::Started);
        reading.cost = 0.0126;
        self.status(&reading, Then::Ran);
        self.end();
    }

    fn trust(&mut self) {
        if !self.run.headless {
            self.beats.push(Beat::Trust);
        }
        self.start();
        self.end();
    }

    fn teardown(&mut self) {
        self.start();
        self.prompt("Read the readme.");
        let input = self.read();
        let read = self.call("Read", input, None);
        let pre = self.pre_tool(&read);
        self.fire(pre);
        let response = self.read_response();
        let post = self.post_tool(&read, response, 12);
        self.fire(post);
        let batch = self.tool_batch(&[(&read, "# The shop")]);
        self.fire(batch);
        self.turn_ends(&[]);
        if self.run.headless {
            self.beats.push(Beat::Teardown);
        }
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value;

    use super::*;

    fn run(headless: bool) -> Run {
        Run::at(
            "s1",
            Start::New,
            headless,
            "/work/shop",
            "/home/dev/.claude",
        )
    }

    fn read(fired: &Fired) -> Value {
        serde_json::from_str(&fired.input)
            .unwrap_or_else(|error| panic!("{} is no JSON: {error}", fired.input))
    }

    fn prompt_id(input: &Value) -> &str {
        input["prompt_id"].as_str().unwrap_or("")
    }

    /// The keys of an input at its top, in their order.
    fn keys(input: &str) -> Vec<String> {
        let value: Value = serde_json::from_str(input).unwrap_or_default();
        let Value::Object(map) = value else {
            return Vec::new();
        };
        // The order is read from the text, since the map sorts its keys.
        let mut keyed: Vec<(usize, String)> = map
            .keys()
            .filter_map(|key| {
                input
                    .find(&format!("{}:", Value::String(key.clone())))
                    .map(|at| (at, key.clone()))
            })
            .collect();
        keyed.sort();
        keyed.into_iter().map(|(_, key)| key).collect()
    }

    #[test]
    fn every_case_has_a_name_that_names_it_and_ends_its_session() {
        let mut names = BTreeSet::new();
        for case in Case::all() {
            assert_eq!(Case::named(case.name()), Some(case));
            assert!(names.insert(case.name()), "{} twice", case.name());
            for headless in [false, true] {
                let points = case.points(&run(headless));
                assert!(!points.is_empty(), "{} says nothing", case.name());
                // The session is the run's until a `/clear` or a `/resume` ends it, and the next
                // is another.
                let mut session = Value::from("s1");
                let mut ended = false;
                for fired in &points {
                    let input = read(fired);
                    assert_eq!(input["hook_event_name"], fired.point, "{}", case.name());
                    if ended {
                        assert_ne!(input["session_id"], session, "{}", case.name());
                        session = input["session_id"].clone();
                    }
                    assert_eq!(input["session_id"], session, "{}", case.name());
                    ended = fired.point == "SessionEnd"
                        && matches!(input["reason"].as_str(), Some("clear" | "resume"));
                    assert_eq!(
                        input.get("scratchpad_dir").is_some(),
                        !headless,
                        "{}: {}",
                        case.name(),
                        fired.input
                    );
                }
            }
        }
        assert_eq!(names.len(), NAMES.len());
    }

    /// The keys at the top of each kind of input stand in the order of the recording of release
    /// 2.1.346.
    #[test]
    fn the_keys_of_each_point_stand_in_the_recorded_order() {
        let head = ["session_id", "transcript_path", "cwd", "scratchpad_dir"];
        let tooled = |rest: &[&str]| -> Vec<String> {
            head.iter()
                .chain(&[
                    "prompt_id",
                    "permission_mode",
                    "effort",
                    "model",
                    "context_window",
                ])
                .chain(rest)
                .map(|key| (*key).to_owned())
                .collect()
        };
        let mut seen = std::collections::BTreeMap::new();
        for case in Case::all() {
            // The session's own agent, but at the points of a worker: the tools of a worker are
            // held below.
            for fired in case.points(&run(false)) {
                if fired.point.starts_with("Subagent") || !fired.input.contains("\"agent_id\"") {
                    seen.entry(fired.point)
                        .or_insert_with(|| keys(&fired.input));
                }
            }
        }
        assert_eq!(
            seen["PreToolUse"],
            tooled(&["hook_event_name", "tool_name", "tool_input", "tool_use_id"])
        );
        assert_eq!(
            seen["PostToolUse"],
            tooled(&[
                "hook_event_name",
                "tool_name",
                "tool_input",
                "tool_response",
                "tool_use_id",
                "duration_ms"
            ])
        );
        assert_eq!(
            seen["Stop"],
            tooled(&[
                "hook_event_name",
                "stop_hook_active",
                "last_assistant_message",
                "background_tasks",
                "session_crons"
            ])
        );
        assert_eq!(
            seen["UserPromptSubmit"],
            [
                "session_id",
                "transcript_path",
                "cwd",
                "scratchpad_dir",
                "prompt_id",
                "permission_mode",
                "hook_event_name",
                "prompt"
            ]
        );
        assert_eq!(
            seen["SessionStart"],
            [
                "session_id",
                "transcript_path",
                "cwd",
                "scratchpad_dir",
                "hook_event_name",
                "source",
                "model"
            ]
        );
        assert_eq!(
            seen["SubagentStart"],
            [
                "session_id",
                "transcript_path",
                "cwd",
                "scratchpad_dir",
                "prompt_id",
                "agent_id",
                "agent_type",
                "hook_event_name"
            ]
        );
        let bare = |rest: &[&str]| -> Vec<String> {
            head.iter()
                .chain(&["prompt_id"])
                .chain(rest)
                .map(|key| (*key).to_owned())
                .collect()
        };
        let more = [
            (
                "PermissionRequest",
                tooled(&[
                    "hook_event_name",
                    "tool_name",
                    "tool_input",
                    "permission_suggestions",
                ]),
            ),
            (
                "PostToolUseFailure",
                tooled(&[
                    "hook_event_name",
                    "tool_name",
                    "tool_input",
                    "tool_use_id",
                    "error",
                    "is_interrupt",
                    "duration_ms",
                ]),
            ),
            ("PostToolBatch", tooled(&["hook_event_name", "tool_calls"])),
            (
                "Interrupt",
                tooled(&["hook_event_name", "source", "reason", "via"]),
            ),
            (
                "PreSkillShellCommand",
                tooled(&[
                    "hook_event_name",
                    "tool_name",
                    "tool_input",
                    "tool_use_id",
                    "command_name",
                    "command_source",
                    "invoked_by",
                ]),
            ),
            (
                "MessageDisplay",
                bare(&[
                    "hook_event_name",
                    "turn_id",
                    "message_id",
                    "index",
                    "final",
                    "delta",
                ]),
            ),
            (
                "Notification",
                bare(&["hook_event_name", "message", "notification_type"]),
            ),
            (
                "PreCompact",
                bare(&["hook_event_name", "trigger", "custom_instructions"]),
            ),
            (
                "PostCompact",
                bare(&["hook_event_name", "trigger", "compact_summary"]),
            ),
            (
                "UserPromptExpansion",
                bare(&[
                    "permission_mode",
                    "hook_event_name",
                    "expansion_type",
                    "command_name",
                    "command_args",
                    "command_source",
                    "prompt",
                ]),
            ),
            (
                "PreModelSwitch",
                bare(&[
                    "hook_event_name",
                    "from_model",
                    "to_model",
                    "requested_model",
                    "source",
                    "context_tokens",
                    "prompt_cache_warm",
                    "cache_ttl",
                    "estimated_cache_write_usd",
                    "pricing",
                ]),
            ),
            ("SessionEnd", bare(&["hook_event_name", "reason"])),
        ];
        for (point, expected) in more {
            assert_eq!(seen[point], expected, "{point}");
        }
        let worker_stop = Case::WorkerWaited
            .points(&run(true))
            .into_iter()
            .find(|fired| fired.point == "SubagentStop")
            .map(|fired| keys(&fired.input))
            .unwrap_or_default();
        assert_eq!(
            worker_stop,
            [
                "session_id",
                "transcript_path",
                "cwd",
                "prompt_id",
                "permission_mode",
                "agent_id",
                "agent_type",
                "effort",
                "model",
                "context_window",
                "hook_event_name",
                "stop_hook_active",
                "agent_transcript_path",
                "last_assistant_message",
                "background_tasks",
                "session_crons"
            ]
        );
    }

    #[test]
    fn a_clear_and_a_resume_start_another_session_in_the_process_and_a_logout_ends_it() {
        for (case, reason, session) in [
            (Case::Clear, "clear", "s1.cleared"),
            (Case::Switched, "resume", "s1.earlier"),
        ] {
            let points = case.points(&run(false));
            let at = points
                .iter()
                .position(|fired| read(fired)["reason"] == reason)
                .unwrap_or_else(|| panic!("{} ends with no {reason}", case.name()));
            let ended = read(&points[at]);
            assert_eq!(ended["session_id"], "s1");
            assert!(ended.get("prompt_id").is_some(), "{ended}");
            let started = read(&points[at + 1]);
            assert_eq!(started["hook_event_name"], "SessionStart");
            assert_eq!(started["source"], reason);
            assert_eq!(started["session_id"], session);
            assert!(started.get("prompt_id").is_none(), "{started}");
            assert!(
                started["transcript_path"]
                    .as_str()
                    .is_some_and(|path| path.ends_with(&format!("{session}.jsonl"))),
                "{started}"
            );
            let last = read(&points[points.len() - 1]);
            assert_eq!(last["session_id"], session);
            assert_eq!(last["reason"], "prompt_input_exit");
        }
        let logout = Case::Logout.points(&run(false));
        assert_eq!(read(&logout[logout.len() - 1])["reason"], "logout");
    }

    /// At the interrupt the session's call asked no question and the call of a worker is open, and
    /// the worker's call ends after it.
    #[test]
    fn an_interrupt_beside_a_worker_leaves_the_call_of_the_worker_open() {
        for headless in [false, true] {
            let points = Case::InterruptedBesideWorker.points(&run(headless));
            let at = points
                .iter()
                .position(|fired| fired.point == "Interrupt")
                .unwrap_or_else(|| panic!("no Interrupt"));
            assert_eq!(read(&points[at])["reason"], "stop");
            let before: Vec<Value> = points[..at].iter().map(read).collect();
            let after: Vec<Value> = points[at..].iter().map(read).collect();
            assert!(
                !before
                    .iter()
                    .any(|input| input["hook_event_name"] == "PermissionRequest"),
                "the interrupted call asked a question"
            );
            let open = |inputs: &[Value], point: &str, tool: &str| {
                inputs
                    .iter()
                    .filter(|input| input["hook_event_name"] == point && input["tool_name"] == tool)
                    .map(|input| input["agent_id"].clone())
                    .collect::<Vec<_>>()
            };
            let worker = open(&before, "PreToolUse", "Read");
            assert_eq!(worker.len(), 1);
            assert!(worker[0].is_string(), "the open call is no worker's");
            assert_eq!(open(&before, "PreToolUse", "Bash"), [Value::Null]);
            assert_eq!(open(&after, "PostToolUse", "Read"), worker);
            for point in ["PostToolUse", "PostToolUseFailure"] {
                assert!(
                    open(&after, point, "Bash").is_empty(),
                    "the interrupted call has {point}"
                );
            }
        }
    }

    /// The points of a case in a run, as JSON, with their names.
    fn read_all(case: Case, run: &Run) -> Vec<Value> {
        case.points(run).iter().map(read).collect()
    }

    /// The place of the first input of a point at or after `from`.
    fn place(inputs: &[Value], point: &str, from: usize) -> usize {
        inputs
            .iter()
            .skip(from)
            .position(|input| input["hook_event_name"] == point)
            .map(|at| at + from)
            .unwrap_or_else(|| panic!("no {point} from {from}: {inputs:?}"))
    }

    /// The interrupt of a call of one turn, and the turn of the task notification of a command in
    /// the background that follows it at once with a `prompt_id` and a `Stop` of its own, as
    /// release 2.1.347 was recorded to play them, in each case that plays them and the harness's
    /// order.
    #[test]
    fn a_task_notification_follows_an_interrupt_at_once_in_a_turn_of_its_own() {
        for case in [
            Case::InterruptedThenNotified,
            Case::InterruptedBesideNextTurn,
        ] {
            for headless in [false, true] {
                let inputs = read_all(case, &run(headless));
                let launched = place(&inputs, "PostToolUse", 0);
                assert_eq!(inputs[launched]["tool_input"]["run_in_background"], true);
                let task = inputs[launched]["tool_response"]["backgroundTaskId"].clone();
                assert!(task.is_string(), "{}", inputs[launched]);
                let first_stop = place(&inputs, "Stop", 0);
                let listed = &inputs[first_stop]["background_tasks"][0];
                assert_eq!(listed["id"], task);
                assert_eq!(listed["type"], "shell");
                assert_eq!(listed["status"], "running");
                let at = place(&inputs, "Interrupt", 0);
                assert_eq!(inputs[at]["reason"], "stop", "{}", case.name());
                let interrupted = prompt_id(&inputs[at]);
                assert_eq!(inputs[at - 1]["hook_event_name"], "PermissionRequest");
                assert_eq!(prompt_id(&inputs[at - 1]), interrupted);
                let notified = &inputs[at + 1];
                assert_eq!(notified["hook_event_name"], "UserPromptSubmit");
                assert_ne!(prompt_id(notified), interrupted, "{}", case.name());
                let text = notified["prompt"].as_str().unwrap_or("");
                assert!(text.starts_with("<task-notification>"), "{text}");
                assert!(text.contains(&format!(
                    "<task-id>{}</task-id>",
                    task.as_str().unwrap_or("")
                )));
                let stop = place(&inputs, "Stop", at);
                assert_eq!(prompt_id(&inputs[stop]), prompt_id(notified));
                assert_eq!(inputs[stop]["background_tasks"], Value::Array(Vec::new()));
                for point in ["PostToolUse", "PostToolUseFailure"] {
                    assert!(
                        !inputs[at..]
                            .iter()
                            .any(|input| input["hook_event_name"] == point),
                        "the interrupted call has {point} in {}",
                        case.name()
                    );
                }
                assert_eq!(inputs[inputs.len() - 1]["hook_event_name"], "SessionEnd");
            }
        }
        let text = Case::InterruptedThenNotified
            .points(&run(false))
            .into_iter()
            .find(|fired| fired.point == "Stop")
            .map(|fired| fired.input)
            .unwrap_or_default();
        let task = &text[text.find("\"background_tasks\"").unwrap_or(0)..];
        let at = |key: &str| task.find(&format!("\"{key}\":")).unwrap_or(usize::MAX);
        let order = ["id", "type", "status", "description", "command"];
        assert!(
            order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
            "the shell task's keys are not in the recorded order: {task}"
        );
    }

    /// The points that each of the two cases fires side by side arrive in the harness's order or
    /// the other way round: the notification's prompt before the `Interrupt`, and in the other
    /// case the whole of the next turn before it as well, in the harness's order, its `Stop`
    /// after its `UserPromptSubmit`.
    #[test]
    fn the_turn_after_an_interrupt_arrives_beside_it_in_either_order() {
        let names = |case: Case, order: Order| -> Vec<&'static str> {
            let points = case.points(&Run {
                order,
                ..run(false)
            });
            let at = points
                .iter()
                .position(|fired| {
                    fired.point == "PermissionRequest" && fired.input.contains("--ignored")
                })
                .unwrap_or_else(|| panic!("no question of the slow call in {}", case.name()));
            points[at + 1..].iter().map(|fired| fired.point).collect()
        };
        let harness = [
            "Interrupt",
            "UserPromptSubmit",
            "Stop",
            "MessageDisplay",
            "SessionEnd",
        ];
        for case in [
            Case::InterruptedThenNotified,
            Case::InterruptedBesideNextTurn,
        ] {
            assert_eq!(names(case, Order::Harness), harness, "{}", case.name());
        }
        // The end of the notification's turn is fired side by side in its turn, as every end.
        assert_eq!(
            names(Case::InterruptedThenNotified, Order::Reversed),
            [
                "UserPromptSubmit",
                "Interrupt",
                "MessageDisplay",
                "Stop",
                "SessionEnd"
            ]
        );
        assert_eq!(
            names(Case::InterruptedBesideNextTurn, Order::Reversed),
            [
                "UserPromptSubmit",
                "Stop",
                "MessageDisplay",
                "Interrupt",
                "SessionEnd"
            ]
        );
    }

    /// In no case, mode and order does a `Stop` arrive before the `UserPromptSubmit` of its own
    /// turn, which the harness waits for before it goes on with the turn.
    #[test]
    fn no_stop_arrives_before_the_prompt_of_its_turn() {
        for case in Case::all() {
            for headless in [false, true] {
                for order in [Order::Harness, Order::Reversed] {
                    let mut prompted = BTreeSet::new();
                    for fired in case.points(&Run {
                        order,
                        ..run(headless)
                    }) {
                        let input = read(&fired);
                        let prompt = prompt_id(&input).to_owned();
                        match fired.point {
                            "UserPromptSubmit" => {
                                prompted.insert(prompt);
                            }
                            "Stop" => assert!(
                                prompted.contains(&prompt),
                                "the Stop of a turn of {} arrives before its UserPromptSubmit, headless {headless}, {order:?}: look at the case in crates/hive-testkit/src/fake/claude/case.rs",
                                case.name()
                            ),
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    /// The case `teardown` tears a headless session down at the end of its last turn, before
    /// `SessionEnd`, and an interactive one not at all; no other case tears down before its end.
    #[test]
    fn a_headless_teardown_comes_at_the_end_of_the_last_turn_of_its_case_alone() {
        let beats = Case::Teardown.beats(&run(true));
        let at = beats
            .iter()
            .position(|beat| *beat == Beat::Teardown)
            .unwrap_or_else(|| panic!("the headless case teardown tears nothing down: {beats:?}"));
        let before: Vec<&str> = beats[at - 1]
            .arriving()
            .iter()
            .map(|fired| fired.point)
            .collect();
        assert_eq!(before, ["MessageDisplay", "Stop"]);
        let after: Vec<&str> = beats[at + 1..]
            .iter()
            .flat_map(Beat::arriving)
            .map(|fired| fired.point)
            .collect();
        assert_eq!(after, ["SessionEnd"]);
        for case in Case::all() {
            for headless in [false, true] {
                let torn = case
                    .beats(&run(headless))
                    .iter()
                    .filter(|beat| **beat == Beat::Teardown)
                    .count();
                let expected = usize::from(case == Case::Teardown && headless);
                assert_eq!(torn, expected, "{} headless {headless}", case.name());
            }
        }
    }

    /// A launch of a worker in the background says nothing of `run_in_background`, as the
    /// recordings show, and its answer holds its keys in the order of the recording.
    #[test]
    fn a_launch_in_the_background_holds_the_keys_of_the_recording() {
        let points = Case::WorkerBackground.points(&run(false));
        let launched = points
            .iter()
            .map(read)
            .find(|input| input["tool_response"]["status"] == "async_launched")
            .unwrap_or_else(|| panic!("no launch"));
        assert!(
            launched["tool_input"].get("run_in_background").is_none(),
            "{launched}"
        );
        let text = points
            .iter()
            .find(|fired| fired.input.contains("async_launched"))
            .map(|fired| fired.input.clone())
            .unwrap_or_default();
        let response = &text[text.find("\"tool_response\"").unwrap_or(0)..];
        let at = |key: &str| response.find(&format!("\"{key}\":")).unwrap_or(usize::MAX);
        let order = [
            "isAsync",
            "status",
            "agentId",
            "description",
            "resolvedModel",
            "prompt",
            "outputFile",
            "canReadOutputFile",
            "canContinueAgent",
        ];
        assert!(
            order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
            "{response}"
        );
        let waited = Case::WorkerWaited
            .points(&run(false))
            .iter()
            .map(read)
            .find(|input| input["tool_name"] == "Agent")
            .unwrap_or_else(|| panic!("no launch"));
        assert_eq!(waited["tool_input"]["run_in_background"], false);
    }

    #[test]
    fn a_resume_and_a_fork_start_as_such_and_name_new_prompts() {
        let start = Case::Prompt.points(&run(true));
        let resumed = Case::Prompt.points(&Run {
            start: Start::Resumed,
            ..run(true)
        });
        let source = |points: &[Fired]| read(&points[0])["source"].clone();
        assert_eq!(source(&start), "startup");
        assert_eq!(source(&resumed), "resume");
        let prompt = |points: &[Fired]| read(&points[1])["prompt_id"].clone();
        assert_ne!(prompt(&start), prompt(&resumed));
        assert!(
            read(&resumed[0]).get("prompt_id").is_none(),
            "a resume starts with no prompt_id"
        );
        assert_eq!(read(&resumed[0])["prompt_cache_likely_expired"], true);
    }

    #[test]
    fn a_status_line_runs_in_an_interactive_session_alone() {
        for case in Case::all() {
            let headless = case.beats(&run(true));
            assert!(
                !headless
                    .iter()
                    .any(|beat| matches!(beat, Beat::Status { .. } | Beat::Trust)),
                "{} runs its status line or asks for trust headless",
                case.name()
            );
        }
        let readings: Vec<Value> = Case::Status
            .beats(&run(false))
            .iter()
            .filter_map(|beat| match beat {
                Beat::Status { input, .. } => serde_json::from_str(input).ok(),
                _ => None,
            })
            .collect();
        let first = &readings[0];
        for missing in ["rate_limits", "prompt_id", "session_name", "prompt_cache"] {
            assert!(
                first.get(missing).is_none(),
                "the first reading has {missing}"
            );
        }
        assert!(first["context_window"]["current_usage"].is_null());
        assert!(first["context_window"]["used_percentage"].is_null());
        assert_eq!(first["version"], RELEASE);
        assert!(
            readings
                .iter()
                .any(|reading| reading["context_window"]["current_usage"]["input_tokens"] == 0),
            "no reading after the compaction has all zeros"
        );
        let last = &readings[readings.len() - 1];
        assert!(last["rate_limits"].get("five_hour").is_none());
        assert_eq!(last["rate_limits"]["spend_limit"]["used_percentage"], 112.5);
    }

    #[test]
    fn the_points_side_by_side_arrive_the_other_way_round_where_the_run_says_so() {
        let harness = Case::Allowed.points(&run(false));
        let reversed = Case::Allowed.points(&Run {
            order: Order::Reversed,
            ..run(false)
        });
        let names = |points: &[Fired]| points.iter().map(|fired| fired.point).collect::<Vec<_>>();
        assert_eq!(
            names(&harness),
            [
                "SessionStart",
                "UserPromptSubmit",
                "PreToolUse",
                "PermissionRequest",
                "Notification",
                "PostToolUse",
                "PostToolBatch",
                "Stop",
                "MessageDisplay",
                "SessionEnd"
            ]
        );
        assert_eq!(
            names(&reversed),
            [
                "SessionStart",
                "UserPromptSubmit",
                "PermissionRequest",
                "PreToolUse",
                "Notification",
                "PostToolBatch",
                "PostToolUse",
                "MessageDisplay",
                "Stop",
                "SessionEnd"
            ]
        );
    }
}
