//! The conventions that the export follows: the OpenTelemetry semantic conventions for
//! generative-AI systems, at the version written here, and the attributes of Hive's own.
//!
//! This module is the one table of the names that Hive writes out. A fact that the conventions
//! name goes out under their name; a fact of Hive's that they do not name goes out under a key
//! of [`hive`], named after the field of `hive-core` that holds it. The names that Hive takes in
//! from a harness are read in the adapter of that harness and become fields of `hive-core`, so
//! the fields of `hive-core` are the one vocabulary between what comes in and what goes out.
//!
//! The version of the conventions is sent with every batch, in the attribute
//! [`hive::GEN_AI_CONVENTIONS`] of the scope ([`SCOPE_ATTRIBUTES`]), and in the URL of their
//! schema once they publish one ([`SCHEMA_URL`]). Moving to a later version is a change of this
//! module, of its tests and of the page of observability, which names the version, and of nothing
//! else.
//!
//! [`KEYS`] is the table of every key that the export may write. The keys of content that the
//! conventions name ([`CONTENT_KEYS`]) are not in it, and the export never writes them.

/// The version of the semantic conventions for generative-AI systems that the export follows:
/// the first release of their own repository, which builds on version 1.45.0 of the core
/// conventions.
pub const GEN_AI_CONVENTIONS: &str = "0.1.0";

/// The URL of the schema of [`GEN_AI_CONVENTIONS`]. That release publishes none, and the URL of
/// the core conventions would claim their names for keys that the core no longer holds, so the
/// export sends no URL of a schema until the conventions publish one.
pub const SCHEMA_URL: Option<&str> = None;

/// The name of the scope of everything that the export sends.
pub const SCOPE: &str = "hive";

/// The value of `service.name` on the resource.
pub const SERVICE: &str = "hive";

/// The keys of the conventions that the export writes, and no others.
pub mod key {
    /// The operation of a span: [`super::operation`].
    pub const OPERATION_NAME: &str = "gen_ai.operation.name";
    /// The provider of a model, such as `anthropic`.
    pub const PROVIDER_NAME: &str = "gen_ai.provider.name";
    /// The name of an agent, or of the workflow of a run.
    pub const AGENT_NAME: &str = "gen_ai.agent.name";
    /// The harness's own id of a session, which the conventions call a conversation.
    pub const CONVERSATION_ID: &str = "gen_ai.conversation.id";
    /// The model that the request asked for.
    pub const REQUEST_MODEL: &str = "gen_ai.request.model";
    /// The model that answered.
    pub const RESPONSE_MODEL: &str = "gen_ai.response.model";
    /// The harness's own id of a request.
    pub const RESPONSE_ID: &str = "gen_ai.response.id";
    /// The time to the first token of a request, in seconds.
    pub const TIME_TO_FIRST_CHUNK: &str = "gen_ai.response.time_to_first_chunk";
    /// The effort that a request asked for.
    pub const REASONING_LEVEL: &str = "gen_ai.request.reasoning.level";
    /// The input tokens, the cached ones counted in.
    pub const INPUT_TOKENS: &str = "gen_ai.usage.input_tokens";
    /// The output tokens, thinking counted in.
    pub const OUTPUT_TOKENS: &str = "gen_ai.usage.output_tokens";
    /// The input tokens read from the cache.
    pub const CACHE_READ_TOKENS: &str = "gen_ai.usage.cache_read.input_tokens";
    /// The input tokens written to the cache.
    pub const CACHE_WRITE_TOKENS: &str = "gen_ai.usage.cache_write.input_tokens";
    /// The tool as the harness names it.
    pub const TOOL_NAME: &str = "gen_ai.tool.name";
    /// The harness's own id of a tool call.
    pub const TOOL_CALL_ID: &str = "gen_ai.tool.call.id";
    /// The modality of counted tokens; the export always writes `unknown`, since Hive does not
    /// know it.
    pub const TOKEN_MODALITY: &str = "gen_ai.token.modality";
    /// The class of an error.
    pub const ERROR_TYPE: &str = "error.type";
    /// The name of the service on the resource.
    pub const SERVICE_NAME: &str = "service.name";
    /// The version of the service on the resource.
    pub const SERVICE_VERSION: &str = "service.version";
}

