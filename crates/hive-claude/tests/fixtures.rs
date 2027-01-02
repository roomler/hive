//! The first fixtures of Claude Code: the rules that scrub a recording of a real session into
//! them, the scrub, and the tests that read the hooks that they hold.
//!
//! A recording is a folder outside the repository in the form of the test kit
//! ([`hive_testkit::scrub`]). The test `a_recording_becomes_the_first_fixtures` runs only where
//! `HIVE_RECORDING` names one, and passes at once where it names none, so that the fixtures stand
//! as they were committed. It scrubs the transcript into `fixtures/transcripts/first-session/` and
//! the hooks and the status line into `fixtures/hooks/first-session/`, with one scrubber, so that
//! one id of the recording becomes one id in both. The scrub looks for the names that the machine
//! gives of itself and for those of the file that `HIVE_OWN_NAMES` names, and the check of the
//! fixtures then holds every file that it wrote. A fixture is written once: a second scrub needs
//! the folders of the first removed, and a scrub that fails removes what it wrote.
//!
//! The rules give each key of the input of a hook, of the status line and of the transcript its
//! class. A value is kept only where it is a word of the harness: a hook point, a source, a
//! reason, a mode, a type, a status, a flag or a number. Every other value is replaced, every key
//! that no rule names becomes an invented word, and nothing that a person, a project, a plugin or
//! a command names is kept: a prompt, a path, the name and the arguments of a slash command, a
//! message, a branch, the name of a role, a skill or a server.
//!
//! What part of its week, of its five hours or of its credits a real account has used is kept by no
//! fixture: once a scrub wrote the status line of a session, a number that is the same in every
//! fixture stands in the place of each such share ([`SHARES`]), and a test holds every fixture that
//! is there to it.
//!
//! The runs of a release are a recording of their own, a recording folder for each run under one
//! folder, for releases 2.1.346, 2.1.347 and 2.1.354, and a run of release 2.1.347 recorded apart,
//! of the harness's own list of tasks ([`RELEASES`]). The test
//! `a_recording_of_runs_becomes_their_fixtures` runs only where `HIVE_RECORDING_OF_RUNS` names such
//! a folder, and scrubs the hooks and the status line of each run of the release that the runs
//! name into `fixtures/hooks/release-<version>/<run>/` with one scrubber, so that the session that
//! a run takes up again is the session of the run before it. It leaves out what the runs hold of
//! another surface, and checks what it wrote as the first scrub does. The runs of release 2.1.347
//! were scrubbed twice: the second scrub read the fixtures of the first, in which the three keys
//! of a shell in the background that no rule named then were given back their names of the
//! harness, and the rules named them.
//!
//! The tests over the fixtures run everywhere, CI among them. The adapter reads the recorded hooks
//! in order, as the daemon takes them, each of a point that it reads into its events by the rules
//! of the module doc of `hive_claude::hooks`, and skips every other point as one that it does not
//! read. The test of C8 in `keys.rs` reads the same fixtures for the keys of the keyed kinds.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::{Mutex, PoisonError};

use hive_adapter::{
    Adapter, Cx, EndedTurn, Input, Known, Observed, OpenCall, OpenRequest, Skipped, Standing, Tree,
    Warning,
};
use hive_claude::adapter::{ClaudeCode, declaration, harness};
use hive_claude::hooks::not_read;
use hive_claude::hooks::point::HookPoint;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::turn::{BackgroundKind, GoesOn};
use hive_core::event::{Data, Event, Keying, Source};
use hive_core::id::{
    AgentId, ExternalId, NodeId, ProfileKey, RANDOM_BYTES, ReportedName, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::name::AgentName;
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting, TurnEnd};
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::Timestamp;
use hive_testkit::scrub::check;
use hive_testkit::scrub::{BASE_MS, Class, Report, Rules, SCRUBBED, Scrubber, Sort};
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

/// The variable that names a recording to scrub.
const RECORDING: &str = "HIVE_RECORDING";

/// The class of the role of a worker, which the harness writes as `agent_type`, wherever the
/// same role stands: in the call of the tool that starts the worker, in a background task, and in
/// the lists of the roles on offer that the transcript keeps.
///
/// The harness's own roles, such as `Explore` and `general-purpose`, are words of the harness, and
/// the recording holds only those and the empty role. But a role that a person, a project or a
/// plugin defines (`my-plugin:reviewer` in the documentation of the hooks) is a name that they
/// chose. It stands where the harness's word stands, in the form of a word, so the scrubber
/// cannot tell the two apart, and a rule that kept the field would keep such a name whole. So the
/// role is of the class of a name: each role becomes an invented name, the same role the same name
/// in every file, so that the start, the stop, the call that started the worker and its
/// background task still name one role, and two roles stay two. The invented names of the sort of
/// a person (`dev`, `reviewer`, `operator`) read as roles. An empty role, as a skill that runs
/// forked has, holds nothing and stays empty.
const ROLE: Class = Class::Name(Sort::Person);

/// The class of the names of the tools that lead the list of tools on offer, which the transcript
/// keeps under `attachment.leadingTools[]`.
///
/// A skill or a command of a plugin stands there as `<plugin>:<name>`, and the plugin is a name
/// that a person or a project chose: the class of a tool keeps a name in that form whole, as it
/// replaces only the server of a tool of the form `mcp__<server>__<tool>`. The kit has no class
/// that replaces the part before `:` alone, so the whole name is of the class of a name, as a role
/// is: each name becomes an invented name of the sort of a project, the same name the same in
/// every file, so that two tools stay two. The harness's own words that may stand there are
/// replaced with them, which the reading of the transcript does not need.
const LEADING: Class = Class::Name(Sort::Project);

/// The line of the recorder of the hooks, and the fields of the input of each point.
const HOOK: &[(&str, Class)] = &[
    ("point", Class::Keep),
    // What the hook answered: nothing, where the recorder only listens.
    ("answer", Class::Text),
    // The fields of every input.
    ("input.hook_event_name", Class::Keep),
    ("input.session_id", Class::Id),
    ("input.transcript_path", Class::Path),
    ("input.cwd", Class::Path),
    ("input.scratchpad_dir", Class::Path),
    ("input.prompt_id", Class::Id),
    ("input.permission_mode", Class::Keep),
    ("input.effort.level", Class::Keep),
    ("input.agent_id", Class::Id),
    ("input.agent_type", ROLE),
    // InstructionsLoaded.
    ("input.file_path", Class::Path),
    ("input.memory_type", Class::Keep),
    ("input.load_reason", Class::Keep),
    // SessionStart and SessionEnd.
    ("input.source", Class::Keep),
    ("input.model", Class::Model),
    ("input.reason", Class::Keep),
    // UserPromptSubmit and UserPromptExpansion. The name of a command and its arguments are the
    // person's or a plugin's. Where the command comes from is a word of the harness.
    ("input.prompt", Class::Text),
    ("input.expansion_type", Class::Keep),
    ("input.command_name", Class::Text),
    ("input.command_args", Class::Text),
    ("input.command_source", Class::Keep),
    // The calls of tools: PreToolUse, PermissionRequest, PostToolUse and PostToolBatch. Their
    // inputs and results are under TOOL_INPUT and TOOL_RESULT.
    ("input.tool_name", Class::Tool),
    ("input.tool_use_id", Class::Id),
    ("input.duration_ms", Class::Keep),
    ("input.permission_suggestions[].type", Class::Keep),
    ("input.permission_suggestions[].behavior", Class::Keep),
    ("input.permission_suggestions[].destination", Class::Keep),
    (
        "input.permission_suggestions[].rules[].toolName",
        Class::Tool,
    ),
    (
        "input.permission_suggestions[].rules[].ruleContent",
        Class::Text,
    ),
    ("input.tool_calls[].tool_name", Class::Tool),
    ("input.tool_calls[].tool_use_id", Class::Id),
    // What a batch hands the model back: a text, or blocks of text.
    ("input.tool_calls[].tool_response", Class::Text),
    ("input.tool_calls[].tool_response[].type", Class::Keep),
    ("input.tool_calls[].tool_response[].text", Class::Text),
    // MessageDisplay.
    ("input.turn_id", Class::Id),
    ("input.message_id", Class::Id),
    ("input.index", Class::Keep),
    ("input.final", Class::Keep),
    ("input.delta", Class::Text),
    // Stop and SubagentStop.
    ("input.stop_hook_active", Class::Keep),
    ("input.last_assistant_message", Class::Text),
    ("input.agent_transcript_path", Class::Path),
    ("input.background_tasks[].id", Class::Id),
    ("input.background_tasks[].type", Class::Keep),
    ("input.background_tasks[].status", Class::Keep),
    ("input.background_tasks[].description", Class::Text),
    ("input.background_tasks[].agent_type", ROLE),
    // As of release 2.1.347: the command of a shell that runs in the background, the person's or
    // the model's text.
    ("input.background_tasks[].command", Class::Text),
    ("input.session_crons[].id", Class::Id),
    ("input.session_crons[].schedule", Class::Text),
    ("input.session_crons[].recurring", Class::Keep),
    ("input.session_crons[].prompt", Class::Text),
    // The window of the model, which the points of a call name as of release 2.1.346.
    ("input.context_window.context_window_size", Class::Keep),
    // A start of a session taken up again, as of release 2.1.346: how long it was idle and what
    // its cache would cost again.
    ("input.seconds_since_last_response", Class::Keep),
    ("input.context_tokens", Class::Keep),
    ("input.prompt_cache_likely_expired", Class::Keep),
    ("input.estimated_cache_write_usd", Class::Keep),
    // Setup, PreCompact and PostCompact. The summary and the instructions are the session's.
    ("input.trigger", Class::Keep),
    ("input.compact_summary", Class::Text),
    ("input.custom_instructions", Class::Text),
    // PreSkillShellCommand.
    ("input.invoked_by", Class::Keep),
    // The server of a tool of MCP: its name is the person's or a plugin's, and where it comes from
    // is a word of the harness.
    ("input.mcp_server.name", Class::Text),
    ("input.mcp_server.source", Class::Keep),
    ("input.permission_suggestions[].mode", Class::Keep),
    // PostToolUseFailure and StopFailure: the text of an error, and whether the person broke off.
    ("input.error", Class::Text),
    ("input.is_interrupt", Class::Keep),
    // Interrupt: where the person broke off.
    ("input.via", Class::Keep),
    // Notification.
    ("input.notification_type", Class::Keep),
    ("input.message", Class::Text),
    // PreModelSwitch and PostModelSwitch. The prices are written as a text.
    ("input.from_model", Class::Model),
    ("input.to_model", Class::Model),
    ("input.requested_model", Class::Model),
    ("input.cache_ttl", Class::Keep),
    ("input.pricing", Class::Text),
    ("input.prompt_cache_warm", Class::Keep),
];

/// Where the input of a tool stands: in a hook of a call, in a batch of calls, in a call that a
/// model made, and in the inputs that the transcript keeps by the id of each call.
const TOOL_INPUT_AT: &[&str] = &[
    "input.tool_input",
    "input.tool_calls[].tool_input",
    "message.content[].input",
    "wireToolInputs.*",
];

