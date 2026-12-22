//! The telemetry of Claude Code: the events that the harness exports as OpenTelemetry logs, read
//! into Hive's events (block B13).
//!
//! The harness exports its events as OTLP logs where `CLAUDE_CODE_ENABLE_TELEMETRY` is `1`, and
//! [`export`] gives the entries of the settings that point them at the daemon. The daemon takes
//! each request of the exporter of logs on `/telemetry/claude-code/v1/logs` and hands its body to
//! the adapter as one input of the source `telemetry`. Hive reads OTLP over HTTP as JSON alone
//! ([`otlp`]): setup asks for `http/json`, and a body of protobuf is refused at the door with
//! `415`. No metric and no trace is pointed at Hive: a metric carries no id of a request, a call or
//! a prompt, so it adds nothing that the events do not hold.
//!
//! Each log record is one event of the harness ([`record`]). "Derived" below means an id derived
//! from the session, the kind and the harness's id named, as every source of a keyed kind writes
//! it, so that one occurrence that the hooks, the transcript and telemetry each report is one
//! event. "The report" means the id of telemetry's report on the event named, derived from that
//! event, the kind of the report and the source `telemetry`, so that telemetry says once what it
//! adds to one occurrence and no other source meets it on that id.
//!
//! | Event of the harness | What it gives | Id |
//! |---|---|---|
//! | `api_request` | `model_request.completed` of a side request ([`record::writer`]), from `model`, the tokens and `speed`; and `model_request.reported` on every request: `effort`, `first_token` from `ttft_ms`, `duration` from `duration_ms`, `harness_cost` from `cost_usd_micros`, or from the text of `cost_usd` where the record names no micros, never through a float; nothing where the record says none of the four | derived from `request_id`; the report on it |
//! | `api_refusal` | `model_request.refused` | derived from `request_id` |
//! | `tool_decision` | `permission.decided` as `allow` for `accept` and `deny` for `reject`, with the tool | derived from `tool_use_id` |
//! | `tool_result` | `tool.finished` as `ok` where `success` is true, and `tool.reported` with `duration_ms` and the size of the result from `tool_result_size_bytes` where the record names either, whatever `success` says | derived from `tool_use_id`; the report on that end |
//! | `user_prompt` | `turn.started`, but for a command of the harness (a record that names `command_name`), which starts no turn | derived from `prompt.id` |
//!
//! A request is written by one source, which `query_source` names, but in one case below
//! ([`record::writer`], decisions D14 and D19 of block B13): the transcript ([`crate::transcript`])
//! writes a request of the main thread, `repl_main_thread` and whatever a release puts after it, of
//! the headless mode, `sdk`, and of a worker, `agent:` and its role, whose lines it holds;
//! telemetry writes a side request, of which no transcript holds a line: the title of a session, a
//! suggestion of a prompt, a search of the web, a compaction, a check of the quota, and the namer
//! and the classifier of a session in the background ([`record::SIDE`]). Both derive its id from
//! the harness's id of the request alone. One case is written by both sources: a request of a word
//! of `query_source` that the table does not name, which telemetry writes as a side request, and of
//! which a transcript holds a line as well: a request of the main thread, of the headless mode or
//! of a worker under a word that a release brings. The store then holds two texts of the event
//! under its one id, and its rule of the held event keeps telemetry's, whose uses are not reported
//! (below). That is safe: the cost of the request is unknown, never a cost from uses that nobody
//! counted, until the table names the word. Telemetry writes the tokens and the billing as the
//! harness wrote them, as the transcript does: the condition `speed` with telemetry's own word,
//! `normal` where the transcript says `standard`, never translated. A price table names the
//! settings of a condition that change no price, and the shipped table names
//! `speed = ["standard", "normal"]` (decision D17 of block B13, a change in the name of block B11
//! for #11 that lands before this block): a table that names `standard` alone does not know
//! `normal`, and the cost of a side request under it is unknown. Telemetry names no `service_tier`
//! and no `inference_geo`, and no use of a server's tool, which it does not report: the fee of a
//! search of the web stands on no record. So a side request whose uses telemetry cannot name, a
//! search of the web and a request of a word that the table does not name
//! ([`record::uses_reported`]), is written with a billing that says that its uses are not reported,
//! and its cost is unknown, never a known cost without the fee (decision D18 of block B13, contract
//! change #363); every other side request uses no tool of a server, and its uses are reported as
//! none. A side request is written at the depth of the session, as the transcript
//! writes a request. A word of `query_source` that the table does not name is a side request too,
//! written and counted as [`UNKNOWN_SOURCE`], and [`observe_naming`] gives each such word of a
//! body, so that the daemon names it once in its diagnostics; a request that names no
//! `query_source` is of a release before it, and is the transcript's. A side request whose model or
//! tokens do not read is skipped as [`NO_USAGE`], and its report stands, as does a usage of no
//! token, which is no request.
//!
//! A `tool_result` whose `success` is not true writes no `tool.finished`: telemetry does not tell a
//! call that failed from one that was interrupted or refused, as the hooks do, and the end that
//! they write stands.
//!
//! What is not read is skipped and counted, each by its name, as a point that the adapter does not
//! read ([`Skipped::PointNotRead`]), which the daemon says once for each name: `api_error`, whose
//! `error` is text and whose request has no keyed failure to report on; `compaction`, whose kind
//! the hook alone writes; `permission_mode_changed`, whose kind has no key and whose one writer is
//! the transcript; `subagent_completed`, `skill_activated`, `api_retries_exhausted` and every
//! other event. A `tool_decision` or a `tool_result` whose tool is the literal `mcp_tool`, which
//! names no tool, is skipped as [`NO_TOOL`]: the hooks name the tool of the same call, and an end
//! or a decision of one call carries one tool. No attribute that names the person, the account,
//! the organisation or the machine is read, and no text of a prompt, an answer or a tool.
//!
//! Every record names its session by `session.id` and, inside a worker, its worker by `agent_id`:
//! the events of a worker name the worker's agent (`AgentId::worker`) and the session, as the
//! hooks name them. An event at the depth of a turn names the turn that `prompt.id` derives
//! (`TurnId::derived`), and a record of such an event that names no prompt is skipped as
//! [`NO_PROMPT`]; a report on a request names that turn where the record names a prompt, and the
//! session alone where it names none. The time of an event is `event.timestamp`, or the time of
//! its record where it names none. A record of a session that started before Hive saw it opens the
//! run of its session at the ingest, as the hooks do, and the session of every record that is read
//! is named in [`Observed::seen`], with no folder, since telemetry names none.
//!
//! The version of the harness is the resource attribute `service.version`. A body whose records
//! name one session and one version that the adapter was tested against gives the token of that
//! version. A version that it was not tested against is said once with [`Warning::Untested`], and
//! a record of no version once with [`Warning::NoVersion`]: such a body is observed, and gives no
//! token.