/// The keys that the conventions mark sensitive or opt-in, at the version [`GEN_AI_CONVENTIONS`]:
/// keys of content, or of a reference to it. The export never writes them, and the test of privacy
/// holds every batch to this list. A later version of the conventions reads its registry again.
pub const CONTENT_KEYS: &[&str] = &[
    "gen_ai.input.messages",
    "gen_ai.input.messages_ref",
    "gen_ai.output.messages",
    "gen_ai.output.messages_ref",
    "gen_ai.system_instructions",
    "gen_ai.system_instructions_ref",
    "gen_ai.tool.definitions",
    "gen_ai.tool.definitions_ref",
    "gen_ai.tool.description",
    "gen_ai.tool.call.arguments",
    "gen_ai.tool.call.result",
    "gen_ai.agent.description",
    "gen_ai.prompt.variables",
    "gen_ai.retrieval.query.text",
    "gen_ai.memory.query.text",
    "gen_ai.memory.records",
    "gen_ai.skill.description",
    "gen_ai.skill.source.uri",
];

/// The values of [`key::OPERATION_NAME`] that the export writes.
pub mod operation {
    /// A run: a flow that Hive drives.
    pub const INVOKE_WORKFLOW: &str = "invoke_workflow";
    /// An agent.
    pub const INVOKE_AGENT: &str = "invoke_agent";
    /// A model request.
    pub const CHAT: &str = "chat";
    /// A tool call.
    pub const EXECUTE_TOOL: &str = "execute_tool";
}

/// The keys of Hive's own, for facts that the conventions do not name.
pub mod hive {
    /// On the scope: the version of the conventions for generative-AI systems.
    pub const GEN_AI_CONVENTIONS: &str = "hive.gen_ai.conventions";
    /// The id of the run.
    pub const RUN_ID: &str = "hive.run.id";
    /// The id of the project of the run.
    pub const PROJECT_ID: &str = "hive.project.id";
    /// The path of the project in the project tree, as the person named it.
    pub const PROJECT_PATH: &str = "hive.project.path";
    /// What started the run.
    pub const RUN_TRIGGER: &str = "hive.run.trigger";
    /// How the run ended.
    pub const RUN_OUTCOME: &str = "hive.run.outcome";
    /// The id of the agent.
    pub const AGENT_ID: &str = "hive.agent.id";
    /// The role of the agent, where it has one.
    pub const AGENT_ROLE: &str = "hive.agent.role";
    /// How the agent ended.
    pub const AGENT_OUTCOME: &str = "hive.agent.outcome";
    /// The id of the session.
    pub const SESSION_ID: &str = "hive.session.id";
    /// The generation of the session under its agent.
    pub const SESSION_GENERATION: &str = "hive.session.generation";
    /// Why the session ended.
    pub const SESSION_END: &str = "hive.session.end";
    /// The harness of the session.
    pub const HARNESS: &str = "hive.harness";
    /// The node of the session, by its name.
    pub const NODE: &str = "hive.node";
    /// The id of the turn of a request or a call.
    pub const TURN_ID: &str = "hive.turn.id";
    /// The cost of a request in micro-dollars, priced by the price table.
    pub const COST: &str = "hive.cost.micros";
    /// The harness's own figure of the cost of a request, in micro-dollars.
    pub const HARNESS_COST: &str = "hive.cost.harness_micros";
    /// The class of a tool call, where the harness or a role gave one.
    pub const TOOL_CLASS: &str = "hive.tool.class";
    /// The size of the result of a tool call, in bytes.
    pub const RESULT_SIZE: &str = "hive.tool.result_size";
    /// On a span that is still open: its end is the time of the latest event under it.
    pub const OPEN: &str = "hive.open";
}

