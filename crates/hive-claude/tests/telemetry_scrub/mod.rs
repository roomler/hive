//! The scrub of the telemetry of Claude Code: the stage that gives each attribute of an OTLP body a
//! key of its own, and the rules of the scrubber of the test kit over that stage.
//!
//! A recording holds the telemetry of a run in `telemetry.jsonl`, one OTLP/JSON export request of
//! logs (`ExportLogsServiceRequest`) on each line, as the exporter posts it and as the relay of the
//! canary writes it. The scrubber names a value by the keys on its path, and an attribute of OTLP
//! is a pair `{"key": K, "value": {"stringValue": V}}`, so every attribute's value has one path
//! and none could be classed by its key. The stage ([`stage`]) puts each value under a key named
//! after its attribute, with `_` for `.`, since a rule cannot name a key with a dot:
//! `{"key": K, "value": {K': {"stringValue": V}}}`, where a rule names the attribute. The name of
//! an attribute that no rule names is no word of the harness: a person names one of their own, as
//! `OTEL_RESOURCE_ATTRIBUTES` sets it. So it stands as the key of its value alone,
//! `{"value": {K: {"stringValue": V}}}`, with no kept `key`, and the scrubber replaces that key
//! with an invented word and the value as a text (decision D21 of block B13). The stage writes the
//! two times of a record,
//! `timeUnixNano` and `observedTimeUnixNano`, which OTLP writes as decimal text, as numbers for
//! the class of a time. The rules ([`rules`]) name that form, and a fixture of telemetry is kept in
//! it, so that the check of the fixtures holds each value to the class of its attribute.
//! [`unstage`] gives the request back as the exporter posted it, for the adapter to read.
//!
//! The rules are the ones that scrubbed the recording of release 2.1.347, as its `scrubbed.json`
//! lists them, and they name the attributes of every event that it holds. An attribute that no
//! rule names is scrubbed as a text, its name replaced: so is a new attribute of a later release,
//! until a rule names it. `service.name` is a text, which the adapter never reads: the person may
//! name the service, as `OTEL_SERVICE_NAME` sets it.

use hive_testkit::scrub::{Class, Sort};
use serde_json::Value;

/// The path of the resource of a request.
const RESOURCE: &str = "resourceLogs[].resource";

/// The path of a record of a request.
const RECORD: &str = "resourceLogs[].scopeLogs[].logRecords[]";

/// The kinds of value of OTLP under which an attribute's value stands, and the items of a list.
const VALUES: [&str; 5] = [
    "stringValue",
    "intValue",
    "boolValue",
    "doubleValue",
    "arrayValue.values[].stringValue",
];

/// The envelope of a request, by the path under a resource, a scope or a record.
const ENVELOPE: &[(&str, Class)] = &[
    ("resourceLogs[].resource.attributes[].key", Class::Keep),
    (
        "resourceLogs[].resource.droppedAttributesCount",
        Class::Keep,
    ),
    ("resourceLogs[].scopeLogs[].scope.name", Class::Keep),
    ("resourceLogs[].scopeLogs[].scope.version", Class::Keep),
    (
        "resourceLogs[].scopeLogs[].logRecords[].timeUnixNano",
        Class::Time,
    ),
    (
        "resourceLogs[].scopeLogs[].logRecords[].observedTimeUnixNano",
        Class::Time,
    ),
    (
        "resourceLogs[].scopeLogs[].logRecords[].body.stringValue",
        Class::Keep,
    ),
    (
        "resourceLogs[].scopeLogs[].logRecords[].droppedAttributesCount",
        Class::Keep,
    ),
    (
        "resourceLogs[].scopeLogs[].logRecords[].severityNumber",
        Class::Keep,
    ),
    (
        "resourceLogs[].scopeLogs[].logRecords[].severityText",
        Class::Keep,
    ),
    ("resourceLogs[].scopeLogs[].logRecords[].flags", Class::Keep),
    ("resourceLogs[].scopeLogs[].logRecords[].traceId", Class::Id),
    ("resourceLogs[].scopeLogs[].logRecords[].spanId", Class::Id),
    (
        "resourceLogs[].scopeLogs[].logRecords[].attributes[].key",
        Class::Keep,
    ),
];

/// The attributes of the resource: the version of the harness and its system are words of the
/// harness, and nothing of the machine or of the person's naming is kept.
const OF_RESOURCE: &[(&str, Class)] = &[
    ("service.name", Class::Text),
    ("service.version", Class::Keep),
    ("os.type", Class::Keep),
    ("os.version", Class::Text),
    ("host.arch", Class::Text),
    ("host.name", Class::Text),
    ("host.id", Class::Text),
    ("wsl.version", Class::Text),
];