/// The fields of the input of a tool that a rule names. A tool of an MCP server names fields of
/// its own, which no rule names.
const TOOL_INPUT: &[(&str, Class)] = &[
    ("file_path", Class::Path),
    ("path", Class::Path),
    ("pattern", Class::Text),
    ("command", Class::Text),
    ("description", Class::Text),
    ("prompt", Class::Text),
    ("subagent_type", ROLE),
    // As of release 2.1.346: of writing a file, of a search, of a tool found by a search, of a
    // skill, and of a shell.
    ("content", Class::Text),
    ("entry", Class::Text),
    ("query", Class::Text),
    ("max_results", Class::Keep),
    ("output_mode", Class::Keep),
    // A skill is named by a person or a plugin.
    ("skill", Class::Text),
    ("run_in_background", Class::Keep),
    ("timeout", Class::Keep),
    // As of release 2.1.347: of the tools that keep the harness's own list of tasks. The subject
    // of a task and the form of it shown while it runs are the model's text; the id of a task in
    // the list, which the harness numbers, and the status asked for are words of the harness.
    ("subject", Class::Text),
    ("activeForm", Class::Text),
    ("taskId", Class::Keep),
    ("status", Class::Keep),
];

/// Where the result of a tool stands: in the hook after a call, and in the transcript.
const TOOL_RESULT_AT: &[&str] = &["input.tool_response", "toolUseResult"];

/// The fields of the result of a tool that a rule names: of reading a file, of a shell, of a
/// search for files, and of starting a worker.
const TOOL_RESULT: &[(&str, Class)] = &[
    ("type", Class::Keep),
    ("file.filePath", Class::Path),
    ("file.content", Class::Text),
    ("file.numLines", Class::Keep),
    ("file.startLine", Class::Keep),
    ("file.totalLines", Class::Keep),
    ("stdout", Class::Text),
    ("stderr", Class::Text),
    ("interrupted", Class::Keep),
    ("isImage", Class::Keep),
    ("noOutputExpected", Class::Keep),
    ("filenames[]", Class::Path),
    ("durationMs", Class::Keep),
    ("numFiles", Class::Keep),
    ("totalMatches", Class::Keep),
    ("truncated", Class::Keep),
    ("countIsComplete", Class::Keep),
    ("isAsync", Class::Keep),
    ("status", Class::Keep),
    ("agentId", Class::Id),
    ("description", Class::Text),
    ("prompt", Class::Text),
    ("resolvedModel", Class::Model),
    ("outputFile", Class::Path),
    ("canReadOutputFile", Class::Keep),
    ("canContinueAgent", Class::Keep),
    // As of release 2.1.346: of a skill, of writing a file, of a search, of a tool of MCP, and of a
    // worker that ended.
    ("success", Class::Keep),
    ("commandName", Class::Text),
    // The rules that a skill allows, as a pattern of a tool and its arguments, which may name a
    // command of the person.
    ("allowedTools[]", Class::Text),
    ("filePath", Class::Path),
    ("content", Class::Text),
    ("content[].type", Class::Keep),
    ("content[].text", Class::Text),
    ("userModified", Class::Keep),
    ("matches[]", Class::Text),
    ("mode", Class::Keep),
    ("query", Class::Text),
    ("agentType", ROLE),
    ("totalDurationMs", Class::Keep),
    ("totalTokens", Class::Keep),
    ("totalToolUseCount", Class::Keep),
    ("toolStats.readCount", Class::Keep),
    ("toolStats.searchCount", Class::Keep),
    ("toolStats.bashCount", Class::Keep),
    ("toolStats.editFileCount", Class::Keep),
    ("toolStats.linesAdded", Class::Keep),
    ("toolStats.linesRemoved", Class::Keep),
    ("toolStats.otherToolCount", Class::Keep),
    // As of release 2.1.347: of a shell launched in the background, the id of its task, which the
    // task names at the end of a turn, and the file of its output.
    ("backgroundTaskId", Class::Id),
    ("backgroundOutputPath", Class::Path),
    // As of release 2.1.347: of the tools that keep the harness's own list of tasks, the task
    // made, with its id in the list and the model's text of it, and of a change, the id, the
    // fields changed and the status before and after, words of the harness.
    ("task.id", Class::Keep),
    ("task.subject", Class::Text),
    ("task.description", Class::Text),
    ("taskId", Class::Keep),
    ("updatedFields[]", Class::Keep),
    ("statusChange.from", Class::Keep),
    ("statusChange.to", Class::Keep),
];

/// The input of the status-line command.
const STATUS_LINE: &[(&str, Class)] = &[
    ("session_id", Class::Id),
    ("transcript_path", Class::Path),
    ("cwd", Class::Path),
    ("scratchpad_dir", Class::Path),
    ("prompt_id", Class::Id),
    ("version", Class::Keep),
    ("effort.level", Class::Keep),
    // The name that the session was given, by the person or for them.
    ("session_name", Class::Text),
    ("model.id", Class::Model),
    ("model.display_name", Class::Text),
    ("workspace.current_dir", Class::Path),
    ("workspace.project_dir", Class::Path),
    ("workspace.added_dirs[]", Class::Path),
    // A style of output that a person or a plugin defines is a name of theirs.
    ("output_style.name", Class::Text),
    ("cost.total_cost_usd", Class::Keep),
    ("cost.total_duration_ms", Class::Keep),
    ("cost.total_api_duration_ms", Class::Keep),
    ("cost.total_lines_added", Class::Keep),
    ("cost.total_lines_removed", Class::Keep),
    ("context_window.total_input_tokens", Class::Keep),
    ("context_window.total_output_tokens", Class::Keep),
    ("context_window.context_window_size", Class::Keep),
    ("context_window.current_usage.input_tokens", Class::Keep),
    ("context_window.current_usage.output_tokens", Class::Keep),
    (
        "context_window.current_usage.cache_creation_input_tokens",
        Class::Keep,
    ),
    (
        "context_window.current_usage.cache_read_input_tokens",
        Class::Keep,
    ),
    ("context_window.used_percentage", Class::Keep),
    ("context_window.remaining_percentage", Class::Keep),
    ("exceeds_200k_tokens", Class::Keep),
    ("fast_mode", Class::Keep),
    ("thinking.enabled", Class::Keep),
    ("prompt_cache.warm", Class::Keep),
    ("prompt_cache.caching_observed", Class::Keep),
    ("prompt_cache.ttl", Class::Keep),
    ("prompt_cache.expires_at", Class::Time),
    ("prompt_cache.requests", Class::Keep),
    ("prompt_cache.misses", Class::Keep),
    ("prompt_cache.expected_rebuilds", Class::Keep),
    ("prompt_cache.hit_ratio", Class::Keep),
    ("prompt_cache.cache_write_tokens", Class::Keep),
    ("prompt_cache.miss_recache_tokens", Class::Keep),
    ("prompt_cache.recache_tokens_if_cold", Class::Keep),
    ("prompt_cache.last_miss_at", Class::Time),
    ("prompt_cache.last_miss_cause", Class::Text),
    ("prompt_cache.miss_causes.*", Class::Text),
    ("rate_limits.seven_day.used_percentage", Class::Keep),
    ("rate_limits.seven_day.resets_at", Class::Time),
    // The other windows that the page of the status line names, which no recording holds yet.
    ("rate_limits.five_hour.used_percentage", Class::Keep),
    ("rate_limits.five_hour.resets_at", Class::Time),
    ("rate_limits.spend_limit.used_percentage", Class::Keep),
    ("rate_limits.spend_limit.resets_at", Class::Time),
];

/// The number that stands in every fixture in the place of the share of each window that the status
/// line names: the part of the limit that the account of the recording had used, which is a fact of
/// that account. It is a number of the form of the harness's own, and no recording drew it. A window
/// that no rule names has no share here, since the scrubber replaces its name and its values.
const SHARES: &[(&str, &str)] = &[
    ("seven_day", "42"),
    ("five_hour", "17"),
    ("spend_limit", "8"),
];

/// The windows of the limits that an input of the status line names, each as it is written.
#[derive(Deserialize)]
struct Status<'a> {
    #[serde(borrow, default)]
    rate_limits: BTreeMap<String, &'a RawValue>,
}

/// The share of one window, as it is written.
#[derive(Deserialize)]
struct Window<'a> {
    #[serde(borrow, default)]
    used_percentage: Option<&'a RawValue>,
}

/// Where the share of each window of [`SHARES`] stands in a line of the status line, with the number
/// that stands there in a fixture: the last one first, so that a change of one moves no other.
fn shares_of(line: &str) -> Vec<(Range<usize>, &'static str)> {
    // A line of another form names no share under a rule that keeps it.
    let Ok(status) = serde_json::from_str::<Status<'_>>(line) else {
        return Vec::new();
    };
    let mut shares: Vec<(Range<usize>, &'static str)> = SHARES
        .iter()
        .filter_map(|(name, drawn)| {
            let window = serde_json::from_str::<Window<'_>>(status.rate_limits.get(*name)?.get());
            let share = window.ok()?.used_percentage?.get();
            let start = share.as_ptr().addr() - line.as_ptr().addr();
            Some((start..start + share.len(), *drawn))
        })
        .collect();
    shares.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
    shares
}

/// A line of the status line with the drawn number in the place of each share, and nothing else
/// changed.
fn with_drawn_shares(line: &str) -> String {
    let mut drawn = line.to_owned();
    for (at, share) in shares_of(line) {
        drawn.replace_range(at, share);
    }
    drawn
}

/// Puts the drawn numbers into the status line of a fixture that a scrub wrote, where it has one.
fn draw_shares(folder: &Path) {
    let file = folder.join("status-line.jsonl");
    if !file.exists() {
        return;
    }
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    let drawn: String = text.split_inclusive('\n').map(with_drawn_shares).collect();
    fs::write(&file, drawn)
        .unwrap_or_else(|why| panic!("{} is not written: {why}", file.display()));
}