/// The metrics that the export sends.
pub mod metric {
    /// The duration of model requests, a histogram in seconds.
    pub const INFERENCE_DURATION: &str = "gen_ai.client.inference.duration";
    /// The time to the first token, a histogram in seconds.
    pub const TIME_TO_FIRST_CHUNK: &str = "gen_ai.client.inference.time_to_first_chunk";
    /// Input tokens, the cached ones counted in, a counter.
    pub const INPUT_TOKENS: &str = "gen_ai.client.inference.usage.input_tokens";
    /// Output tokens, a counter.
    pub const OUTPUT_TOKENS: &str = "gen_ai.client.inference.usage.output_tokens";
    /// Input tokens read from the cache, a counter.
    pub const CACHE_READ_TOKENS: &str = "gen_ai.client.inference.usage.cache_read.input_tokens";
    /// Input tokens written to the cache, a counter.
    pub const CACHE_WRITE_TOKENS: &str = "gen_ai.client.inference.usage.cache_write.input_tokens";
    /// The duration of tool calls, a histogram in seconds.
    pub const TOOL_DURATION: &str = "gen_ai.execute_tool.duration";
    /// The cost of model requests in micro-dollars, priced by the price table, a counter of
    /// Hive's own.
    pub const COST: &str = "hive.cost";
}

/// The bounds of the buckets of the histograms of duration, in seconds, as the conventions give
/// them.
pub const DURATION_BOUNDS: [f64; 14] = [
    0.01, 0.02, 0.04, 0.08, 0.16, 0.32, 0.64, 1.28, 2.56, 5.12, 10.24, 20.48, 40.96, 81.92,
];

/// The value of [`key::TOKEN_MODALITY`] on every counter of tokens: Hive does not know the
/// modality of the tokens that a harness counts.
pub const MODALITY_UNKNOWN: &str = "unknown";

/// The attributes of the scope of every batch: the version of the conventions that the export
/// follows, under [`hive::GEN_AI_CONVENTIONS`].
pub const SCOPE_ATTRIBUTES: [(&str, &str); 1] = [(hive::GEN_AI_CONVENTIONS, GEN_AI_CONVENTIONS)];

/// Every key that the export may write, of the conventions and of Hive's own: the one table that
/// [`super::privacy::allowed`] reads. A key that is not in it is never written.
pub const KEYS: &[&str] = &[
    key::OPERATION_NAME,
    key::PROVIDER_NAME,
    key::AGENT_NAME,
    key::CONVERSATION_ID,
    key::REQUEST_MODEL,
    key::RESPONSE_MODEL,
    key::RESPONSE_ID,
    key::TIME_TO_FIRST_CHUNK,
    key::REASONING_LEVEL,
    key::INPUT_TOKENS,
    key::OUTPUT_TOKENS,
    key::CACHE_READ_TOKENS,
    key::CACHE_WRITE_TOKENS,
    key::TOOL_NAME,
    key::TOOL_CALL_ID,
    key::TOKEN_MODALITY,
    key::ERROR_TYPE,
    key::SERVICE_NAME,
    key::SERVICE_VERSION,
    hive::GEN_AI_CONVENTIONS,
    hive::RUN_ID,
    hive::PROJECT_ID,
    hive::PROJECT_PATH,
    hive::RUN_TRIGGER,
    hive::RUN_OUTCOME,
    hive::AGENT_ID,
    hive::AGENT_ROLE,
    hive::AGENT_OUTCOME,
    hive::SESSION_ID,
    hive::SESSION_GENERATION,
    hive::SESSION_END,
    hive::HARNESS,
    hive::NODE,
    hive::TURN_ID,
    hive::COST,
    hive::HARNESS_COST,
    hive::TOOL_CLASS,
    hive::RESULT_SIZE,
    hive::OPEN,
];

/// Whether this module names a key: whether it stands in [`KEYS`].
pub fn named(key: &str) -> bool {
    KEYS.contains(&key)
}