/// The attributes of a record that are words, flags or counts of the harness.
const WORDS: &[&str] = &[
    "event.name",
    "event.sequence",
    "decision",
    "source",
    "tool_source",
    "permission_mode",
    "speed",
    "effort",
    "query_source",
    "success",
    "from_mode",
    "to_mode",
    "trigger",
    "delivery.mode",
    "command_source",
    "decision_type",
    "decision_source",
    "mcp_server_scope",
    "error_type",
    "is_built_in",
    "is_async",
    "agent.source",
    "model_swapped",
    "hook_event",
    "hook_source",
    "hook_type",
    "managed_only",
    "safe_mode",
    "num_hooks",
    "num_success",
    "num_blocking",
    "num_non_blocking_error",
    "num_cancelled",
    "total_duration_ms",
    "stdout_chars",
    "additional_context_chars",
    "system_message_chars",
    "initial_user_message_chars",
    "num_outputs_persisted",
    "prompt_length",
    "response_length",
    "input_tokens",
    "output_tokens",
    "cache_read_tokens",
    "cache_creation_tokens",
    "cache_creation_5m_tokens",
    "cache_creation_1h_tokens",
    "cost_usd",
    "cost_usd_micros",
    "duration_ms",
    "ttft_ms",
    "context_window_size",
    "cache_outcome",
    "cache_ttl",
    "tool_input_size_bytes",
    "tool_result_size_bytes",
    "total_tokens",
    "total_tool_uses",
    "pre_tokens",
    "post_tokens",
    "precompute_reuse",
    "anthropic.provider",
    "anthropic.custom_base_url",
    "managed_settings.trigger",
    "managed_settings.source_behavior",
    "managed_settings.helper.state",
    "managed_settings.helper.applied",
    "plugin.scope",
    "enabled_via",
    "has_hooks",
    "has_mcp",
    "host_owned_mcp",
    "skill_path_count",
    "command_path_count",
    "agent_path_count",
    "status",
    "transport_type",
    "server_scope",
    "is_plugin",
    "status_code",
    "attempt",
    "classifier_verdict",
    "app.version",
    "app.entrypoint",
    "client.platform",
    "has_category",
    "has_explanation",
    "server_fallback_hop",
    "total_attempts",
    "total_retry_duration_ms",
    "mention_type",
    "invocation_trigger",
    "skill.source",
    "skill.kind",
];

/// The attributes of a record that are ids: of a session, a prompt, a request, a call, a message
/// and a worker, which join the sources of one session, and of the person's user, account and
/// organisation.
const IDS: &[&str] = &[
    "session.id",
    "prompt.id",
    "request_id",
    "client_request_id",
    "tool_use_id",
    "message.uuid",
    "agent_id",
    "parent_agent_id",
    "user.id",
    "organization.id",
    "user.account_uuid",
    "user.account_id",
    "plugin_id_hash",
    "ccr.session.id",
    "request_body_id",
];

/// The attributes of a record that are texts: what a person, a plugin or a command names, the plan
/// of the account, the terminal, and every text of a prompt, an answer or an error.
const TEXTS: &[&str] = &[
    "terminal.type",
    "anthropic.plan",
    "prompt",
    "prompt_text",
    "response",
    "hook_name",
    "plugin.name",
    "plugin.version",
    "marketplace.name",
    "command_name",
    "skill.name",
    "error",
    "hook_definitions",
    "cache_miss_cause",
    "managed_settings.sources",
    "mcp_server.name",
    "mcp_tool.name",
    "server_name",
    "error_code",
    "category",
    "body",
    "body_ref",
];

/// The attributes of a record of the other classes. The address of mail of the person is a name
/// of a person, and so is the role of a worker, as the rules of the hooks class it.
const OF_RECORD: &[(&str, Class)] = &[
    ("model", Class::Model),
    ("canonical_model", Class::Model),
    ("final_model", Class::Model),
    ("tool_name", Class::Tool),
    ("user.email", Class::Name(Sort::Person)),
    ("agent_type", Class::Name(Sort::Person)),
    ("agent.name", Class::Name(Sort::Person)),
    ("event.timestamp", Class::Time),
    ("workspace.host_paths", Class::Path),
];

/// The key under which the stage puts the value of an attribute that a rule names.
fn staged_key(name: &str) -> String {
    name.replace('.', "_")
}

/// Whether a rule names the attribute `name` of a record, or of a resource where `record` is
/// false.
fn named(name: &str, record: bool) -> bool {
    if record {
        WORDS.contains(&name)
            || IDS.contains(&name)
            || TEXTS.contains(&name)
            || OF_RECORD.iter().any(|(named, _)| *named == name)
    } else {
        OF_RESOURCE.iter().any(|(named, _)| *named == name)
    }
}

