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
//! The tests over the fixtures run everywhere, CI among them. The adapter reads every recorded
//! hook of the four points that it reads into its events, and skips every other point as one that
//! it does not read yet. The test of C8 in `keys.rs` reads the same fixtures for the keys of the
//! keyed kinds.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use hive_adapter::{Adapter, Cx, Input, Known, Observed, Tree, Warning};
use hive_claude::adapter::{ClaudeCode, declaration, harness};
use hive_claude::hooks::not_read_yet;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, EventId, EventKey, KindName, Source, agent, session};
use hive_core::id::{
    AgentId, ExternalId, NodeId, RANDOM_BYTES, ReportedName, SessionId, WorkspaceId,
};
use hive_core::name::AgentName;
use hive_core::spine::{AgentOutcome, AgentRole, EndCause, Hosting};
use hive_core::time::Timestamp;
use hive_testkit::scrub::check;
use hive_testkit::scrub::{BASE_MS, Class, Report, Rules, SCRUBBED, Scrubber, Sort};
use serde_json::Value;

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
    ("input.session_crons[].id", Class::Id),
    ("input.session_crons[].schedule", Class::Text),
    ("input.session_crons[].recurring", Class::Keep),
    ("input.session_crons[].prompt", Class::Text),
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
];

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
        let folder = env::temp_dir().join(format!("hive-claude-recording-{}", process::id()));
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

/// The points of the hooks that the adapter reads (the module doc of `hive_claude::hooks`).
const READ: &[&str] = &[
    "SessionStart",
    "SubagentStart",
    "SubagentStop",
    "SessionEnd",
];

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

/// Hive launched no session of the recording and ended none: the person started it. Each hook is
/// read alone, so Hive holds the start of no session.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// What the adapter makes of the input of a recorded hook, at the start of the tests and with
/// entropy of the seed 7.
fn observed(input: &Value) -> Observed {
    let bytes = serde_json::to_vec(input)
        .unwrap_or_else(|why| panic!("an input of the fixture is JSON: {why}"));
    let clock = SimulatedClock::new(start());
    let entropy = SeededEntropy::new(7);
    let cx = Cx::new(node(), &clock, &entropy, &Nothing);
    ClaudeCode::observing()
        .observe(Input::new(&Source::Hook, &bytes), &cx)
        .unwrap_or_else(|error| panic!("the adapter reads no hook: {error:?}"))
}