/// The lines of the transcript, each of a type. A line of a type that the harness adds later is
/// scrubbed whole: its keys become invented words, and its values are replaced.
const TRANSCRIPT: &[(&str, Class)] = &[
    // What every line says of itself.
    ("type", Class::Keep),
    ("subtype", Class::Keep),
    ("level", Class::Keep),
    ("sessionId", Class::Id),
    ("session_id", Class::Id),
    ("uuid", Class::Id),
    ("parentUuid", Class::Id),
    ("leafUuid", Class::Id),
    ("promptId", Class::Id),
    ("timestamp", Class::Time),
    ("version", Class::Keep),
    ("userType", Class::Keep),
    ("entrypoint", Class::Keep),
    ("cwd", Class::Path),
    // A branch is named by a person or a project.
    ("gitBranch", Class::Text),
    ("isSidechain", Class::Keep),
    ("isMeta", Class::Keep),
    ("dataFlowOn", Class::Keep),
    ("permissionMode", Class::Keep),
    ("mode", Class::Keep),
    ("effort", Class::Keep),
    ("perTurnEffort", Class::Keep),
    // The account and the organisation that the session runs under, and the bridge of a
    // session that is reached from elsewhere.
    ("accountUuid", Class::Id),
    ("organizationUuid", Class::Id),
    ("ownerAccountUuid", Class::Id),
    ("ownerOrganizationUuid", Class::Id),
    ("bridgeSessionId", Class::Id),
    ("lastSequenceNum", Class::Keep),
    // A message: a prompt, an answer of a model, or the results of tools.
    ("message.id", Class::Id),
    ("message.type", Class::Keep),
    ("message.role", Class::Keep),
    ("message.model", Class::Model),
    ("message.content", Class::Text),
    ("message.content[].type", Class::Keep),
    ("message.content[].text", Class::Text),
    ("message.content[].thinking", Class::Text),
    ("message.content[].signature", Class::Secret),
    ("message.content[].id", Class::Id),
    ("message.content[].name", Class::Tool),
    ("message.content[].caller.type", Class::Keep),
    ("message.content[].tool_use_id", Class::Id),
    ("message.content[].content", Class::Text),
    ("message.content[].content[].type", Class::Keep),
    ("message.content[].content[].text", Class::Text),
    ("message.content[].is_error", Class::Keep),
    ("message.content[].tool.type", Class::Keep),
    ("message.content[].tool.definition.name", Class::Tool),
    ("message.content[].tool.definition.description", Class::Text),
    (
        "message.content[].tool.definition.eager_input_streaming",
        Class::Keep,
    ),
    ("message.stop_reason", Class::Keep),
    ("message.stop_sequence", Class::Text),
    ("message.stop_details", Class::Text),
    ("message.container", Class::Text),
    ("message.diagnostics", Class::Text),
    ("message.context_management", Class::Text),
    ("message.input_transformations[]", Class::Text),
    ("message.output_config.effort", Class::Keep),
    ("message.usage.input_tokens", Class::Keep),
    ("message.usage.output_tokens", Class::Keep),
    ("message.usage.cache_creation_input_tokens", Class::Keep),
    ("message.usage.cache_read_input_tokens", Class::Keep),
    (
        "message.usage.cache_creation.ephemeral_5m_input_tokens",
        Class::Keep,
    ),
    (
        "message.usage.cache_creation.ephemeral_1h_input_tokens",
        Class::Keep,
    ),
    (
        "message.usage.output_tokens_details.thinking_tokens",
        Class::Keep,
    ),
    (
        "message.usage.server_tool_use.web_search_requests",
        Class::Keep,
    ),
    (
        "message.usage.server_tool_use.web_fetch_requests",
        Class::Keep,
    ),
    ("message.usage.service_tier", Class::Keep),
    ("message.usage.speed", Class::Keep),
    // Where the model ran says where the person is.
    ("message.usage.inference_geo", Class::Text),
    ("message.usage.fallback_credit", Class::Text),
    ("message.usage.iterations[].type", Class::Keep),
    ("message.usage.iterations[].input_tokens", Class::Keep),
    ("message.usage.iterations[].output_tokens", Class::Keep),
    (
        "message.usage.iterations[].cache_read_input_tokens",
        Class::Keep,
    ),
    (
        "message.usage.iterations[].cache_creation_input_tokens",
        Class::Keep,
    ),
    (
        "message.usage.iterations[].cache_creation.ephemeral_5m_input_tokens",
        Class::Keep,
    ),
    (
        "message.usage.iterations[].cache_creation.ephemeral_1h_input_tokens",
        Class::Keep,
    ),
    // The request that an answer came from.
    ("requestId", Class::Id),
    ("requestRef", Class::Id),
    ("serverClassifierRequest", Class::Id),
    ("requestedModel", Class::Model),
    ("advisorModel", Class::Model),
    ("promptCacheRequested", Class::Text),
    ("apiBlockIndex", Class::Keep),
    ("thinkingDurationMs", Class::Keep),
    ("thinkingDisplay", Class::Text),
    ("toolInputStreamMs", Class::Keep),
    ("madeBy", Class::Text),
    // A skill is named by a person or a plugin.
    ("attributionSkill", Class::Text),
    // The prompt and the turn that it starts. Only the kind of an origin is a word of the
    // harness: its producer and its name may be a command or a skill of the person's.
    ("origin.kind", Class::Keep),
    ("origin.producer", Class::Text),
    ("origin.name", Class::Text),
    ("origin.runId", Class::Id),
    ("promptSource", Class::Text),
    ("turnOrigin", Class::Text),
    ("turnPromptId", Class::Id),
    ("turnPosition.promptIndex", Class::Keep),
    ("turnPosition.turnIndex", Class::Keep),
    ("turnCompanion", Class::Keep),
    ("rowSource", Class::Text),
    ("queuePriority", Class::Text),
    ("queueSkipAttachments", Class::Keep),
    ("sentAtMs", Class::Time),
    // The result of a tool, whose fields are under TOOL_RESULT, and the decision on its
    // permission.
    ("toolUseResult", Class::Text),
    ("sourceToolAssistantUUID", Class::Id),
    ("toolUseID", Class::Id),
    ("sandboxed", Class::Keep),
    ("permissionDecision.decision", Class::Keep),
    ("permissionDecision.source", Class::Keep),
    ("permissionDecision.reasonType", Class::Keep),
    ("permissionDecision.grantScope", Class::Keep),
    // A code of a reason is made of parts, and a part may name what the rule allowed.
    ("permissionDecision.reasonCode", Class::Text),
    // What the harness attaches to the context: the place, the model, the tools, the skills
    // and the roles on offer, the files that it read in, and the instructions of the person.
    ("attachment.type", Class::Keep),
    ("attachment.text", Class::Text),
    ("attachment.content", Class::Text),
    ("attachment.snapshot.workingDirectory", Class::Path),
    ("attachment.snapshot.scratchpadDirectory", Class::Path),
    (
        "attachment.snapshot.additionalWorkingDirectories[]",
        Class::Path,
    ),
    ("attachment.snapshot.isWorktree", Class::Keep),
    ("attachment.snapshot.isGitRepo", Class::Keep),
    ("attachment.snapshot.platform", Class::Keep),
    ("attachment.snapshot.shell", Class::Text),
    ("attachment.snapshot.osVersion", Class::Text),
    ("attachment.identity.modelId", Class::Model),
    ("attachment.identity.marketingName", Class::Text),
    ("attachment.identity.knowledgeCutoff", Class::Text),
    ("attachment.addedNames[]", Class::Text),
    ("attachment.addedLines[]", Class::Text),
    ("attachment.removedNames[]", Class::Text),
    ("attachment.readdedNames[]", Class::Text),
    ("attachment.wireHiddenNames[]", Class::Text),
    ("attachment.addedBlocks[]", Class::Text),
    ("attachment.names[]", Class::Text),
    ("attachment.digests[]", Class::Id),
    ("attachment.skillCount", Class::Keep),
    ("attachment.isInitial", Class::Keep),
    ("attachment.showConcurrencyNote", Class::Keep),
    ("attachment.pendingMcpServers[]", Class::Text),
    ("attachment.failedMcpServers[].name", Class::Text),
    ("attachment.failedMcpServers[].errorCode", Class::Text),
    ("attachment.failedMcpServers[].error", Class::Text),
    ("attachment.surfacedNames[]", Class::Tool),
    ("attachment.surfacedDefinitions[].name", Class::Tool),
    ("attachment.surfacedDefinitions[].listing", Class::Text),
    (
        "attachment.surfacedDefinitions[].definition.name",
        Class::Tool,
    ),
    (
        "attachment.surfacedDefinitions[].definition.description",
        Class::Text,
    ),
    (
        "attachment.surfacedDefinitions[].definition.eager_input_streaming",
        Class::Keep,
    ),
    ("attachment.addedTypes[]", ROLE),
    ("attachment.builtInTypes[]", ROLE),
    ("attachment.builtInPluginTypes[]", ROLE),
    ("attachment.removedTypes[]", ROLE),
    ("attachment.files[].path", Class::Path),
    ("attachment.files[].type", Class::Keep),
    ("attachment.files[].content", Class::Text),
    ("attachment.context.userEmail", Class::Text),
    ("attachment.date", Class::Text),
    ("attachment.organizationUuid", Class::Id),
    ("attachment.url", Class::Text),
    ("attachment.commit", Class::Text),
    ("attachment.pr", Class::Text),
    ("attachment.sendUserFileHint", Class::Keep),
    ("attachment.managedCommit", Class::Keep),
    ("attachment.managedPr", Class::Keep),
    ("attachment.systemPrompt[]", Class::Text),
    ("attachment.reminderFold", Class::Keep),
    ("attachment.leadingTools[]", LEADING),
    ("attachment.echoWireToolInputs", Class::Keep),
    ("attachment.contextRendering", Class::Text),
    ("attachment.tools[].name", Class::Tool),
    ("attachment.tools[].description", Class::Text),
    ("attachment.tools[].server", Class::Text),
    ("attachment.tools[].schema.name", Class::Tool),
    ("attachment.tools[].schema.description", Class::Text),
    (
        "attachment.tools[].schema.eager_input_streaming",
        Class::Keep,
    ),
    ("attachment.cliPrefix", Class::Text),
    ("attachment.systemTurns", Class::Keep),
    ("attachment.toolChangeHeader", Class::Keep),
    ("attachment.inlineTools", Class::Keep),
    ("attachment.keptReminders", Class::Keep),
    ("attachment.allowedTools[]", Class::Text),
    ("rendered[].content", Class::Text),
    ("renderedRole", Class::Keep),
    ("renderedBesideToolResult", Class::Keep),
    // The summary of the hooks of a point, of a turn, and of a command that the person ran.
    ("hookCount", Class::Keep),
    ("hookInfos[].command", Class::Text),
    ("hookInfos[].durationMs", Class::Keep),
    ("hookErrors[]", Class::Text),
    ("failedHookErrorIndexes[]", Class::Keep),
    ("hookAdditionalContext[]", Class::Text),
    ("preventedContinuation", Class::Keep),
    ("stopReason", Class::Text),
    ("hasOutput", Class::Keep),
    ("durationMs", Class::Keep),
    ("messageCount", Class::Keep),
    ("pendingBackgroundAgentCount", Class::Keep),
    ("content", Class::Text),
    ("commandRun.command", Class::Text),
    ("commandRun.args", Class::Text),
    ("commandRun.plugin", Class::Text),
    // The queue of prompts.
    ("operation", Class::Keep),
    // The history of the files that the session edits, keyed by their paths.
    ("messageId", Class::Id),
    ("isSnapshotUpdate", Class::Keep),
    ("snapshot.messageId", Class::Id),
    ("snapshot.timestamp", Class::Time),
    ("snapshot.hasUntrackedChanges", Class::Keep),
    ("snapshot.trackedFileBackups.*.backupFileName", Class::Text),
    ("snapshot.trackedFileBackups.*.version", Class::Keep),
    ("snapshot.trackedFileBackups.*.backupTime", Class::Time),
    // The title of the session and its last prompt.
    ("aiTitle", Class::Text),
    ("lastPrompt", Class::Text),
    ("atis", Class::Text),
    // The tools that the harness surfaced.
    ("tools[]", Class::Tool),
    // The records of what the session used, among them the plugins of the person.
    ("v", Class::Keep),
    ("records[].tool_name", Class::Tool),
    ("records[].event_id", Class::Id),
    ("records[].response_id", Class::Id),
    ("records[].plugin_id", Class::Text),
    ("records[].listed[]", Class::Text),
    ("records[].touched.kind", Class::Keep),
    ("records[].touched.id", Class::Id),
    ("records[].touched.action", Class::Text),
    // The shape of the requests to the model, each request as it was sent, and the messages of
    // the context as they were sent.
    ("shapeHash", Class::Id),
    ("shape.system[].type", Class::Keep),
    ("shape.system[].text", Class::Text),
    ("shape.tools[].name", Class::Tool),
    ("shape.tools[].description", Class::Text),
    ("shape.tools[].type", Class::Text),
    ("shape.tools[].eager_input_streaming", Class::Keep),
    ("shape.tools[].defer_loading", Class::Keep),
    ("hash", Class::Id),
    ("id", Class::Id),
    ("querySource", Class::Text),
    ("params.model", Class::Model),
    ("params.betas[]", Class::Text),
    ("params.max_tokens", Class::Keep),
    ("params.thinking.type", Class::Keep),
    ("params.thinking.display", Class::Text),
    ("params.context_management.edits[].type", Class::Keep),
    ("params.context_management.edits[].keep", Class::Text),
    ("params.output_config.effort", Class::Keep),
    ("thread.type", Class::Keep),
    ("thread.previous_message_id", Class::Id),
    ("echoWireToolInputs", Class::Keep),
    ("keep", Class::Keep),
    ("tail[]", Class::Id),
    ("cacheControl[].path[]", Class::Text),
    ("cacheControl[].value.type", Class::Keep),
    ("cacheControl[].value.ttl", Class::Keep),
    ("cacheControl[].value.scope", Class::Text),
    ("requestDigest", Class::Id),
    ("base", Class::Id),
    // The cost of the session, by model. The models key it, so their names are replaced.
    ("totalCostUSD", Class::Keep),
    ("totalAPIDuration", Class::Keep),
    ("totalAPIDurationWithoutRetries", Class::Keep),
    ("totalToolDuration", Class::Keep),
    ("totalLinesAdded", Class::Keep),
    ("totalLinesRemoved", Class::Keep),
    ("totalDuration", Class::Keep),
    ("startTime", Class::Time),
    ("hasUnknownModelCost", Class::Keep),
    ("modelUsage.*.inputTokens", Class::Keep),
    ("modelUsage.*.outputTokens", Class::Keep),
    ("modelUsage.*.thinkingTokens", Class::Keep),
    ("modelUsage.*.cacheReadInputTokens", Class::Keep),
    ("modelUsage.*.cacheCreationInputTokens", Class::Keep),
    ("modelUsage.*.webSearchRequests", Class::Keep),
    ("modelUsage.*.costUSD", Class::Keep),
];