pub mod export;
pub mod otlp;
pub mod record;

use hive_adapter::{
    Cx, Declaration, HarnessVersion, Observed, Seen, Skipped, Tested, Tree, Warning,
};
use hive_core::cost::{Count, Money};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReportKey, Source, model_request,
    permission, tool, turn,
};
use hive_core::id::{AgentId, ExternalId, ReportedName, TurnId};
use hive_core::time::Duration;

use crate::transcript::line::Usage;
use record::{ApiRequest, Common, Reading, ToolDecision, ToolResult};

/// A body that is no OTLP request of logs as JSON.
pub const NOT_OTLP: Skipped = Skipped::Unreadable {
    what: "a body of OTLP logs as JSON",
};

/// A record that names no session.
pub const NO_SESSION: Skipped = Skipped::Unreadable {
    what: "a record of telemetry that names no session",
};

/// A record whose time is missing or out of range.
pub const NO_TIME: Skipped = Skipped::Unreadable {
    what: "a record of telemetry with no time",
};

/// A decision or a result of a call of a tool that names no tool, or names it `mcp_tool`, which
/// is no name of a tool.
pub const NO_TOOL: Skipped = Skipped::Unreadable {
    what: "a decision or a result of telemetry on a tool that it does not name",
};

/// A record whose attribute that the adapter reads holds a value of another form: a count that is
/// no JSON number and no text of decimal digits, a truth that is no `boolValue` and neither of the
/// texts `true` and `false`, a time that is no time, or a cost that is no amount of money.
pub const BAD_VALUE: Skipped = Skipped::Unreadable {
    what: "a value of telemetry of another form than the adapter reads",
};