#[test]
fn each_recorded_hook_of_a_point_that_is_read_gives_its_events() {
    let hooks = lines_of(HOOKS, "hooks.jsonl");
    // The workers whose start the recording holds.
    let started: BTreeSet<&str> = hooks
        .iter()
        .filter(|(_, line)| point_of(line) == "SubagentStart")
        .filter_map(|(_, line)| text(&line["input"], "agent_id"))
        .collect();
    let declared = declaration();
    let mut read: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unstarted = Vec::new();
    for (number, line) in &hooks {
        let point = point_of(line);
        if !READ.contains(&point) {
            continue;
        }
        let input = &line["input"];
        assert_eq!(
            text(input, "hook_event_name"),
            Some(point),
            "line {number}: the recorder names the point of its input"
        );
        let observed = observed(input);
        assert!(
            observed.skipped.is_empty(),
            "line {number}, {point}, was skipped: {:?}",
            observed.skipped
        );
        assert_eq!(observed.warnings, [Warning::NoVersion], "line {number}");
        let [event] = observed.events.as_slice() else {
            panic!(
                "line {number}, {point}, gave {} events, not one",
                observed.events.len()
            );
        };
        let harness_id = external(
            text(input, "session_id").unwrap_or_else(|| panic!("line {number} names no session")),
        );
        let tree = Tree::by_hand(&declared.harness, declared.session_ids, node(), &harness_id);
        assert_eq!(
            (&event.source, event.at, event.node, event.actor.as_ref()),
            (&Source::Hook, start(), node(), None),
            "line {number}, {point}"
        );
        match point {
            "SessionStart" => {
                let folder = text(input, "cwd")
                    .unwrap_or_else(|| panic!("line {number}, SessionStart, names no folder"));
                let started = session::Started {
                    harness: harness(),
                    workspace: WorkspaceId::derived(node(), folder),
                    harness_id: Some(harness_id.clone()),
                };
                assert_eq!(
                    event.data,
                    Data::SessionStarted(started),
                    "line {number}, SessionStart"
                );
                let key = EventKey {
                    session: tree.session,
                    kind: KindName::of::<session::Started>(),
                    harness_id,
                };
                assert_eq!(
                    event.id,
                    EventId::derived(&key),
                    "line {number}: the start is keyed by the harness's id of the session"
                );
                assert_eq!(
                    (event.run, event.agent, event.session),
                    (Some(tree.run), Some(tree.agent), Some(tree.session)),
                    "line {number}, SessionStart"
                );
            }
            "SessionEnd" => {
                let key = EventKey {
                    session: tree.session,
                    kind: KindName::of::<session::Ended>(),
                    harness_id: harness_id.clone(),
                };
                assert_eq!(
                    event.data,
                    Data::SessionEnded(session::Ended {
                        cause: EndCause::Closed {},
                        harness_id: Some(harness_id),
                    }),
                    "line {number}, SessionEnd"
                );
                assert_eq!(
                    event.id,
                    EventId::derived(&key),
                    "line {number}: the end is keyed by the harness's id of the session"
                );
                assert_eq!(
                    (event.run, event.agent, event.session),
                    (Some(tree.run), Some(tree.agent), Some(tree.session)),
                    "line {number}, SessionEnd"
                );
            }
            _ => {
                let id = text(input, "agent_id")
                    .unwrap_or_else(|| panic!("line {number}, {point}, names no agent"));
                let worker = AgentId::worker(tree.session, &external(id));
                assert_eq!(
                    (event.run, event.agent, event.session),
                    (Some(tree.run), Some(worker), None),
                    "line {number}, {point}: the worker of its agent_id, hosted in the session"
                );
                let named = agent::Worker {
                    session: tree.session,
                    harness_id: external(id),
                };
                let kind = if point == "SubagentStart" {
                    KindName::of::<agent::Started>()
                } else {
                    KindName::of::<agent::Finished>()
                };
                let key = EventKey {
                    session: tree.session,
                    kind,
                    harness_id: external(id),
                };
                assert_eq!(
                    event.id,
                    EventId::derived(&key),
                    "line {number}, {point}: keyed by the session and the worker's agent_id"
                );
                let role = text(input, "agent_type").unwrap_or_default();
                if point == "SubagentStart" {
                    let Data::AgentStarted(started) = &event.data else {
                        panic!("line {number}, SubagentStart, gave {:?}", event.data);
                    };
                    let name = if role.is_empty() {
                        "worker".to_owned()
                    } else {
                        role.to_ascii_lowercase()
                    };
                    let name: AgentName = name.parse().unwrap_or_else(|error| {
                        panic!("line {number}: {name} is no name of an agent: {error:?}")
                    });
                    assert_eq!(started.parent, Some(tree.agent), "line {number}");
                    assert_eq!(
                        started.name, name,
                        "line {number}: the worker is named by its role"
                    );
                    assert_eq!(
                        started.role,
                        ReportedName::from_reported(role).map(|name| AgentRole::Reported { name }),
                        "line {number}: the role keeps the type as the harness spelled it"
                    );
                    assert_eq!(started.hosting, Hosting::InSession, "line {number}");
                    assert_eq!(started.worker, Some(named), "line {number}");
                    assert!(
                        started.step.is_none()
                            && started.template.is_none()
                            && started.brief.is_none(),
                        "line {number}"
                    );
                } else {
                    assert_eq!(
                        event.data,
                        Data::AgentFinished(agent::Finished {
                            outcome: AgentOutcome::Done,
                            worker: Some(named),
                        }),
                        "line {number}, SubagentStop"
                    );
                    if role.is_empty() && !started.contains(id) {
                        unstarted.push(*number);
                    }
                }
            }
        }
        *read.entry(point).or_default() += 1;
    }
    let read: Vec<(&str, usize)> = read.into_iter().collect();
    assert_eq!(
        read,
        [
            ("SessionEnd", 1),
            ("SessionStart", 1),
            ("SubagentStart", 2),
            ("SubagentStop", 4),
        ],
        "the recorded hooks of the points that the adapter reads"
    );
    // The two skills of the person's slash command ran forked: each ended with an empty
    // agent_type and never started, and each end is read as the end of the worker of its id.
    assert_eq!(
        unstarted.len(),
        2,
        "the stops with an empty agent_type and no start, at the lines {unstarted:?}"
    );
}

#[test]
fn each_recorded_hook_of_another_point_is_skipped_as_one_not_read_yet() {
    let mut skipped = 0;
    for (number, line) in lines_of(HOOKS, "hooks.jsonl") {
        let point = point_of(&line);
        if READ.contains(&point) {
            continue;
        }
        let observed = observed(&line["input"]);
        assert!(
            observed.events.is_empty(),
            "line {number}, {point}: {:?}",
            observed.events
        );
        assert_eq!(
            observed.skipped,
            [not_read_yet(point)],
            "line {number}, {point}: an input of the harness that reads, of a point that the adapter does not read yet"
        );
        assert_eq!(observed.warnings, [Warning::NoVersion], "line {number}");
        skipped += 1;
    }
    assert_eq!(skipped, 39, "the recorded hooks of the other points");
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