/// Every rule of the three surfaces, with the fields of the input and of the result of a tool
/// under each place where they stand, in that order. A path may be named twice, by two surfaces.
fn named() -> Vec<(String, Class)> {
    let under = |places: &[&str], fields: &[(&str, Class)]| -> Vec<(String, Class)> {
        places
            .iter()
            .flat_map(|place| {
                fields
                    .iter()
                    .map(move |(field, class)| (format!("{place}.{field}"), *class))
            })
            .collect()
    };
    let own = |rules: &[(&str, Class)]| -> Vec<(String, Class)> {
        rules
            .iter()
            .map(|(path, class)| ((*path).to_owned(), *class))
            .collect()
    };
    let mut named = own(HOOK);
    named.extend(own(STATUS_LINE));
    named.extend(own(TRANSCRIPT));
    named.extend(under(TOOL_INPUT_AT, TOOL_INPUT));
    named.extend(under(TOOL_RESULT_AT, TOOL_RESULT));
    named
}

/// The rules of Claude Code: each path once, in the order of [`named`].
fn rules() -> Rules {
    let mut rules: Vec<(String, Class)> = Vec::new();
    for (path, class) in named() {
        if !rules.iter().any(|(kept, _)| *kept == path) {
            rules.push((path, class));
        }
    }
    Rules(rules)
}

/// The folder of this crate.
fn crate_folder() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The root of the checkout, as the check of the fixtures reads it.
fn checkout() -> PathBuf {
    let root = crate_folder()
        .ancestors()
        .nth(2)
        .unwrap_or_else(|| panic!("the crate lies in the folder crates of the checkout"));
    fs::canonicalize(root).unwrap_or_else(|why| panic!("the checkout does not read: {why}"))
}

/// The fixture of the transcript of the first session, from the folder of this crate.
const TRANSCRIPTS: &str = "fixtures/transcripts/first-session";

/// The fixture of the hooks and the status line of the first session, from the folder of this
/// crate.
const HOOKS: &str = "fixtures/hooks/first-session";

/// Each fixture of the first session, with the files of the recording that it takes.
/// `recording.json` describes the whole recording in both. The transcript is scrubbed first: the
/// first time that a scrub reads sets how far every time moves, and the first time of the
/// transcript is the start of the session, while the first of the status line is when a limit of
/// the account resets.
const FIXTURES: &[(&str, &[&str])] = &[
    (TRANSCRIPTS, &["recording.json", "transcript.jsonl"]),
    (
        HOOKS,
        &["recording.json", "hooks.jsonl", "status-line.jsonl"],
    ),
];

/// A folder of temporary files with a view of the recording for each fixture: links to the files
/// of the recording that the fixture takes, and nothing else, so that the scrubber reads a folder
/// in the form of a recording. Whatever else the recording holds, as the transcripts of its
/// workers, is left out. A link is a second name of the same file, so no copy of the recording is
/// made and the recording stays as it was. The folder goes at the end of the test.
struct Views(PathBuf);

impl Views {
    fn new() -> Self {
        Self::named("recording")
    }