/// A side request whose model or tokens do not read.
pub const NO_USAGE: Skipped = Skipped::Unreadable {
    what: "the usage of a side request of telemetry",
};

/// A request of a word of `query_source` that the table of the writers does not name: it is
/// written, as a side request, and counted with this skip, so that a new word shows.
pub const UNKNOWN_SOURCE: Skipped = Skipped::Unreadable {
    what: "a request of telemetry of a query_source that the adapter does not know",
};

/// A record that names no event.
pub const NO_EVENT: Skipped = Skipped::Unreadable {
    what: "a record of telemetry that names no event",
};

/// A record of a request or of a call that names no id of it.
pub const NO_ID: Skipped = Skipped::Unreadable {
    what: "a record of telemetry that names no id of its request or its call",
};

/// A record of an event at the depth of a turn that names no prompt.
pub const NO_PROMPT: Skipped = Skipped::Unreadable {
    what: "a record of telemetry in a turn that names no prompt",
};

/// A decision of a tool that is neither `accept` nor `reject`.
pub const NOT_A_DECISION: Skipped = Skipped::Unreadable {
    what: "a decision of telemetry that is neither accept nor reject",
};

/// Reads one body of the exporter of logs: each record of it as the table of the module doc
/// says, in the order of the records, with the sessions that the records name. A body that does
/// not read gives [`NOT_OTLP`] and nothing else; a record that does not read is skipped alone.
pub fn observe(declaration: &Declaration, bytes: &[u8], cx: &Cx<'_>) -> Observed {
    observe_naming(declaration, bytes, cx).0
}

/// Reads one body as [`observe`] does, and gives beside what it observed each word of
/// `query_source` that the table of the writers does not name ([`record::writer`]), once, in the
/// order of the records: the words that [`UNKNOWN_SOURCE`] counts, which the receiver of the
/// daemon names once in its diagnostics (decision D19 of block B13). A word that is no reported
/// name is counted and not named.
pub fn observe_naming(
    declaration: &Declaration,
    bytes: &[u8],
    cx: &Cx<'_>,
) -> (Observed, Vec<ReportedName>) {
    let mut observed = Observed::default();
    let mut unknown: Vec<ReportedName> = Vec::new();
    let Ok(logs) = otlp::read(bytes) else {
        observed.skipped.push(NOT_OTLP);
        return (observed, unknown);
    };
    let mut seen: Vec<Seen> = Vec::new();
    let mut versions = Versions::default();
    for resource in &logs.resources {
        for record in &resource.records {
            let (common, reading) = match record::read(&resource.attributes, record) {
                Ok(read) => read,
                Err(skipped) => {
                    observed.skipped.push(skipped);
                    continue;
                }
            };
            let tree = cx.known.session(&common.session).unwrap_or_else(|| {
                Tree::by_hand(
                    &declaration.harness,
                    declaration.session_ids,
                    cx.node,
                    &common.session,
                )
            });
            if !seen.iter().any(|seen| seen.session == tree.session) {
                seen.push(Seen::new(tree.session, common.session.clone(), None));
            }
            versions.note(common.version.as_ref());
            if let Reading::ApiRequest(request) = &reading
                && let Some(word) = request.source.as_deref()
                && record::writer(Some(word)) == (record::Writer::Telemetry { known: false })
                && let Some(name) = ReportedName::from_reported(word)
                && !unknown.contains(&name)
            {
                unknown.push(name);
            }
            let place = Place {
                tree,
                common: &common,
                cx,
            };
            place.write(reading, &mut observed);
        }
    }
    versions.say(declaration, seen.len(), &mut observed);
    (observed.with_seen(seen), unknown)
}

/// The versions that the records of a body read under, for the token and the warnings.
#[derive(Default)]
struct Versions {
    /// Each version named, once, in the order of the records.
    named: Vec<HarnessVersion>,
    /// Whether a record named no version.
    none: bool,
}