/// The rules of the scrubber for the staged telemetry of Claude Code, each path once.
pub fn rules() -> Vec<(String, Class)> {
    let mut rules: Vec<(String, Class)> = ENVELOPE
        .iter()
        .map(|(path, class)| ((*path).to_owned(), *class))
        .collect();
    let mut attribute = |under: &str, name: &str, class: Class| {
        for value in VALUES {
            rules.push((
                format!("{under}.attributes[].value.{}.{value}", staged_key(name)),
                class,
            ));
        }
    };
    for (name, class) in OF_RESOURCE {
        attribute(RESOURCE, name, *class);
    }
    for name in WORDS {
        attribute(RECORD, name, Class::Keep);
    }
    for name in IDS {
        attribute(RECORD, name, Class::Id);
    }
    for (name, class) in OF_RECORD {
        attribute(RECORD, name, *class);
    }
    for name in TEXTS {
        attribute(RECORD, name, Class::Text);
    }
    rules
}

/// The two times of a record, which OTLP writes as decimal text.
const TIMES: [&str; 2] = ["timeUnixNano", "observedTimeUnixNano"];

/// Each attribute list of a request, of its resources and of their records, with the records for
/// their times.
fn each_list(
    body: &mut Value,
    change: &mut dyn FnMut(&mut Value, bool) -> Result<(), String>,
) -> Result<(), String> {
    let resources = body
        .get_mut("resourceLogs")
        .and_then(Value::as_array_mut)
        .ok_or("a request of logs holds resourceLogs")?;
    for resource in resources {
        if let Some(list) = resource.pointer_mut("/resource/attributes") {
            change(list, false)?;
        }
        for scope in resource
            .get_mut("scopeLogs")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            for record in scope
                .get_mut("logRecords")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                change(record, true)?;
            }
        }
    }
    Ok(())
}

/// The staged form of a line of `telemetry.jsonl`, for the scrubber.
pub fn stage(line: &str) -> Result<String, String> {
    let mut body: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    each_list(&mut body, &mut |place, record| {
        let list = if record {
            for time in TIMES {
                if let Some(text) = place.get(time).and_then(Value::as_str) {
                    let nanos: u64 = text
                        .parse()
                        .map_err(|_| format!("{time} is no text of digits"))?;
                    place[time] = Value::from(nanos);
                }
            }
            match place.get_mut("attributes") {
                Some(list) => list,
                None => return Ok(()),
            }
        } else {
            place
        };
        let mut names = std::collections::BTreeSet::new();
        for pair in list.as_array_mut().into_iter().flatten() {
            let name = pair
                .get("key")
                .and_then(Value::as_str)
                .ok_or("an attribute names its key")?
                .to_owned();
            let known = named(&name, record);
            let key = if known { staged_key(&name) } else { name };
            if !names.insert(key.clone()) {
                return Err(format!("two attributes of one list stage as {key}"));
            }
            let value = pair
                .get_mut("value")
                .map(Value::take)
                .unwrap_or(Value::Null);
            pair["value"] = Value::Object([(key, value)].into_iter().collect());
            if !known && let Some(pair) = pair.as_object_mut() {
                pair.remove("key");
            }
        }
        Ok(())
    })?;
    Ok(body.to_string())
}

/// The line of `telemetry.jsonl` as the exporter posted it, from its staged form.
pub fn unstage(line: &str) -> Result<String, String> {
    let mut body: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
    each_list(&mut body, &mut |place, record| {
        let list = if record {
            for time in TIMES {
                if let Some(nanos) = place.get(time).and_then(Value::as_u64) {
                    place[time] = Value::from(nanos.to_string());
                }
            }
            match place.get_mut("attributes") {
                Some(list) => list,
                None => return Ok(()),
            }
        } else {
            place
        };
        for pair in list.as_array_mut().into_iter().flatten() {
            let staged = pair
                .get_mut("value")
                .and_then(Value::as_object_mut)
                .ok_or("a staged attribute holds its value under its key")?;
            if staged.len() != 1 {
                return Err("a staged attribute holds one value".to_owned());
            }
            let (name, value) = staged
                .iter_mut()
                .next()
                .map(|(name, value)| (name.clone(), value.take()))
                .unwrap_or_default();
            pair["value"] = value;
            if pair.get("key").is_none() {
                // An attribute that no rule names keeps its name as the key of its value alone.
                pair["key"] = Value::String(name);
            }
        }
        Ok(())
    })?;
    Ok(body.to_string())
}