    /// The views of the scrub `what`, in a folder of their own.
    fn named(what: &str) -> Self {
        let folder = env::temp_dir().join(format!("hive-claude-{what}-{}", process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder)
            .unwrap_or_else(|why| panic!("the folder of the views is not made: {why}"));
        Self(folder)
    }

    /// The view named `name`, with the files `files` of the recording.
    fn of(&self, recording: &Path, name: &str, files: &[&str]) -> PathBuf {
        let view = self.0.join(name);
        fs::create_dir_all(&view)
            .unwrap_or_else(|why| panic!("the view {name} is not made: {why}"));
        for file in files {
            let from = recording.join(file);
            assert!(
                from.is_file(),
                "the recording that {RECORDING} names holds no {file}"
            );
            fs::hard_link(&from, view.join(file)).unwrap_or_else(|why| {
                panic!(
                    "{file} of the recording is not linked into the view {name}, which copies nothing: {why}. The folder of temporary files has to lie on the volume of the recording"
                )
            });
        }
        view
    }
}

impl Drop for Views {
    fn drop(&mut self) {
        // The folder holds links alone: removing them leaves the files of the recording.
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The fixtures that a scrub wrote, removed where the scrub does not end in a pass, so that no
/// half of a scrub is left to commit.
struct Written(Vec<PathBuf>);

impl Drop for Written {
    fn drop(&mut self) {
        for folder in &self.0 {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// The counts of a report, as the scrub prints them: no value of the recording.
fn counted(report: &Report) -> String {
    let replaced: Vec<String> = report
        .replaced
        .iter()
        .map(|(class, count)| format!("{} {count}", class.spelling()))
        .collect();
    format!(
        "replaced {}; kept {}; keys replaced {}",
        replaced.join(", "),
        report.kept,
        report.keys
    )
}

#[test]
fn a_recording_becomes_the_first_fixtures() {
    let Some(recording) = env::var_os(RECORDING).filter(|named| !named.is_empty()) else {
        // No recording is named: the fixtures stand as they were committed.
        return;
    };
    let recording = PathBuf::from(recording);
    for (fixture, _) in FIXTURES {
        assert!(
            !crate_folder().join(fixture).exists(),
            "{fixture} exists: a fixture is written once, so remove it to scrub again"
        );
    }
    let views = Views::new();
    let mut written = Written(Vec::new());
    // One scrubber for both fixtures, so that one id of the recording is one id in both.
    let mut scrubber = Scrubber::new(rules(), Vec::new());
    for (fixture, files) in FIXTURES {
        let name = Path::new(fixture)
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| panic!("{fixture} lies in a folder of its kind"));
        let view = views.of(&recording, name, files);
        let folder = crate_folder().join(fixture);
        let report = scrubber
            .folder(&view, &folder)
            .unwrap_or_else(|why| panic!("the recording does not scrub into {fixture}: {why}"));
        written.0.push(folder.clone());
        draw_shares(&folder);
        let lines: Vec<String> = files
            .iter()
            .map(|file| {
                let text = fs::read_to_string(folder.join(file))
                    .unwrap_or_else(|why| panic!("{fixture}/{file} does not read: {why}"));
                format!("{file} {} lines", text.lines().count())
            })
            .collect();
        println!("{fixture}: {}; {}", lines.join(", "), counted(&report));
    }

    // The check of the fixtures holds every file that the scrub wrote, with the names of the
    // machine and of the person's file. A finding names the file, the line and the rule.
    let root = checkout();
    let own = check::own_names(&root)
        .unwrap_or_else(|why| panic!("the names to look for do not read: {why}"));
    let mut findings = Vec::new();
    for (fixture, files) in FIXTURES {
        for file in files.iter().chain([&SCRUBBED]) {
            let path = Path::new("crates/hive-claude").join(fixture).join(file);
            let bytes = fs::read(root.join(&path))
                .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
            findings.extend(check::check(&path, &bytes, Some(&root), &own));
        }
    }
    let listed: Vec<String> = findings
        .iter()
        .map(|finding| {
            format!(
                "{}:{} breaks the rule {}",
                finding.file.display(),
                finding.line,
                finding.rule
            )
        })
        .collect();
    assert!(
        listed.is_empty(),
        "the scrubbed fixtures break the rules of the check:\n{}",
        listed.join("\n")
    );
    // The scrub passed: what it wrote stays, for the person to read before it is committed.
    written.0.clear();
}

/// The share of each window of a limit becomes its drawn number, whatever form the harness wrote it
/// in, and nothing else of the line changes: no time of a window, no window without a share, and no
/// share of the context, which says nothing of an account.
#[test]
fn a_share_of_a_limit_is_replaced_by_a_drawn_number() {
    let line = r#"{"context_window":{"used_percentage":9},"rate_limits":{"five_hour":{"resets_at":1893580000,"used_percentage":63.25},"seven_day":{"used_percentage": 7,"resets_at":1894003200},"spend_limit":{"used_percentage":0}}}"#;
    let drawn = r#"{"context_window":{"used_percentage":9},"rate_limits":{"five_hour":{"resets_at":1893580000,"used_percentage":17},"seven_day":{"used_percentage": 42,"resets_at":1894003200},"spend_limit":{"used_percentage":8}}}"#;
    assert_eq!(with_drawn_shares(line), drawn);
    assert_eq!(with_drawn_shares(drawn), drawn, "a drawn number stays");
    for other in [
        r#"{"rate_limits":{"seven_day":{"used_percentage":null,"resets_at":1894003200}}}"#,
        r#"{"rate_limits":{"seven_day":{"resets_at":1894003200},"five_hour":5}}"#,
        r#"{"rate_limits":null}"#,
        r#"{"version":"2.1.354"}"#,
    ] {
        assert_eq!(with_drawn_shares(other), other);
    }
}

/// No fixture holds the share of a limit that an account had used: in each status line of each
/// fixture of the crate the drawn number stands in its place. A failure names the file and the line,
/// and no value.
#[test]
fn no_fixture_holds_the_share_of_a_limit_that_an_account_had_used() {
    let mut folders = vec![crate_folder().join("fixtures")];
    let mut shares = 0;
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder)
            .unwrap_or_else(|why| panic!("{} does not read: {why}", folder.display()));
        for entry in entries {
            let path = entry
                .unwrap_or_else(|why| panic!("{} does not read: {why}", folder.display()))
                .path();
            if path.is_dir() {
                folders.push(path);
            } else if path.ends_with("status-line.jsonl") {
                let text = fs::read_to_string(&path)
                    .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
                for (number, line) in (1_usize..).zip(text.lines()) {
                    for (at, drawn) in shares_of(line) {
                        assert!(
                            line.get(at) == Some(drawn),
                            "line {number} of {} holds a share that no scrub drew",
                            path.display()
                        );
                        shares += 1;
                    }
                }
            }
        }
    }
    assert!(shares > 100, "the fixtures hold {shares} shares");
}

/// A name of a plugin among the leading tools is replaced: each name of the form
/// `<plugin>:<name>` becomes an invented name, the same name the same, and no part of it stays.
#[test]
fn the_plugin_of_a_leading_tool_is_replaced() {
    let mut scrubber = Scrubber::new(rules(), Vec::new());
    let mut report = Report::default();
    let line = r#"{"type":"attachment","attachment":{"type":"deferred_tools_delta","leadingTools":["a-plugin:a-skill","a-plugin:another","a-plugin:a-skill"]}}"#;
    let scrubbed = scrubber
        .line(line, &mut report)
        .unwrap_or_else(|why| panic!("the line scrubs: {why:?}"));
    let value: Value = serde_json::from_str(&scrubbed).unwrap();
    let leading: Vec<&str> = value["attachment"]["leadingTools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(
        leading,
        ["shop-backend", "media", "shop-backend"],
        "{scrubbed}"
    );
    assert!(!scrubbed.contains("a-plugin"), "{scrubbed}");
    assert_eq!(report.replaced.get(&LEADING), Some(&3), "{report:?}");
}

#[test]
fn each_key_has_one_class() {
    let mut classes: BTreeMap<String, Class> = BTreeMap::new();
    for (path, class) in named() {
        let first = *classes.entry(path.clone()).or_insert(class);
        assert_eq!(
            first, class,
            "{path} is named with two classes, and the first would hide the second"
        );
    }
    assert_eq!(rules().0.len(), classes.len());
}

/// The variable that names a recording of runs to scrub: a folder that holds a recording folder for
/// each run of one release of [`RELEASES`].
const RECORDING_OF_RUNS: &str = "HIVE_RECORDING_OF_RUNS";

/// A release recorded as a run for each case.
struct Release {
    /// The version of the harness that the runs name.
    version: &'static str,
    /// The fixtures of the runs, from the folder of this crate: a folder for each run, under the
    /// name of the run.
    folder: &'static str,
    /// The runs, in the order in which they were recorded. A run whose session another takes up
    /// comes before it.
    runs: &'static [&'static str],
    /// The calls of the runs that no point of their own ends, in the order of the runs.
    unended: &'static [Unended],
}

/// A call that no point of its own ends: its run, the last four characters of the harness's id of
/// the call, and how it ends, or `None` where it stays open.
type Unended = (&'static str, &'static str, Option<&'static str>);

/// The runs of release 2.1.346: a start with nothing done, a run of one call, the same session
/// taken up again and forked, two refusals, a change of the model, a run ended from outside, two
/// terminals that ran out and closed, a run that waited for a worker, a start with nothing done
/// under its own environment, and an interactive run of the person with the status line.
const RELEASE_2_1_346: Release = Release {
    version: "2.1.346",
    folder: "fixtures/hooks/release-2.1.346",
    runs: &[
        "h0-dry",
        "h1-base",
        "h2-resume",
        "h3-fork",
        "h4-refused",
        "h5-refused-none",
        "h6-model",
        "h7-killed",
        "h8-pty-ran-out",
        "h9-pty-closed",
        "h10-subagent-wait",
        "h11-dry-env",
        "i1-sitting",
    ],
    unended: UNENDED_2_1_346,
};

/// The runs of release 2.1.347, each with the hooks and the status line as `hive setup claude`
/// writes them, so that the harness runs a hook only at a point that the adapter reads: a start
/// that loads nothing of the person's and asks no model, a run without a terminal whose hooks that
/// do not wait slept before their shims, so that its teardown cancelled two of them before they
/// reached Hive, a run ended from outside while a command ran, and an interactive run of the
/// person with the status line through each case of the closings.
const RELEASE_2_1_347: Release = Release {
    version: "2.1.347",
    folder: "fixtures/hooks/release-2.1.347",
    runs: &["c0-init", "h1-async-teardown", "h2-killed", "i1-sitting"],
    unended: UNENDED_2_1_347,
};

/// A run of release 2.1.347 recorded apart from those of [`RELEASE_2_1_347`], and after them, with
/// the hooks as `hive setup claude` writes them: a run without a terminal whose agent made three
/// tasks in the harness's own list, moved them, deleted one, and started a worker that made a task
/// of its own and completed it. The worker's task took the next id of the list of the session, so
/// a worker keeps no list of its own.
const RELEASE_2_1_347_TASKS: Release = Release {
    version: "2.1.347",
    folder: "fixtures/hooks/release-2.1.347",
    runs: &["h3-tasks"],
    unended: &[],
};

/// The runs of release 2.1.354, with the hooks and the status line as `hive setup claude` writes
/// them: a start that asks no model, a run of one call, the same session taken up again and forked,
/// a run whose one call failed, a run whose hooks that do not wait slept before their shims, a run
/// ended from outside while a command ran, a run of the harness's own list of tasks as that of
/// [`RELEASE_2_1_347_TASKS`], and one interactive run of the person through each case of the
/// closings, a search of the web, plan mode, a compaction and a clear.
const RELEASE_2_1_354: Release = Release {
    version: "2.1.354",
    folder: "fixtures/hooks/release-2.1.354",
    runs: &[
        "c0-init",
        "h1-base",
        "h2-resume",
        "h3-fork",
        "h4-failure",
        "h1-async-teardown",
        "h2-killed",
        "h3-tasks",
        "i1-sitting",
    ],
    unended: UNENDED_2_1_354,
};

/// The releases recorded as a run for each case, a release recorded again for a case of its own
/// among them.
const RELEASES: &[Release] = &[
    RELEASE_2_1_346,
    RELEASE_2_1_347,
    RELEASE_2_1_347_TASKS,
    RELEASE_2_1_354,
];

/// The files of a run that its fixture takes: the hooks, and the status line where the run drew
/// one. The stream of a run that the harness ran without a terminal is the surface of block B32,
/// and is left out.
const RUN_FILES: &[&str] = &["hooks.jsonl", "status-line.jsonl"];

impl Views {
    /// The view of one run: links to the files of [`RUN_FILES`] that the run holds, and a
    /// `recording.json` that says the harness, the version and the system of the run's own and
    /// names the surfaces that the view holds, and no other.
    fn of_run(&self, run: &Path, name: &str) -> PathBuf {
        let view = self.0.join(name);
        fs::create_dir_all(&view)
            .unwrap_or_else(|why| panic!("the view {name} is not made: {why}"));
        let described: Value = serde_json::from_str(
            &fs::read_to_string(run.join("recording.json"))
                .unwrap_or_else(|why| panic!("the run {name} holds no recording.json: {why}")),
        )
        .unwrap_or_else(|why| panic!("recording.json of the run {name} is no JSON: {why}"));
        let mut surfaces = Vec::new();
        for file in RUN_FILES {
            let from = run.join(file);
            if !from.is_file() {
                continue;
            }
            fs::hard_link(&from, view.join(file)).unwrap_or_else(|why| {
                panic!("{file} of the run {name} is not linked into its view, which copies nothing: {why}")
            });
            surfaces.push(if *file == "hooks.jsonl" {
                "hook_command"
            } else {
                "status_line"
            });
        }
        let kept = |key: &str| {
            described
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("recording.json of the run {name} names no {key}"))
                .to_owned()
        };
        let recording = serde_json::json!({
            "harness": kept("harness"),
            "version": kept("version"),
            "system": kept("system"),
            "surfaces": surfaces,
        });
        fs::write(view.join("recording.json"), format!("{recording:#}\n")).unwrap_or_else(|why| {
            panic!("recording.json of the view {name} is not written: {why}")
        });
        view
    }
}

/// The release of [`RELEASES`] whose runs a recording of runs holds, each run in a folder of its
/// name whose `recording.json` names the version of the release.
fn release_of(recording: &Path) -> &'static Release {
    let version_of = |run: &str| {
        let text = fs::read_to_string(recording.join(run).join("recording.json")).ok()?;
        let described: Value = serde_json::from_str(&text).ok()?;
        described
            .get("version")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    RELEASES
        .iter()
        .find(|release| {
            release
                .runs
                .iter()
                .all(|run| version_of(run).as_deref() == Some(release.version))
        })
        .unwrap_or_else(|| {
            panic!(
                "{RECORDING_OF_RUNS} names no folder that holds each run of a release, with the version of the release"
            )
        })
}

/// The runs of a release become their fixtures, one folder for each run, with one scrubber, so that
/// one id of the recording is one id in every run: the session that a run takes up again is the
/// session of the run before it. It runs only where `HIVE_RECORDING_OF_RUNS` names the folder of
/// the runs, as `a_recording_becomes_the_first_fixtures` does for its variable, and writes the
/// fixture of each run of the release whose runs the recording holds, once: a release recorded
/// again for a case of its own adds its runs beside those of the first recording.
#[test]
fn a_recording_of_runs_becomes_their_fixtures() {
    let Some(recording) = env::var_os(RECORDING_OF_RUNS).filter(|named| !named.is_empty()) else {
        return;
    };
    let recording = PathBuf::from(recording);
    let release = release_of(&recording);
    let fixtures = crate_folder().join(release.folder);
    for run in release.runs {
        assert!(
            !fixtures.join(run).exists(),
            "{}/{run} exists: a fixture is written once, so remove it to scrub again",
            release.folder
        );
    }
    let views = Views::named("runs");
    let mut written = Written(release.runs.iter().map(|run| fixtures.join(run)).collect());
    let mut scrubber = Scrubber::new(rules(), Vec::new());
    for run in release.runs {
        let view = views.of_run(&recording.join(run), run);
        let folder = fixtures.join(run);
        let report = scrubber
            .folder(&view, &folder)
            .unwrap_or_else(|why| panic!("the run {run} does not scrub: {why}"));
        draw_shares(&folder);
        println!("{run}: {}", counted(&report));
    }
    let root = checkout();
    let own = check::own_names(&root)
        .unwrap_or_else(|why| panic!("the names to look for do not read: {why}"));
    let mut findings = Vec::new();
    for run in release.runs {
        for file in ["recording.json", SCRUBBED].iter().chain(RUN_FILES) {
            let path = Path::new("crates/hive-claude")
                .join(release.folder)
                .join(run)
                .join(file);
            let Ok(bytes) = fs::read(root.join(&path)) else {
                continue;
            };
            findings.extend(check::check(&path, &bytes, Some(&root), &own));
        }
    }
    let listed: Vec<String> = findings
        .iter()
        .map(|finding| {
            format!(
                "{}:{} breaks the rule {}",
                finding.file.display(),
                finding.line,
                finding.rule
            )
        })
        .collect();
    assert!(
        listed.is_empty(),
        "the scrubbed fixtures break the rules of the check:\n{}",
        listed.join("\n")
    );
    written.0.clear();
}

/// Each line of a file of a fixture that is not empty, with its number, read as JSON.
fn lines_of(fixture: &str, file: &str) -> Vec<(usize, Value)> {
    let path = crate_folder().join(fixture).join(file);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
    (1..)
        .zip(text.lines())
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(number, line)| {
            let value = serde_json::from_str(line).unwrap_or_else(|why| {
                panic!("line {number} of {} is no JSON: {why}", path.display())
            });
            (number, value)
        })
        .collect()
}

/// The point of a line of the recorder of the hooks.
fn point_of(line: &Value) -> &str {
    line.get("point")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// A text of a recorded input, where the input holds one under the key.
fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

/// The harness's id of a text of a fixture.
fn external(text: &str) -> ExternalId {
    ExternalId::from_reported(text)
        .unwrap_or_else(|error| panic!("{text} is an external id: {error:?}"))
}

/// The time of the clock of the tests over the fixtures: the base time of the kit, in whose first
/// second a scrub puts the first time of a recording.
fn start() -> Timestamp {
    Timestamp::from_unix_millis(BASE_MS)
        .unwrap_or_else(|error| panic!("the base time of the kit is a time: {error:?}"))
}

/// The node that the recorded hooks came from.
fn node() -> NodeId {
    NodeId::new(start(), [7; RANDOM_BYTES])
}

/// What Hive holds of the sessions of a recording as it takes the events of its hooks, one after
/// the other: the starts that it took, the calls and the requests that stand open, in the order of
/// the hooks, as the daemon answers them in the order of their stamps, and the ends of each turn. A
/// call is paired with its end by the harness's id of the call whatever their order, as the daemon
/// pairs them, so a call whose end came first does not stand. Hive launched no session of a
/// recording, since the person started each, so it ended none either: an end that
/// the harness reported is no end that Hive made, and a session that the person takes up again
/// ends again, as the daemon has it.
#[derive(Default)]
struct Taken {
    started: Mutex<BTreeSet<SessionId>>,
    open: Mutex<BTreeMap<SessionId, Standing>>,
    finished: Mutex<BTreeSet<(SessionId, ExternalId)>>,
    ends: Mutex<BTreeMap<(SessionId, TurnId), Vec<EndedTurn>>>,
}

impl Taken {
    fn take(&self, events: &[Event]) {
        for event in events {
            let Some(session) = event.session else {
                continue;
            };
            if let Data::SessionStarted(_) = &event.data {
                self.started
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(session);
            }
            if let (Data::TurnEnded(ended), Some(agent), Some(turn)) =
                (&event.data, event.agent, event.turn)
            {
                let end = TurnEnd {
                    at: event.at,
                    cause: ended.cause,
                };
                self.ends
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .entry((session, turn))
                    .or_default()
                    .push(EndedTurn::new(agent, end));
            }
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let open = open.entry(session).or_default();
            let mut ended = self.finished.lock().unwrap_or_else(PoisonError::into_inner);
            match (&event.data, event.agent, event.turn) {
                (Data::ToolCalled(called), Some(agent), Some(turn))
                    if called
                        .harness_id
                        .as_ref()
                        .is_none_or(|id| !ended.contains(&(session, id.clone()))) =>
                {
                    open.calls.push(OpenCall::new(
                        called.harness_id.clone(),
                        called.tool.clone(),
                        agent,
                        turn,
                    ));
                }
                (Data::ToolFinished(finished), _, _) => {
                    ended.extend(finished.harness_id.clone().map(|id| (session, id)));
                    open.calls
                        .retain(|call| call.harness_id != finished.harness_id);
                }
                (Data::PermissionRequested(requested), Some(agent), Some(turn)) => open
                    .requests
                    .push(OpenRequest::new(requested.tool.clone(), agent, turn)),
                (Data::PermissionDecided(decided), Some(agent), _) => open
                    .requests
                    .retain(|request| (request.agent, &request.tool) != (agent, &decided.tool)),
                _ => {}
            }
        }
    }

    /// The calls that stand open in every session, by the harness's id of each.
    fn open_calls(&self) -> BTreeSet<String> {
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .flat_map(|open| &open.calls)
            .filter_map(|call| call.harness_id.as_ref().map(|id| id.as_str().to_owned()))
            .collect()
    }
}

impl Known for Taken {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&session)
    }