impl Versions {
    fn note(&mut self, version: Option<&HarnessVersion>) {
        match version {
            None => self.none = true,
            Some(version) if !self.named.contains(version) => self.named.push(version.clone()),
            Some(_) => {}
        }
    }

    /// The warnings of the body, and its token where every record read names one session and one
    /// tested version.
    fn say(self, declaration: &Declaration, sessions: usize, observed: &mut Observed) {
        let mut tokens: Vec<Tested> = Vec::new();
        for version in &self.named {
            match declaration.tested(version) {
                Ok(tested) => tokens.push(tested),
                Err(_) => observed.warnings.push(Warning::Untested(version.clone())),
            }
        }
        if self.none {
            observed.warnings.push(Warning::NoVersion);
        }
        if observed.warnings.is_empty() && sessions == 1 && tokens.len() == 1 {
            observed.tested = tokens.pop();
        }
    }
}

/// The session of one record in the tree, with what every record says.
struct Place<'a> {
    tree: Tree,
    common: &'a Common,
    cx: &'a Cx<'a>,
}

impl Place<'_> {
    /// Writes the events of one reading.
    fn write(&self, reading: Reading, observed: &mut Observed) {
        match reading {
            Reading::ApiRequest(request) => self.requested(&request, observed),
            Reading::ApiRefusal { request } => self.refused(request, observed),
            Reading::ToolDecision(decision) => self.decided(decision, observed),
            Reading::ToolResult(result) => self.resulted(result, observed),
            Reading::UserPrompt { command: false } => self.prompted(observed),
            Reading::UserPrompt { command: true } => {}
            Reading::NotRead(point) => observed.skipped.push(Skipped::PointNotRead { point }),
        }
    }

    /// The agent of the record: the worker that `agent_id` names under the session, or the
    /// session's own agent.
    fn agent(&self) -> AgentId {
        self.common
            .worker
            .as_ref()
            .map_or(self.tree.agent, |worker| {
                AgentId::worker(self.tree.session, worker)
            })
    }

    /// The turn that the record's prompt derives, where it names one.
    fn turn(&self) -> Option<TurnId> {
        self.common
            .prompt
            .as_ref()
            .map(|prompt| TurnId::derived(self.tree.session, prompt))
    }

    /// The fields of an event of the record, at its time, its agent and the turn given.
    fn fields(&self, id: EventId, data: Data, turn: Option<TurnId>) -> EventFields {
        EventFields {
            id,
            at: self.common.at,
            node: self.cx.node,
            source: Source::Telemetry,
            run: Some(self.tree.run),
            agent: Some(self.agent()),
            session: Some(self.tree.session),
            turn,
            actor: None,
            data,
        }
    }

    /// The id of an event of a kind keyed by its occurrence, from the harness's own id of it.
    fn keyed<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.tree.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// The id of telemetry's report of the kind `K` on the event `about`.
    fn report<K: Kind>(about: EventId) -> EventId {
        EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<K>(),
            source: Source::Telemetry,
        })
    }

    /// The turn of an event at the depth of a turn, or the skip of a record that names no prompt.
    fn in_turn(&self, observed: &mut Observed) -> Option<TurnId> {
        let turn = self.turn();
        if turn.is_none() {
            observed.skipped.push(NO_PROMPT);
        }
        turn
    }

    fn requested(&self, request: &ApiRequest, observed: &mut Observed) {
        if let record::Writer::Telemetry { known } = record::writer(request.source.as_deref()) {
            if !known {
                observed.skipped.push(UNKNOWN_SOURCE);
            }
            self.completed(request, observed);
        }
        let duration = |ms: Option<u64>| ms.and_then(|ms| Duration::from_millis(ms).ok());
        let on = model_request::ReportOn::Completed {
            asked: None,
            effort: request.effort.clone(),
            first_token: duration(request.first_token_ms),
            duration: duration(request.duration_ms),
            thinking: None,
            harness_cost: request
                .cost_micros
                .and_then(|micros| Money::from_micros(micros).ok()),
        };
        if let model_request::ReportOn::Completed {
            effort: None,
            first_token: None,
            duration: None,
            harness_cost: None,
            ..
        } = on
        {
            // A report that says nothing adds nothing to the request.
            return;
        }
        let about = self.keyed::<model_request::Completed>(&request.request);
        let reported = model_request::Reported { about, on };
        let id = Self::report::<model_request::Reported>(about);
        write(observed, self.fields(id, reported.into(), self.turn()));
    }

    /// A side request, from its model and its tokens, at the depth of the session.
    fn completed(&self, request: &ApiRequest, observed: &mut Observed) {
        let tokens = &request.tokens;
        let (Some(model), Some(input), Some(output), Some(cache_read), Some(cache_write)) = (
            request.model.as_deref(),
            tokens.input,
            tokens.output,
            tokens.cache_read,
            tokens.cache_write,
        ) else {
            observed.skipped.push(NO_USAGE);
            return;
        };
        let usage = Usage {
            input,
            output,
            cache_read,
            cache_write,
            cache_write_5m: tokens.cache_write_5m,
            cache_write_1h: tokens.cache_write_1h,
            server_uses: Vec::new(),
            // Telemetry counts no use of a tool of the server: a side request that may use one has
            // uses that are not reported, as a transcript's request whose count of a use is null.
            uses_unreported: !record::uses_reported(request.source.as_deref()),
            service_tier: None,
            speed: request.speed.clone(),
        };
        if crate::transcript::request::is_empty(&usage) {
            return;
        }
        let Ok(completed) = crate::transcript::request::completed(&request.request, model, &usage)
        else {
            observed.skipped.push(NO_USAGE);
            return;
        };
        let id = self.keyed::<model_request::Completed>(&request.request);
        write(observed, self.fields(id, completed.into(), None));
    }

    fn refused(&self, request: ExternalId, observed: &mut Observed) {
        let id = self.keyed::<model_request::Refused>(&request);
        let refused = model_request::Refused {
            harness_id: request,
        };
        write(observed, self.fields(id, refused.into(), self.turn()));
    }

    fn decided(&self, decision: ToolDecision, observed: &mut Observed) {
        let Some(turn) = self.in_turn(observed) else {
            return;
        };
        let id = self.keyed::<permission::Decided>(&decision.call);
        let decided = permission::Decided {
            harness_id: Some(decision.call),
            tool: decision.tool,
            verdict: if decision.accepted {
                permission::PermissionVerdict::Allow
            } else {
                permission::PermissionVerdict::Deny
            },
        };
        write(observed, self.fields(id, decided.into(), Some(turn)));
    }

    fn resulted(&self, result: ToolResult, observed: &mut Observed) {
        let Some(turn) = self.in_turn(observed) else {
            return;
        };
        let end = self.keyed::<tool::Finished>(&result.call);
        if result.success == Some(true) {
            let finished = tool::Finished {
                harness_id: Some(result.call),
                tool: result.tool,
                outcome: tool::ToolOutcome::Ok,
            };
            write(observed, self.fields(end, finished.into(), Some(turn)));
        }
        let duration = result
            .duration_ms
            .and_then(|ms| Duration::from_millis(ms).ok());
        let result_size = result.result_bytes.and_then(|bytes| Count::new(bytes).ok());
        if duration.is_none() && result_size.is_none() {
            return;
        }
        let reported = tool::Reported {
            about: end,
            on: tool::ReportOn::Finished {
                result_size,
                duration,
            },
        };
        let id = Self::report::<tool::Reported>(end);
        write(observed, self.fields(id, reported.into(), Some(turn)));
    }

    fn prompted(&self, observed: &mut Observed) {
        let Some(turn) = self.in_turn(observed) else {
            return;
        };
        let Some(prompt) = self.common.prompt.clone() else {
            return;
        };
        let id = self.keyed::<turn::Started>(&prompt);
        let started = turn::Started {
            harness_id: Some(prompt),
        };
        write(observed, self.fields(id, started.into(), Some(turn)));
    }
}

/// Makes an event and keeps it, or skips the record where it breaks a rule of its kind.
fn write(observed: &mut Observed, fields: EventFields) {
    match Event::new(fields) {
        Ok(event) => observed.events.push(event),
        Err(_) => observed.skipped.push(Skipped::Unreadable {
            what: "a record of telemetry whose event breaks a rule of its kind",
        }),
    }
}

#[cfg(test)]
mod tests;