/// The provider of the models of a harness, as the conventions name it: `anthropic` for Claude
/// Code. `None` for a harness whose provider this build does not know; its spans then carry no
/// provider. Phase 2 takes the provider from the account of the session (B31).
pub fn provider(harness: &str) -> Option<&'static str> {
    match harness {
        "claude-code" => Some("anthropic"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn claude_code_is_the_provider_anthropic_and_an_unknown_harness_none() {
        assert_eq!(
            provider("claude-code"),
            Some("anthropic"),
            "Claude Code calls the models of Anthropic: provider in crates/hive-api/src/export/conventions.rs"
        );
        for other in ["codex", "gemini-cli", "Claude-Code", "claude-code ", ""] {
            assert_eq!(
                provider(other),
                None,
                "a harness whose provider this build does not know gives none: {other:?}"
            );
        }
    }

    #[test]
    fn the_scope_names_the_version_of_the_conventions() {
        assert_eq!(
            GEN_AI_CONVENTIONS, "0.1.0",
            "the export follows the first release of the conventions for generative-AI systems"
        );
        assert_eq!(
            SCHEMA_URL, None,
            "that release publishes no schema, so no URL of one is sent"
        );
        assert_eq!(
            SCOPE_ATTRIBUTES,
            [("hive.gen_ai.conventions", "0.1.0")],
            "the scope of every batch names the version of the conventions"
        );
        assert!(
            SCOPE_ATTRIBUTES.iter().all(|(key, _)| named(key)),
            "the key of the scope is one of the table"
        );
    }

    /// The page of observability, by its path from the folder of this crate, so that the scope of
    /// CI counts it as a page that this crate reads (`tools/ci/scope.mjs`).
    const PAGE: &str = "../../docs/concepts/observability.md";

    #[test]
    fn the_page_of_observability_names_the_version_followed_and_every_key_of_content() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
        let page = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .replace("\r\n", "\n");
        let version = format!(
            "version {GEN_AI_CONVENTIONS} of the semantic conventions for generative-AI systems"
        );
        assert!(
            page.contains(&version),
            "docs/concepts/observability.md says {version:?}, the version of GEN_AI_CONVENTIONS in crates/hive-api/src/export/conventions.rs"
        );
        let scope = format!("`{}`", hive::GEN_AI_CONVENTIONS);
        assert!(
            page.contains(&scope),
            "docs/concepts/observability.md names the attribute {scope} of the scope"
        );
        for key in CONTENT_KEYS {
            assert!(
                page.contains(&format!("`{key}`")),
                "docs/concepts/observability.md names {key}, a key of content that the export never writes"
            );
        }
    }

    /// The keys of content are read against the version that the scope names: every key that the
    /// registry of that version marks sensitive or opt-in. A later version is a change that this
    /// test sees, since it names no list for it.
    #[test]
    fn the_keys_of_content_are_every_key_that_the_version_followed_marks_sensitive_or_opt_in() {
        let marked: &[&str] = match GEN_AI_CONVENTIONS {
            "0.1.0" => &[
                "gen_ai.agent.description",
                "gen_ai.input.messages",
                "gen_ai.input.messages_ref",
                "gen_ai.memory.query.text",
                "gen_ai.memory.records",
                "gen_ai.output.messages",
                "gen_ai.output.messages_ref",
                "gen_ai.prompt.variables",
                "gen_ai.retrieval.query.text",
                "gen_ai.skill.description",
                "gen_ai.skill.source.uri",
                "gen_ai.system_instructions",
                "gen_ai.system_instructions_ref",
                "gen_ai.tool.call.arguments",
                "gen_ai.tool.call.result",
                "gen_ai.tool.definitions",
                "gen_ai.tool.definitions_ref",
                "gen_ai.tool.description",
            ],
            other => panic!(
                "the keys that version {other} of the conventions marks sensitive or opt-in are read from its registry and written in this test and in CONTENT_KEYS"
            ),
        };
        let content: BTreeSet<&str> = CONTENT_KEYS.iter().copied().collect();
        assert_eq!(
            content.len(),
            CONTENT_KEYS.len(),
            "no key stands twice in CONTENT_KEYS"
        );
        assert_eq!(
            content,
            marked.iter().copied().collect::<BTreeSet<&str>>(),
            "CONTENT_KEYS in crates/hive-api/src/export/conventions.rs holds every key that version {GEN_AI_CONVENTIONS} marks sensitive or opt-in, and no other"
        );
        assert_eq!(content.len(), 18);
    }

    #[test]
    fn the_table_of_keys_holds_each_key_once_and_no_key_of_content() {
        let keys: BTreeSet<&str> = KEYS.iter().copied().collect();
        assert_eq!(keys.len(), KEYS.len(), "no key stands twice in KEYS");
        for content in CONTENT_KEYS {
            assert!(
                !named(content),
                "{content} is a key of content, which the export never writes"
            );
        }
        for key in KEYS {
            assert!(
                key.starts_with("gen_ai.")
                    || key.starts_with("hive.")
                    || key.starts_with("service.")
                    || *key == key::ERROR_TYPE,
                "{key} is a key of the conventions or of Hive"
            );
        }
    }
}