    fn standing(&self, session: SessionId) -> Standing {
        self.open
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .cloned()
            .unwrap_or_default()
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(session, turn))
            .cloned()
            .unwrap_or_default()
    }
}

/// What the adapter makes of the input of a recorded hook, at the start of the tests and with
/// entropy of the seed 7, with what Hive took before it.
fn observed(input: &Value, known: &dyn Known) -> Observed {
    let bytes = serde_json::to_vec(input)
        .unwrap_or_else(|why| panic!("an input of the fixture is JSON: {why}"));
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, known);
    ClaudeCode::observing()
        .observe(Input::new(&Source::Hook, &bytes), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads no hook: {error:?}"))
}

/// What a recording of hooks gave, read in order: the events of each kind, and each skip by what
/// it says, a point not read by its name.
#[derive(Default, Debug, PartialEq, Eq)]
struct Tally {
    events: BTreeMap<&'static str, usize>,
    skipped: BTreeMap<String, usize>,
}

impl Tally {
    /// A tally of these counts, for the expected one of a fixture.
    fn of(events: &[(&'static str, usize)], skipped: &[(&str, usize)]) -> Self {
        Self {
            events: events.iter().copied().collect(),
            skipped: skipped
                .iter()
                .map(|(what, count)| ((*what).to_owned(), *count))
                .collect(),
        }
    }
}

/// What a skip says, for a tally.
fn said(skipped: &Skipped) -> String {
    match skipped {
        Skipped::PointNotRead { point } => format!("not read: {}", point.as_str()),
        Skipped::BadId { what } | Skipped::Unreadable { what } | Skipped::NoId { what } => {
            (*what).to_owned()
        }
        other => format!("{other:?}"),
    }
}

/// The harness's id that keys an event of a kind keyed by its occurrence, as the module doc of
/// `hive_claude::hooks` says: `Some` of the id of the input that keys it, or `None` where its id
/// is made.
fn key_of<'a>(kind: &str, point: &str, input: &'a Value) -> Option<&'a str> {
    let named = |key: &str| {
        Some(text(input, key).unwrap_or_else(|| panic!("{point} names no {key} for {kind}")))
    };
    match kind {
        "session.started" => named("session_id"),
        // An end at no prompt names no id of the harness, and has a made id.
        "session.ended" => text(input, "prompt_id"),
        "turn.started" => named("prompt_id"),
        "agent.started" | "agent.finished" => named("agent_id"),
        "tool.called" | "tool.finished" | "permission.decided" => named("tool_use_id"),
        "skill.loaded" if point == "PostToolUse" => named("tool_use_id"),
        _ => None,
    }
}

/// Reads the recorded hooks of a fixture in order, as the daemon takes them, and holds each event
/// to the rules of the module doc of `hive_claude::hooks`: the source, the time and the node of
/// the hook, the tree of the session that the person started, the worker of `agent_id`, the turn
/// of `prompt_id`, and the key that the input gives, or for a closing the key of a call that
/// stood open before the hook. It gives the tally of what the hooks gave.
fn read_hooks(fixture: &str) -> Tally {
    let mut tally = Tally::default();
    read_hooks_into(fixture, &Taken::default(), &mut tally);
    tally
}

/// Reads the recorded hooks of a fixture as [`read_hooks`] does, with what Hive took before them,
/// into a tally.
fn read_hooks_into(fixture: &str, taken: &Taken, tally: &mut Tally) {
    let declared = declaration();
    for (number, line) in lines_of(fixture, "hooks.jsonl") {
        let point = point_of(&line);
        let input = &line["input"];
        assert_eq!(
            text(input, "hook_event_name"),
            Some(point),
            "{fixture} line {number}: the recorder names the point of its input"
        );
        let open_before = taken.open_calls();
        let observed = observed(input, taken);
        taken.take(&observed.events);
        assert_eq!(
            observed.warnings,
            [Warning::NoVersion],
            "{fixture} line {number}"
        );
        for skipped in &observed.skipped {
            *tally.skipped.entry(said(skipped)).or_default() += 1;
        }
        let session = external(
            text(input, "session_id")
                .unwrap_or_else(|| panic!("{fixture} line {number} names no session")),
        );
        let tree = Tree::by_hand(&declared.harness, declared.session_ids, node(), &session);
        let worker = text(input, "agent_id").map(|id| AgentId::worker(tree.session, &external(id)));
        let turn = text(input, "prompt_id").map(|id| TurnId::derived(tree.session, &external(id)));
        for event in &observed.events {
            let kind = event.data.name();
            let at = format!("{fixture} line {number}, {point}, {kind}");
            assert_eq!(
                (&event.source, event.at, event.node, event.run),
                (&Source::Hook, start(), node(), Some(tree.run)),
                "{at}"
            );
            let place = match kind {
                "agent.started" | "agent.finished" => (worker, None, None),
                "session.started" | "session.reported" | "session.ended" | "session.resumed"
                | "session.compacted" => (Some(tree.agent), Some(tree.session), None),
                _ => (Some(worker.unwrap_or(tree.agent)), Some(tree.session), turn),
            };
            assert_eq!(
                (event.agent, event.session, event.turn),
                place,
                "{at}: the agent, the session and the turn"
            );
            assert_eq!(event.actor, None, "{at}: Hive knows no person here");
            let closing = matches!(point, "Stop" | "StopFailure" | "Interrupt")
                && matches!(kind, "tool.finished" | "permission.decided");
            if closing {
                let key = event.data.key().map(ExternalId::as_str);
                assert!(
                    key.is_some_and(|key| open_before.contains(key)) && event.id.is_derived(),
                    "{at}: a closing is keyed by a call that stood open, {key:?}"
                );
            } else if event.data.keying() == Keying::Occurrence {
                let key = key_of(kind, point, input);
                assert_eq!(
                    event.data.key().map(ExternalId::as_str),
                    key,
                    "{at}: the key"
                );
                assert_eq!(event.id.is_derived(), key.is_some(), "{at}: the id");
            }
            match &event.data {
                Data::SessionStarted(started) => {
                    let folder = text(input, "cwd")
                        .unwrap_or_else(|| panic!("{at}: a start that names no folder"));
                    assert_eq!(
                        (&started.harness, started.workspace),
                        (&harness(), WorkspaceId::derived(node(), folder)),
                        "{at}"
                    );
                }
                Data::AgentStarted(started) => {
                    let role = text(input, "agent_type").unwrap_or_default();
                    let name = if role.is_empty() {
                        "worker".to_owned()
                    } else {
                        role.to_ascii_lowercase()
                    };
                    let name: AgentName = name.parse().unwrap_or_else(|error| {
                        panic!("{at}: {name} is no name of an agent: {error:?}")
                    });
                    assert_eq!(
                        (started.parent, &started.name, started.hosting),
                        (Some(tree.agent), &name, Hosting::InSession),
                        "{at}"
                    );
                    assert_eq!(
                        started.role,
                        ReportedName::from_reported(role).map(|name| AgentRole::Reported { name }),
                        "{at}: the role keeps the type as the harness spelled it"
                    );
                }
                Data::AgentFinished(finished) => {
                    assert_eq!(finished.outcome, AgentOutcome::Done, "{at}");
                }
                Data::TurnEnded(ended) => {
                    let listed = |key: &str| input[key].as_array().map(|list| list.len() as u64);
                    let listed = listed("background_tasks").zip(listed("session_crons"));
                    let said = (ended.goes_on.as_ref()).map(|on| {
                        let work = on.background.iter().map(|one| one.count.get()).sum();
                        (work, on.timed_prompts.get())
                    });
                    assert_eq!(said, listed, "{at}: each piece of work counts once");
                    assert_eq!(said.is_some(), point == "Stop", "{at}: each Stop says it");
                    let known = |on: &GoesOn| {
                        (on.background.iter()).all(|one| one.kind != BackgroundKind::Other)
                    };
                    assert!(ended.goes_on.as_ref().is_none_or(known), "{at}: the kinds");
                }
                _ => {}
            }
            *tally.events.entry(kind).or_default() += 1;
        }
        if HookPoint::named(point).is_some() {
            assert_eq!(
                observed.seen.first().map(|seen| seen.session),
                Some(tree.session),
                "{fixture} line {number}: the session was seen"
            );
        } else {
            assert_eq!(
                (observed.events.len(), observed.skipped.as_slice()),
                (0, [not_read(point)].as_slice()),
                "{fixture} line {number}: a point that the adapter does not read"
            );
        }
    }
}

/// The hooks of each tested version map to their expected events: those of the first session of
/// release 2.1.332, and those of the runs of releases 2.1.346, 2.1.347 and 2.1.354, each release read
/// in the order of its runs with what Hive took before, so that the run that takes a session up again
/// finds its start held. The counts follow the table of the module doc of `hive_claude::hooks`
/// point by point; each event is held to its source, its tree, its turn and its key by
/// [`read_hooks_into`].
#[test]
fn each_recorded_payload_of_each_supported_version_maps_to_its_expected_events() {
    let tested: Vec<&str> = hive_claude::versions::TESTED
        .iter()
        .map(|(first, last)| {
            assert_eq!(first, last, "each range is one version, as B04 asks");
            *first
        })
        .collect();
    assert_eq!(tested, ["2.1.332", "2.1.346", "2.1.347", "2.1.354"]);
    let mut recordings = vec![("2.1.332", crate_folder().join(HOOKS).join("recording.json"))];
    for release in RELEASES {
        recordings.extend(release.runs.iter().map(|run| {
            let folder = crate_folder().join(release.folder).join(run);
            (release.version, folder.join("recording.json"))
        }));
    }
    for (version, recording) in recordings {
        let described: Value = serde_json::from_str(
            &fs::read_to_string(&recording)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", recording.display())),
        )
        .unwrap_or_else(|why| panic!("{} is no JSON: {why}", recording.display()));
        assert_eq!(described["version"], version, "the fixture of {version}");
    }
    let tally = read_hooks(HOOKS);
    // The first session of release 2.1.332: one start and one end, four prompts, the slash command
    // of a skill, seven calls of which two asked, two workers, and four ends of a turn. The two
    // skills of the person's slash command ran forked: each stopped with an empty agent_type and
    // never started, and gives nothing.
    let expected = Tally::of(
        &[
            ("agent.finished", 2),
            ("agent.started", 2),
            ("permission.decided", 7),
            ("permission.requested", 2),
            ("session.ended", 1),
            ("session.reported", 1),
            ("session.started", 1),
            ("skill.loaded", 1),
            ("tool.called", 7),
            ("tool.finished", 7),
            ("tool.reported", 7),
            ("turn.ended", 4),
            ("turn.started", 4),
        ],
        &[
            ("a stop of a sub-agent of an empty type", 2),
            ("not read: InstructionsLoaded", 1),
            ("not read: MessageDisplay", 8),
            ("not read: PostToolBatch", 5),
        ],
    );
    assert_eq!(tally, expected, "what the hooks of the first session gave");

    let tally = read_runs(&RELEASE_2_1_346);
    // The runs of release 2.1.346: 14 starts, of which the resume of the base run is resumed and
    // the start after the compaction of the interactive run gives nothing; 12 ends, each read, two
    // of them at no prompt; 26 prompts, the slash command of a skill and a skill that the model
    // loaded; 23 calls, of which 16 ended and one failed at their own points, three were refused
    // and one interrupted at the points that ended their turns, and two stand open, of the run
    // ended from outside and of the terminal closed under its run; 20 stops and 2 interrupts end
    // their turns; 3 workers, and 11 stops of the harness's own agents give nothing.
    let expected = Tally::of(
        &[
            ("agent.finished", 3),
            ("agent.started", 3),
            ("permission.decided", 20),
            ("permission.requested", 9),
            ("session.compacted", 1),
            ("session.ended", 12),
            ("session.reported", 12),
            ("session.resumed", 1),
            ("session.started", 12),
            ("skill.loaded", 2),
            ("tool.called", 23),
            ("tool.finished", 21),
            ("tool.reported", 17),
            ("turn.ended", 22),
            ("turn.started", 26),
        ],
        &[
            ("a stop of a sub-agent of an empty type", 11),
            ("not read: MessageDisplay", 21),
            ("not read: Notification", 8),
            ("not read: PostModelSwitch", 3),
            ("not read: PostToolBatch", 19),
            ("not read: PreCompact", 1),
            ("not read: PreModelSwitch", 3),
            ("not read: PreSkillShellCommand", 2),
            ("not read: Setup", 2),
        ],
    );
    assert_eq!(
        tally, expected,
        "what the hooks of the runs of release 2.1.346 gave"
    );

    let tally = read_runs(&RELEASE_2_1_347);
    // The runs of release 2.1.347, with the hooks as setup writes them, so that no point comes that
    // the adapter does not read: 4 starts; 3 ends, one of them at no prompt, of the start that
    // asked no model, and none of the run ended from outside; 15 prompts, of which the interactive
    // run gives one turn twice, where the person typed while a command ran, and a turn to the
    // notice of each of two tasks in the background; 14 calls, of which 9 ended at their own
    // points, three were refused at the points that ended their turns, by a rule and a hook at
    // `Stop` and by the person at `Interrupt`, one was interrupted where the person stopped it as
    // it ran, and one stands open, of the run ended from outside; 6 requests, of which the request
    // of the call interrupted stays undecided; 11 stops and 2 interrupts end their turns; one
    // worker, and 10 stops of the harness's own agents give nothing.
    let expected = Tally::of(
        &[
            ("agent.finished", 1),
            ("agent.started", 1),
            ("permission.decided", 12),
            ("permission.requested", 6),
            ("session.ended", 3),
            ("session.reported", 4),
            ("session.started", 4),
            ("tool.called", 14),
            ("tool.finished", 13),
            ("tool.reported", 9),
            ("turn.ended", 13),
            ("turn.started", 15),
        ],
        &[("a stop of a sub-agent of an empty type", 10)],
    );
    assert_eq!(
        tally, expected,
        "what the hooks of the runs of release 2.1.347 gave"
    );

    let tally = read_runs(&RELEASE_2_1_347_TASKS);
    // The run of release 2.1.347 of the harness's own list of tasks: one start, one end, one
    // prompt; 13 calls, each ended at its own point, two of them before their start, as hooks that
    // do not wait may come: two searches for tools, four calls of `TaskCreate`, six of
    // `TaskUpdate` and the call that started the worker; four tasks made, three by the session's
    // agent and one by its worker, and six changes, each to a status that the table holds; one
    // worker, and one stop ends the turn and closes nothing.
    let expected = Tally::of(
        &[
            ("agent.finished", 1),
            ("agent.started", 1),
            ("permission.decided", 13),
            ("session.ended", 1),
            ("session.reported", 1),
            ("session.started", 1),
            ("task.created", 4),
            ("task.updated", 6),
            ("tool.called", 13),
            ("tool.finished", 13),
            ("tool.reported", 13),
            ("turn.ended", 1),
            ("turn.started", 1),
        ],
        &[],
    );
    assert_eq!(
        tally, expected,
        "what the hooks of the run of the task list of release 2.1.347 gave"
    );

    let tally = read_runs(&RELEASE_2_1_354);
    // The runs of release 2.1.354, with the hooks as setup writes them: 11 starts, of which the
    // resume of the base run is resumed and the start after the compaction gives nothing; 9 ends,
    // one of them at the clear of the interactive run and none of the run ended from outside; 24
    // prompts, of which the interactive run gives one turn twice, where the person typed while a
    // command ran, and a turn to the notice of each of two tasks in the background; 32 calls, of
    // which 26 ended at their own points, one of them failed, four were refused at the points that
    // ended their turns, by a rule and a hook at `Stop` and twice by the person at `Interrupt`, one
    // was interrupted where the person stopped it as it ran, and one stands open, of the run ended
    // from outside; 8 requests, of which the request of the call interrupted stays undecided; 19
    // stops and 3 interrupts end their turns; the list of tasks as on release 2.1.347; two
    // workers, and one stop of the harness's own agent, at the compaction, gives nothing: this
    // release no longer runs one after each turn.
    let expected = Tally::of(
        &[
            ("agent.finished", 2),
            ("agent.started", 2),
            ("permission.decided", 30),
            ("permission.requested", 8),
            ("session.compacted", 1),
            ("session.ended", 9),
            ("session.reported", 9),
            ("session.resumed", 1),
            ("session.started", 9),
            ("task.created", 4),
            ("task.updated", 6),
            ("tool.called", 32),
            ("tool.finished", 31),
            ("tool.reported", 26),
            ("turn.ended", 22),
            ("turn.started", 24),
        ],
        &[("a stop of a sub-agent of an empty type", 1)],
    );
    assert_eq!(
        tally, expected,
        "what the hooks of the runs of release 2.1.354 gave"
    );
}

/// The run of the harness's own list of tasks mirrors the list: each task is made once, under the
/// id derived from the session and the harness's id of it, and then moved to each status that the
/// harness reported, in the order of the reports and by the agent that reported it. Of the three
/// tasks of the session's own agent the first two go through doing to done and the third is
/// dropped, and the task that its worker made, which took the next id of the same list, goes to
/// done, made and moved by the worker.
#[test]
fn the_recorded_task_list_is_mirrored_task_by_task() {
    for release in [&RELEASE_2_1_347_TASKS, &RELEASE_2_1_354] {
        mirrored_task_by_task(&format!("{}/h3-tasks", release.folder));
    }
}

/// Holds the mirror of the list of one run to the rules of
/// [`the_recorded_task_list_is_mirrored_task_by_task`].
fn mirrored_task_by_task(fixture: &str) {
    /// A task as the mirror gave it: who made it, and each move with who made that.
    type Mirrored = (Option<AgentId>, Vec<(TaskStatus, Option<AgentId>)>);
    let taken = Taken::default();
    let mut own = None;
    let mut ids = BTreeMap::new();
    let mut tasks: BTreeMap<String, Mirrored> = BTreeMap::new();
    for (_, line) in lines_of(fixture, "hooks.jsonl") {
        let observed = observed(&line["input"], &taken);
        taken.take(&observed.events);
        for event in &observed.events {
            match &event.data {
                Data::SessionStarted(_) => own = event.agent,
                Data::TaskCreated(created) => {
                    let harness_id = created.harness_id.clone().expect("a mirror names its id");
                    let at = event.session.expect("a mirror sits in a session");
                    assert_eq!(created.id, TaskId::derived(at, &harness_id));
                    assert_eq!(created.title, None);
                    assert_eq!(created.owner, event.agent);
                    let harness_id = harness_id.as_str().to_owned();
                    ids.insert(created.id, harness_id.clone());
                    let before = tasks.insert(harness_id.clone(), (created.owner, Vec::new()));
                    assert!(before.is_none(), "task {harness_id} is made once");
                }
                Data::TaskUpdated(updated) => {
                    let harness_id = ids.get(&updated.task).expect("a task moves once made");
                    assert_eq!(
                        updated.owner, event.agent,
                        "task {harness_id}: who moved it"
                    );
                    let task = tasks.get_mut(harness_id).expect("a task that was made");
                    task.1.push((updated.status, updated.owner));
                }
                _ => {}
            }
        }
    }
    assert!(own.is_some(), "the run started its session");
    let worker = tasks.get("4").and_then(|task| task.0);
    assert!(
        worker.is_some() && worker != own,
        "the worker owns its task"
    );
    let of = |agent, moves: &[TaskStatus]| -> Mirrored {
        (agent, moves.iter().map(|status| (*status, agent)).collect())
    };
    assert_eq!(
        tasks,
        BTreeMap::from([
            (
                "1".to_owned(),
                of(own, &[TaskStatus::Doing, TaskStatus::Done])
            ),
            (
                "2".to_owned(),
                of(own, &[TaskStatus::Doing, TaskStatus::Done])
            ),
            ("3".to_owned(), of(own, &[TaskStatus::Dropped])),
            ("4".to_owned(), of(worker, &[TaskStatus::Done])),
        ]),
        "each task made once and moved as the harness reported it"
    );
}

/// The hooks of the runs of a release, read in the order of the runs with what Hive took before,
/// into a tally.
fn read_runs(release: &Release) -> Tally {
    let taken = Taken::default();
    let mut tally = Tally::default();
    for run in release.runs {
        read_hooks_into(&format!("{}/{run}", release.folder), &taken, &mut tally);
    }
    tally
}

/// The calls of the runs of release 2.1.346 that no point of their own ends, by the run and the
/// last four characters of the harness's id of each, with how they end: at the `Stop` of a turn
/// whose question nobody could answer, refused; at the `Interrupt` with which the person refused
/// a question, refused; at the `Interrupt` with which the person stopped a command that they had
/// let run, interrupted; and open, where no point ends the turn, as in the run
/// ended from outside and the terminal closed under its run, whose `SessionEnd` closes nothing.
const UNENDED_2_1_346: &[Unended] = &[
    ("h4-refused", "Aace", Some("refused")),
    ("h5-refused-none", "aA3D", Some("refused")),
    ("h7-killed", "0AeE", None),
    ("h9-pty-closed", "A1AA", None),
    ("i1-sitting", "01ee", Some("interrupted")),
    ("i1-sitting", "AbEc", Some("refused")),
];

/// The calls of the runs of release 2.1.347 that no point of their own ends, as for
/// [`UNENDED_2_1_346`]: open, in the run ended from outside while its command ran; and in the
/// interactive run, refused at the `Interrupt` with which the person dismissed a question with
/// Esc, whose reason is that of a refusal, refused at the `Stop` of a turn whose call a deny rule
/// refused and of one whose call a hook of `PreToolUse` blocked, neither of which asked, and
/// interrupted at the `Interrupt` with which the person stopped a command that they had let run.
/// The request of that last call stands undecided: no point says that the person let it run.
const UNENDED_2_1_347: &[Unended] = &[
    ("h2-killed", "0ABB", None),
    ("i1-sitting", "0A3a", Some("refused")),
    ("i1-sitting", "AAce", Some("refused")),
    ("i1-sitting", "a0c1", Some("refused")),
    ("i1-sitting", "aAfD", Some("interrupted")),
];

/// The calls of the runs of release 2.1.354 that no point of their own ends: a call for each case of
/// [`UNENDED_2_1_347`], ended in the same way, and one call more of the interactive run, refused at
/// the `Interrupt` with which the person answered no to its request.
const UNENDED_2_1_354: &[Unended] = &[
    ("h2-killed", "0AcE", None),
    ("i1-sitting", "01af", Some("refused")),
    ("i1-sitting", "0Bad", Some("refused")),
    ("i1-sitting", "0Bcd", Some("interrupted")),
    ("i1-sitting", "0bBb", Some("refused")),
    ("i1-sitting", "ABEB", Some("refused")),
];

/// Each call of the runs of each release that no point of its own ends closes as its recording
/// says: refused where the harness refused it, interrupted where the person stopped it as it ran,
/// and open where nothing ended its turn. A closing is keyed by its call, at the turn of the call,
/// and a call refused gets the decision `deny` beside its end; a call interrupted gets none.
#[test]
fn the_calls_that_no_point_ends_close_as_the_recordings_say() {
    for release in RELEASES {
        closings_hold(release);
    }
}

/// The calls of the runs of a release that no point of their own ends are those of its list, each
/// ended as the list says, by the rules of
/// [`the_calls_that_no_point_ends_close_as_the_recordings_say`].
fn closings_hold(release: &Release) {
    let mut seen = Vec::new();
    for run in release.runs {
        let fixture = format!("{}/{run}", release.folder);
        let taken = Taken::default();
        let mut called = BTreeSet::new();
        let mut ended_at_their_points = BTreeSet::new();
        let mut closed: BTreeMap<String, (String, bool)> = BTreeMap::new();
        for (number, line) in lines_of(&fixture, "hooks.jsonl") {
            let point = point_of(&line).to_owned();
            let input = &line["input"];
            let observed = observed(input, &taken);
            taken.take(&observed.events);
            let short = |id: &ExternalId| {
                let id = id.as_str();
                id[id.len().saturating_sub(4)..].to_owned()
            };
            for event in &observed.events {
                match &event.data {
                    Data::ToolCalled(called_now) => {
                        called.extend(called_now.harness_id.as_ref().map(short));
                    }
                    Data::ToolFinished(finished) => {
                        let call = short(finished.harness_id.as_ref().unwrap_or_else(|| {
                            panic!("{fixture} line {number}: an end names its call")
                        }));
                        if matches!(point.as_str(), "Stop" | "StopFailure" | "Interrupt") {
                            let outcome = format!("{:?}", finished.outcome).to_lowercase();
                            closed.entry(call).or_default().0 = outcome;
                        } else {
                            ended_at_their_points.insert(call);
                        }
                    }
                    Data::PermissionDecided(decided)
                        if decided.verdict == PermissionVerdict::Deny =>
                    {
                        assert!(
                            matches!(point.as_str(), "Stop" | "StopFailure" | "Interrupt"),
                            "{fixture} line {number}: a refusal outside a closing"
                        );
                        let call = short(decided.harness_id.as_ref().unwrap_or_else(|| {
                            panic!("{fixture} line {number}: a decision names its call")
                        }));
                        closed.entry(call).or_default().1 = true;
                    }
                    _ => {}
                }
            }
        }
        for call in &called {
            if ended_at_their_points.contains(call) {
                continue;
            }
            let how = closed.get(call).map(|(outcome, denied)| {
                assert_eq!(
                    *denied,
                    outcome == "refused",
                    "{run} {call}: a refused call is denied, and an interrupted one is not decided"
                );
                outcome.as_str()
            });
            let stands = taken
                .open_calls()
                .iter()
                .any(|id| id.ends_with(call.as_str()));
            assert_eq!(
                how.is_none(),
                stands,
                "{run} {call}: open where nothing closed it"
            );
            seen.push((*run, call.clone(), how.map(str::to_owned)));
        }
    }
    let expected: Vec<(&str, String, Option<String>)> = release
        .unended
        .iter()
        .map(|(run, call, how)| (*run, (*call).to_owned(), how.map(str::to_owned)))
        .collect();
    assert_eq!(
        seen, expected,
        "the calls of release {} that no point ends",
        release.version
    );
}

/// The key of a profile that an envelope of Hive's own command names, invented.
const PROFILE: &str = "9c41d07be2a6f358";

/// What the adapter makes of the bytes of a recorded input of the status line, at the start of the
/// tests and with entropy of the seed 7. The bytes are the line as it was recorded, so that each
/// number reads as it is written.
fn status_of(bytes: &[u8]) -> Observed {
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let known = Taken::default();
    let cx = Cx::new(node(), &clock, &entropy, &known);
    ClaudeCode::observing()
        .observe(Input::new(&Source::StatusLine, bytes), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads no status line: {error:?}"))
}

/// Each recorded status of the first session of release 2.1.332 and of the interactive runs of
/// releases 2.1.346, 2.1.347 and 2.1.354 gives one reading of its session, bare as the harness hands it and
/// in the envelope of Hive's own command: the version that it states, which is tested, a window of
/// the limits for each that it holds, the context where its last request used any, the cache where
/// it says one, and the model, the effort, the cost and the size of the window, which every
/// reading of the recordings states from the first on. Nothing is skipped.
#[test]
fn each_recorded_status_gives_one_reading_of_its_session() {
    let sitting = |release: &Release| format!("{}/i1-sitting", release.folder);
    for (fixture, drawn) in [
        (HOOKS.to_owned(), 15),
        (sitting(&RELEASE_2_1_346), 49),
        (sitting(&RELEASE_2_1_347), 24),
        (sitting(&RELEASE_2_1_354), 38),
    ] {
        let fixture = fixture.as_str();
        let readings = read_statuses(fixture);
        assert_eq!(
            readings, drawn,
            "{fixture} drew its status line {drawn} times"
        );
    }
}

/// Reads each recorded status of a fixture by the rules of
/// [`each_recorded_status_gives_one_reading_of_its_session`], and counts them.
fn read_statuses(fixture: &str) -> usize {
    let path = crate_folder().join(fixture).join("status-line.jsonl");
    let recorded = fs::read_to_string(&path)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
    let mut readings = 0;
    for (number, line) in (1_usize..).zip(recorded.lines()) {
        if line.trim().is_empty() {
            continue;
        }
        let input: Value = serde_json::from_str(line)
            .unwrap_or_else(|why| panic!("line {number} is no JSON: {why}"));
        let wrapped = format!(r#"{{"profile":"{PROFILE}","status":{line}}}"#);
        for (bytes, profile) in [(line, None), (wrapped.as_str(), Some(PROFILE))] {
            let observed = status_of(bytes.as_bytes());
            assert!(
                observed.skipped.is_empty() && observed.warnings.is_empty(),
                "line {number}: {:?} {:?}",
                observed.skipped,
                observed.warnings
            );
            assert!(
                observed.tested.is_some(),
                "line {number}: its version is tested"
            );
            assert_eq!(observed.seen.len(), 1, "line {number}");
            let [event] = observed.events.as_slice() else {
                panic!("line {number} gave {} events", observed.events.len());
            };
            assert_eq!(event.source, Source::StatusLine);
            let Data::SessionStatusRead(read) = &event.data else {
                panic!("line {number} gave {}", event.data.name());
            };
            assert_eq!(
                read.harness_version.as_ref().map(ExternalId::as_str),
                text(&input, "version"),
                "line {number}"
            );
            let windows =
                input
                    .get("rate_limits")
                    .and_then(Value::as_object)
                    .map_or(0, |windows| {
                        windows
                            .values()
                            .filter(|window| {
                                window.get("used_percentage").is_some_and(Value::is_number)
                            })
                            .count()
                    });
            assert_eq!(read.limits.len(), windows, "line {number}");
            let used = input
                .pointer("/context_window/current_usage")
                .and_then(Value::as_object)
                .is_some_and(|usage| {
                    [
                        "input_tokens",
                        "cache_creation_input_tokens",
                        "cache_read_input_tokens",
                    ]
                    .iter()
                    .any(|key| {
                        usage
                            .get(*key)
                            .and_then(Value::as_u64)
                            .is_some_and(|n| n > 0)
                    })
                });
            assert_eq!(read.context.is_some(), used, "line {number}");
            assert_eq!(
                read.cache.is_some(),
                input.get("prompt_cache").is_some_and(Value::is_object),
                "line {number}"
            );
            assert!(
                read.model.is_some()
                    && read.effort.is_some()
                    && read.harness_cost.is_some()
                    && read.context_window.is_some(),
                "line {number}: {read:?}"
            );
            assert_eq!(read.profile.as_ref().map(ProfileKey::as_str), profile);
        }
        readings += 1;
    }
    readings
}

/// Every id of a sub-agent that the recorded hooks hold has the form that the doc of `HookInput`
/// states: 17 characters, `a` and 16 hexadecimal digits in lower case. A failure names the line
/// and the length, and no value of the fixture.
#[test]
fn each_recorded_id_of_a_worker_is_a_and_16_hexadecimal_digits() {
    let mut ids = 0;
    for (number, line) in lines_of(HOOKS, "hooks.jsonl") {
        let Some(id) = text(&line["input"], "agent_id") else {
            continue;
        };
        let digits = id.get(1..).unwrap_or_default();
        assert!(
            id.len() == 17
                && id.starts_with('a')
                && digits
                    .bytes()
                    .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
            "line {number}: an agent_id of {} characters is not `a` and 16 hexadecimal digits",
            id.len()
        );
        ids += 1;
    }
    assert_eq!(ids, 12, "the recorded hooks that name a sub-agent");
}
