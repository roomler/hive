//! The endpoint of telemetry: the daemon is the collector of the telemetry that a harness already
//! sends (`docs/concepts/observability.md`), on `POST /telemetry/<harness>/v1/<signal>`, the paths
//! of the HTTP form of OpenTelemetry under a base of the harness's own.
//!
//! This module carries the requests: the token of `api.json` alone (`paths.rs`), the bound of a
//! body ([`TELEMETRY_MOST`]), the content type, and the answer that an exporter of OpenTelemetry
//! reads. What a body says is the receiver's of the harness ([`Receiver`], block B13 for Claude
//! Code). The hub asks the receiver under its lock whether it takes the signal and the content type
//! of a request, and hands the body to the writer of the store as one job of the keeper, whose
//! answer the socket waits for outside the lock of the hub (`keep.rs`), as it hands the input of a
//! hook. In that job the receiver reads the body in the context of the adapter of its harness over
//! the tree and what stands open as the writer sees them, with the clock and the source of
//! randomness of the daemon, as a part hands an input (`served.rs`, A part that hands an input):
//! so what the jobs before it in the group of the writer wrote is known to it, and the ingest takes
//! what it observed in the same job, its events and the sessions that they came from, as one batch
//! filed as the events of a hook are filed. No event of telemetry reaches the store by another way.
//! A harness without a receiver is answered `404`, a signal that its receiver does not take `404`
//! as well, a content type that it does not read `415`, and a body that it refuses `400` with its
//! reason, in which case the job writes nothing. Receivers are named in `parts.rs`.
//!
//! # In parts
//!
//! The hooks come first (decision T156). A body is taken in parts of at most [`PART_RECORDS`]
//! records, which its receiver makes ([`Receiver::parts`]), each part one job of the keeper as the
//! paragraph above says. The socket splits the body on a thread that may block, and hands each part
//! once the job of the part before it is kept and the projections of the hub have caught up with
//! it. Before each part it gives way to the jobs of the hub, by the one pace of the parts that hand
//! inputs (`served.rs`, The pace): once the writer holds none of them, and the hub has handed it
//! none for the quiet. A body gives way for at most [`GIVES_WAY_MOST`] over all its parts, half the
//! ten seconds for which an exporter of OpenTelemetry waits for an answer by default, after which
//! its remaining parts go one after another, each still a job of its own behind the hooks that
//! wait in the queue of the keeper. The parts of telemetry are not among the jobs of the hub, so
//! two bodies, or a body and the importer of transcripts, do not wait for each other. A hook that
//! comes while the writer holds a part waits for that part at most, and the hub is held for the
//! catch-up of one part at most.
//!
//! Every part but the last asks only to be written, as the job of a hook asks (`keep.rs`), and the
//! last asks for the sync of the disk, which holds every part before it, so a body is answered
//! `200` once all of it is on the disk. A part that the keeper does not take, or that is not kept,
//! ends the body with its answer, `503` with `Retry-After` for a busy keeper, and the exporter
//! sends the whole body again. Every event of the telemetry of Claude Code is keyed by the ids of
//! the harness, so the parts that were written before are found in the log, and a body sent again
//! doubles nothing.
//!
//! The bound was chosen from measurements in a build for tests on a machine that other builds
//! shared, with records of a request of about 1.1 KB each, two events a record. Taken whole, a
//! batch of 512 records held the writer for 41 to 103 ms and the hub for 24 to 33 ms, and a body
//! at the bound, 3,780 records, held the writer for 0.43 to 0.78 s and the hub for 0.19 to 0.26
//! s. A part held the writer and the hub, at the median and the 99th percentile, for 8.7 and
//! 11.9 ms and 3.0 and 7.5 ms at 64 records, 18.8 and 34.2 ms and 6.4 and 9.7 ms at 128, and 41.8
//! and 87.3 ms and 11.7 and 15.9 ms at 256: at 128 a hook that waits for a part stays within its
//! budget, and the hub is held for less than 10 ms. A body at the bound is answered in 1.0 to 1.5
//! s, as it was whole. Beside the load of a thousand hooks a second (`tests/daemon/load.rs`),
//! batches of 512 records posted back to back made 832 of 9,952 hooks late, at 320.8 ms at the
//! 99th percentile, when each was one job, and 49 to 94, at 30.7 to 79.7 ms, in parts, where the
//! load alone made 79, at 35.6 ms.
//!
//! The daemon says what the receiver says of a body ([`Received::said`]), and each reading that
//! the adapter skipped as it says those of a hook: a record of an event that the adapter does not
//! read once for each harness and name, for the life of the daemon, and any other skip each time.
//!
//! # Claude Code
//!
//! The receiver of the telemetry of Claude Code is that of block B13
//! ([`crate::import::telemetry::Telemetry`]), and this module joins it ([`Joined`]): it
//! takes logs alone, as JSON alone, and a body that is no request of OTLP logs as JSON is refused
//! `400`. It splits a body that the reader of block B13 reads into requests of their own, each
//! with the resource and the scope of its records as the body wrote them, in the order of the
//! records, and leaves whole a body that the reader does not read, which it then refuses whole. A
//! request of a word of `query_source` that the adapter does not know is named once in what the
//! receiver says (decision D19 of block B13), where the word is a name and fewer than its bound
//! were named before; its skip, which counts such a request in what the adapter observed, is not
//! said for each request. That such requests come is said once for the life of the daemon instead,
//! whatever their words, so that a word that is no name, or one past the bound, shows too. The hub
//! says it once a job that holds such a request is kept ([`Received::said_once`]), so that a job
//! that is not kept leaves it to the next.
//!
//! An exporter retries an answer of `429` and `503` and drops a batch on `400`. So a busy keeper is
//! answered `503` with `Retry-After`, and a body that does not read `400`.

use std::time::Duration;

use hive_adapter::{Cx, Observed, Skipped};
use hive_api::contract::door::headers;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::server::{self, Answer};
use hive_claude::telemetry::{NOT_OTLP, UNKNOWN_SOURCE, otlp};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::keep::Busy;
use crate::import::telemetry::{Refused, Telemetry};

/// The most bytes of one body of telemetry: a batch of an exporter is larger than a hook.
pub const TELEMETRY_MOST: usize = 4 * 1024 * 1024;

/// The most records of one part of a body (the module doc, In parts).
pub const PART_RECORDS: usize = 128;

/// The longest that a body gives way to the jobs of the hub over all its parts (the module doc, In
/// parts).
pub const GIVES_WAY_MOST: Duration = Duration::from_secs(5);

/// How long an exporter waits before it sends again a batch that a busy daemon refused, in
/// seconds, as `Retry-After` says it.
pub const RETRY_AFTER_S: u32 = 1;

/// A signal of OpenTelemetry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    /// `v1/logs`.
    Logs,
    /// `v1/metrics`.
    Metrics,
    /// `v1/traces`.
    Traces,
}

impl Signal {
    /// The signal of the last segment of its path.
    pub fn of(segment: &str) -> Option<Self> {
        match segment {
            "logs" => Some(Self::Logs),
            "metrics" => Some(Self::Metrics),
            "traces" => Some(Self::Traces),
            _ => None,
        }
    }

    /// The last segment of its path.
    pub fn word(self) -> &'static str {
        match self {
            Self::Logs => "logs",
            Self::Metrics => "metrics",
            Self::Traces => "traces",
        }
    }
}

/// Why a receiver did not take a body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotReceived {
    /// The receiver takes no such signal: `404`.
    Signal,
    /// The content type is not one it reads: `415`.
    ContentType,
    /// The body does not read: `400`, with why.
    Body(String),
}

/// The receiver of the telemetry of one harness, which block B13 gives for Claude Code.
pub trait Receiver: Send + Sync {
    /// The name of the harness, as its adapter declares it.
    fn harness(&self) -> &str;

    /// Whether it takes a body of `signal` in `content_type`, which the hub asks under its lock
    /// before the body goes to the writer of the store.
    ///
    /// # Errors
    ///
    /// The signal, or the content type, that it does not take.
    fn takes(&self, signal: Signal, content_type: &str) -> Result<(), NotReceived>;

    /// The parts of a body that it takes, each of at most `most` records, which it receives one by
    /// one in their order (the module doc, In parts). A receiver that does not split a body gives
    /// it whole, as this does.
    fn parts(&self, body: &[u8], most: usize) -> Vec<Vec<u8>> {
        let _ = most;
        vec![body.to_vec()]
    }

    /// What a body that it takes says, as the adapter of its harness observes it in the job of the
    /// keeper, in the context `cx` over the tree and what stands open as the writer sees them (the
    /// module doc).
    ///
    /// # Errors
    ///
    /// Why the body does not read, in which case the job writes nothing.
    fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, NotReceived>;
}

/// What a receiver made of one body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Received {
    /// What the adapter observed of it: its events, the sessions that they came from, and what it
    /// skipped.
    pub observed: Observed,
    /// What the daemon says of it, beside the readings that the adapter skipped.
    pub said: Vec<String>,
    /// What the daemon says once for its life, by the text of each line, once a job that gave the
    /// line is kept: a line of a job that is not kept is said by the next that gives it.
    pub said_once: Vec<String>,
}

/// The receiver of the telemetry of Claude Code of block B13, joined (the module doc, Claude Code).
#[derive(Default)]
pub struct Joined {
    telemetry: Telemetry,
}

impl Joined {
    /// The receiver of block B13, joined, which has said nothing.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Receiver for Joined {
    fn harness(&self) -> &str {
        self.telemetry.harness()
    }

    fn takes(&self, signal: Signal, content_type: &str) -> Result<(), NotReceived> {
        self.telemetry
            .takes(signal.word(), content_type)
            .map_err(|refused| match refused {
                Refused::Signal => NotReceived::Signal,
                Refused::ContentType => NotReceived::ContentType,
            })
    }

    fn parts(&self, body: &[u8], most: usize) -> Vec<Vec<u8>> {
        otlp_parts(body, most).unwrap_or_else(|| vec![body.to_vec()])
    }

    fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, NotReceived> {
        let received = self
            .telemetry
            .receive(body, cx)
            .map_err(|why| NotReceived::Body(why.to_string()))?;
        let mut observed = received.observed;
        if observed.skipped.contains(&NOT_OTLP) {
            return Err(NotReceived::Body(
                "it is no request of OTLP logs as JSON".to_owned(),
            ));
        }
        // Not said for each request: its word is named once where it is a name, and that such
        // requests come is said once for the life of the daemon, once a job that holds one is kept
        // (the module doc, Claude Code).
        let unknown = observed.skipped.contains(&UNKNOWN_SOURCE);
        observed
            .skipped
            .retain(|skipped| *skipped != UNKNOWN_SOURCE);
        let said_once = if unknown {
            vec![format!(
                "hive daemon: telemetry of {} holds requests of a query_source that the adapter does not know: they are written from telemetry as side requests and counted, each such word that is a name is named once, and this is said once",
                self.harness()
            )]
        } else {
            Vec::new()
        };
        Ok(Received {
            observed,
            said: received.said,
            said_once,
        })
    }
}

/// The parts of a request of OTLP logs as JSON that the reader of block B13 reads, each a request
/// of its own of at most `most` records, in the order of the records, with the resource and the
/// scope of its records (the module doc, In parts). `None` where the body is no such request, or
/// holds no more than `most` records: it then goes whole.
fn otlp_parts(body: &[u8], most: usize) -> Option<Vec<Vec<u8>>> {
    let records: usize = otlp::read(body)
        .ok()?
        .resources
        .iter()
        .map(|resource| resource.records.len())
        .sum();
    if records <= most || most == 0 {
        return None;
    }
    let request: Logs<'_> = serde_json::from_slice(body).ok()?;
    let mut parts = Vec::new();
    let mut part: Vec<ResourceLogs<'_>> = Vec::new();
    let mut held = 0;
    for resource in &request.resource_logs {
        for scope in resource.scope_logs.iter().flatten() {
            let mut records = scope.log_records.as_deref().unwrap_or_default();
            while !records.is_empty() {
                let (taken, rest) = records.split_at(records.len().min(most - held));
                part.push(ResourceLogs {
                    resource: resource.resource,
                    schema_url: resource.schema_url,
                    scope_logs: Some(vec![ScopeLogs {
                        scope: scope.scope,
                        schema_url: scope.schema_url,
                        log_records: Some(taken.to_vec()),
                    }]),
                });
                held += taken.len();
                records = rest;
                if held == most {
                    parts.push(Logs::of(core::mem::take(&mut part)).ok()?);
                    held = 0;
                }
            }
        }
    }
    if !part.is_empty() {
        parts.push(Logs::of(part).ok()?);
    }
    Some(parts)
}

/// A request of OTLP logs as JSON as the receiver of Claude Code splits it: each record, and the
/// resource and the scope of each, kept as the text that the body holds, so that a part says of
/// each record exactly what the body said. A key that it does not name is left out of a part; the
/// reader of block B13 reads none of them.
#[derive(Deserialize, Serialize)]
struct Logs<'a> {
    #[serde(rename = "resourceLogs", borrow)]
    resource_logs: Vec<ResourceLogs<'a>>,
}

impl Logs<'_> {
    /// The text of a request of these resources.
    fn of(resource_logs: Vec<ResourceLogs<'_>>) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&Logs { resource_logs })
    }
}

/// The records of one resource, as a request of OTLP logs as JSON holds them.
#[derive(Deserialize, Serialize)]
struct ResourceLogs<'a> {
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    resource: Option<&'a RawValue>,
    #[serde(
        rename = "schemaUrl",
        default,
        borrow,
        skip_serializing_if = "Option::is_none"
    )]
    schema_url: Option<&'a RawValue>,
    #[serde(
        rename = "scopeLogs",
        default,
        borrow,
        skip_serializing_if = "Option::is_none"
    )]
    scope_logs: Option<Vec<ScopeLogs<'a>>>,
}

/// The records of one scope of a resource.
#[derive(Deserialize, Serialize)]
struct ScopeLogs<'a> {
    #[serde(default, borrow, skip_serializing_if = "Option::is_none")]
    scope: Option<&'a RawValue>,
    #[serde(
        rename = "schemaUrl",
        default,
        borrow,
        skip_serializing_if = "Option::is_none"
    )]
    schema_url: Option<&'a RawValue>,
    #[serde(
        rename = "logRecords",
        default,
        borrow,
        skip_serializing_if = "Option::is_none"
    )]
    log_records: Option<Vec<&'a RawValue>>,
}

/// The line that the daemon says of a reading of a body of telemetry of `harness` that the
/// adapter skipped (the module doc).
pub fn skip_line(harness: &str, skipped: &Skipped) -> String {
    let why = match skipped {
        Skipped::PointNotRead { point } => {
            return format!(
                "hive daemon: telemetry of {harness} was skipped in part: the adapter does not read the event {point}, and its later records are skipped without a word"
            );
        }
        Skipped::BadId { what } => format!("{what} is no external id"),
        Skipped::Unreadable { what } => format!("{what} is not read"),
        Skipped::NoId { what } => format!("no id could be made for {what}"),
        other => format!("{other:?}"),
    };
    format!("hive daemon: telemetry of {harness} was skipped in part: {why}")
}

/// Whether `content_type` names JSON, by its type and subtype in any case, its parameters passed
/// over.
fn is_json(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
}

/// The answer to a body that its receiver took: `200` with the empty answer of an export, in the
/// encoding of the request, which is `{}` in JSON and no bytes in protobuf.
pub fn received(content_type: &str) -> Answer {
    let (kind, body) = if is_json(content_type) {
        ("application/json", b"{}".to_vec())
    } else {
        ("application/x-protobuf", Vec::new())
    };
    let mut answered = headers(200, &[]);
    answered.push(("Content-Type", kind.to_owned()));
    Answer {
        status: 200,
        headers: answered,
        body,
    }
}

/// The answer to a body that its receiver did not take: `404` for a signal that it does not take,
/// `415` with no body for a content type that it does not read, and `400 bad_body` with the reason
/// of a body that does not read, which an exporter drops.
pub fn not_received(not: &NotReceived) -> Answer {
    match not {
        NotReceived::Signal => server::problem(
            &Problem::new(
                ErrorCode::NotFound,
                "The receiver of this harness takes no such signal.",
            ),
            &[],
        ),
        NotReceived::ContentType => Answer {
            status: 415,
            headers: headers(415, &[]),
            body: Vec::new(),
        },
        NotReceived::Body(why) => server::problem(
            &Problem::new(
                ErrorCode::BadBody,
                format!("The body of telemetry does not read: {why}."),
            ),
            &[],
        ),
    }
}

/// The answer of a daemon whose keeper did not take the events of a body: `503 busy` with
/// `Retry-After`, after which an exporter sends the batch again.
pub fn busy(busy: Busy) -> Answer {
    let mut answer = server::problem(
        &Problem::new(
            ErrorCode::Busy,
            format!("The daemon did not take the batch, as {busy}: send it again."),
        ),
        &[],
    );
    answer
        .headers
        .push(("Retry-After", RETRY_AFTER_S.to_string()));
    answer
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, PoisonError, mpsc};
    use std::time::Duration;

    use hive_adapter::{Adapter, Input, Tree as SessionTree};
    use hive_api::contract::door::{Door, Token};
    use hive_api::contract::error::ErrorCode;
    use hive_api::server::InstallationFacts;
    use hive_claude::adapter::ClaudeCode;
    use hive_core::actor::Actor;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::Source;
    use hive_core::id::{ExternalId, NodeId, PersonId, ProjectId};
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryStore, StoreError, StoreId};
    use hive_store::ingest::{Home, Ingest};
    use hive_store::sqlite::Durability;

    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::hub::testing::{Hubbed, ReadsFail, code, hub_with};
    use crate::daemon::hub::{Given, Hub, Parts, Request, Served, Waiting};
    use crate::daemon::keep::testing::Holding;
    use crate::daemon::keep::{InMemory, Keeper as _};

    /// The harness of the receiver of the tests.
    const HARNESS: &str = "otel-test";

    /// How long a test waits for the thread of the keeper, a channel timeout: far past what a job
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A receiver of the tests: it reads a body of logs as the input of a hook of Claude Code, in
    /// the context that it is given, and refuses a body that is no object of JSON, a signal other
    /// than logs, and a content type that is neither JSON nor protobuf.
    struct AsHook;

    impl Receiver for AsHook {
        fn harness(&self) -> &str {
            HARNESS
        }

        fn takes(&self, signal: Signal, content_type: &str) -> Result<(), NotReceived> {
            if signal != Signal::Logs {
                return Err(NotReceived::Signal);
            }
            if !is_json(content_type) && content_type != "application/x-protobuf" {
                return Err(NotReceived::ContentType);
            }
            Ok(())
        }

        fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, NotReceived> {
            serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(body)
                .map_err(|why| NotReceived::Body(why.to_string()))?;
            let observed = ClaudeCode::observing()
                .observe(Input::new(&Source::Hook, body), cx)
                .map_err(|why| NotReceived::Body(format!("{why:?}")))?;
            Ok(Received {
                observed,
                said: Vec::new(),
                said_once: Vec::new(),
            })
        }
    }

    /// A receiver of the tests whose body is the harness's id of a session of Claude Code: it notes
    /// whether that session started, as the context that it is given knows it, and observes
    /// nothing.
    struct Starts(Arc<Mutex<Vec<bool>>>);

    impl Receiver for Starts {
        fn harness(&self) -> &str {
            HARNESS
        }

        fn takes(&self, _: Signal, _: &str) -> Result<(), NotReceived> {
            Ok(())
        }

        fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, NotReceived> {
            let adapter = ClaudeCode::observing();
            let declaration = adapter.declaration();
            let harness_id = ExternalId::try_from(String::from_utf8_lossy(body).into_owned())
                .map_err(|why| NotReceived::Body(format!("{why:?}")))?;
            let session = SessionTree::by_hand(
                &declaration.harness,
                declaration.session_ids,
                cx.node,
                &harness_id,
            )
            .session;
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(cx.known.started(session));
            Ok(Received {
                observed: Observed::default(),
                said: Vec::new(),
                said_once: Vec::new(),
            })
        }
    }

    /// The daemon's hub of a test, which takes telemetry of [`HARNESS`].
    fn hub() -> Hubbed {
        let mut hubbed = hub_with(7, |parts, token| {
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            )
        });
        hubbed.hub.receiving(Arc::new(AsHook));
        hubbed
    }

    /// A body of logs that the receiver of the tests reads: the start of a session, padded with
    /// white space to `length` bytes.
    fn logs(length: usize) -> Vec<u8> {
        let mut body = br#"{"hook_event_name":"SessionStart","session_id":"one","cwd":"/work/shop","source":"startup"}"#.to_vec();
        body.resize(length.max(body.len()), b' ');
        body
    }

    const JSON: (&str, &str) = ("Content-Type", "application/json");

    #[test]
    fn a_body_past_the_bound_of_telemetry_is_refused_after_the_door() {
        let mut hubbed = hub();
        let path = format!("/telemetry/{HARNESS}/v1/logs");
        let (token, page) = (hubbed.token.clone(), hubbed.page.clone());
        let over = logs(TELEMETRY_MOST + 1);
        for (case, bearer, refused) in [
            ("no credential", "", ErrorCode::TokenMissing),
            (
                "the credential of a page",
                page.as_str(),
                ErrorCode::TokenNeeded,
            ),
            (
                "the token of api.json",
                token.as_str(),
                ErrorCode::BodyTooLarge,
            ),
        ] {
            let answer = hubbed.ask("POST", &path, bearer, &[JSON], &over);
            assert_eq!(
                (answer.status, code(&answer)),
                (refused.status(), Some(refused)),
                "a body past the bound with {case} is refused by the door first, and then for its size"
            );
        }
        assert!(
            hubbed.texts().is_empty(),
            "a body that was refused writes nothing"
        );
        let answer = hubbed.ask("POST", &path, &token, &[JSON], &logs(TELEMETRY_MOST));
        assert_eq!(answer.status, 200, "a body of the bound is taken");
        assert!(!hubbed.texts().is_empty(), "its events are in the log");
    }

    #[test]
    fn a_receiver_is_answered_as_an_exporter_of_opentelemetry_reads() {
        let mut hubbed = hub();
        let token = hubbed.token.clone();
        let logs_path = format!("/telemetry/{HARNESS}/v1/logs");
        let body = logs(0);
        for (case, method, target, more, body, status, refused) in [
            (
                "a harness without a receiver",
                "POST",
                "/telemetry/no-such-harness/v1/logs".to_owned(),
                vec![JSON],
                body.clone(),
                404,
                Some(ErrorCode::NotFound),
            ),
            (
                "a signal that OpenTelemetry does not name",
                "POST",
                format!("/telemetry/{HARNESS}/v1/profiles"),
                vec![JSON],
                body.clone(),
                404,
                Some(ErrorCode::NotFound),
            ),
            (
                "a signal that the receiver does not take",
                "POST",
                format!("/telemetry/{HARNESS}/v1/traces"),
                vec![JSON],
                body.clone(),
                404,
                Some(ErrorCode::NotFound),
            ),
            (
                "a method other than POST",
                "GET",
                logs_path.clone(),
                vec![],
                Vec::new(),
                405,
                Some(ErrorCode::MethodNotAllowed),
            ),
            (
                "a query",
                "POST",
                format!("{logs_path}?from=test"),
                vec![JSON],
                body.clone(),
                400,
                Some(ErrorCode::BadParameter),
            ),
            (
                "a content type that the receiver does not read",
                "POST",
                logs_path.clone(),
                vec![("Content-Type", "text/plain")],
                body.clone(),
                415,
                None,
            ),
            (
                "a body that does not read",
                "POST",
                logs_path.clone(),
                vec![JSON],
                b"[".to_vec(),
                400,
                Some(ErrorCode::BadBody),
            ),
        ] {
            let answer = hubbed.ask(method, &target, &token, &more, &body);
            assert_eq!(
                (answer.status, code(&answer)),
                (status, refused),
                "{case}: {}",
                String::from_utf8_lossy(&answer.body)
            );
        }
        assert!(
            hubbed.texts().is_empty(),
            "a body that was refused writes nothing"
        );
        let answer = hubbed.ask(
            "POST",
            &logs_path,
            &token,
            &[("Content-Type", "Application/JSON; charset=utf-8")],
            &body,
        );
        assert_eq!(
            (answer.status, answer.body.as_slice()),
            (200, &b"{}"[..]),
            "a body of JSON is answered with the empty answer of an export in JSON"
        );
        let held = hubbed.texts();
        assert!(!held.is_empty(), "the events of the body are in the log");
        let answer = hubbed.ask(
            "POST",
            &logs_path,
            &token,
            &[("Content-Type", "application/x-protobuf")],
            &body,
        );
        assert_eq!(
            (answer.status, answer.body.as_slice()),
            (200, &b""[..]),
            "a body of protobuf is answered with the empty message"
        );
        assert_eq!(
            hubbed.texts(),
            held,
            "the same body again writes nothing new"
        );
    }

    /// Hands `body` to the hub as a request of the token of the hub of a test, and gives the wait
    /// for its job, which the test holds outside the hub.
    fn handed(hubbed: &mut Hubbed, path: &str, body: &[u8]) -> Waiting {
        let host = format!("127.0.0.1:{}", crate::daemon::hub::testing::PORT);
        let bearer = hubbed.token.clone();
        let headers = [
            ("Host", host.as_str()),
            ("Authorization", bearer.as_str()),
            JSON,
        ];
        match hubbed.hub.serve(&Request {
            method: "POST",
            path,
            query: "",
            headers: &headers,
            body,
        }) {
            Served::Waits(waiting) => waiting,
            Served::Telemetry(telemetering) => {
                let mut parts = telemetering.parts();
                assert_eq!(parts.len(), 1, "{path}: a body of one part");
                hubbed
                    .hub
                    .telemetry_part(&telemetering, parts.remove(0), true)
                    .unwrap_or_else(|answer| panic!("{path}: the part is handed: {answer:?}"))
            }
            _ => panic!("{path}: the hub hands the request to the writer"),
        }
    }

    /// The receiver reads a body in the job of the keeper, over the tree as the writer sees it: a
    /// body of telemetry handed after a hook, while the keeper is held, is read once the job of the
    /// hook ran, and knows the start of the session that the hook wrote in the same group, which no
    /// read of the hub under its lock saw when the body was handed.
    #[test]
    fn a_body_of_telemetry_is_read_in_the_job_over_the_tree_of_the_writer() {
        let mut hubbed = hub();
        let noted = Arc::new(Mutex::new(Vec::new()));
        hubbed.hub.receiving(Arc::new(Starts(Arc::clone(&noted))));
        let (keeper, running) = hubbed
            .hub
            .hand_over(|store| {
                let (keeper, running) =
                    InMemory::start(store, NonZeroUsize::new(4).expect("a queue of four"))?;
                Ok((keeper.clone(), (keeper, running)))
            })
            .expect("the keeper starts");
        let (began, beginning) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(WAIT);
                    Ok(())
                },
                |_: Result<(), StoreError>| {},
            )
            .expect("the keeper takes the job that holds it");
        beginning
            .recv_timeout(WAIT)
            .expect("the keeper runs the job that holds it");
        let hooked = handed(&mut hubbed, "/hooks/claude-code", &logs(0));
        let told = handed(
            &mut hubbed,
            &format!("/telemetry/{HARNESS}/v1/logs"),
            b"one",
        );
        assert!(
            noted
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty(),
            "the receiver reads nothing while the keeper is held: it reads in the job"
        );
        drop(release);
        let hooked = hooked.kept_now();
        let told = told.kept_now();
        let (hooked, told) = (hubbed.hub.answer_kept(hooked), hubbed.hub.answer_kept(told));
        assert_eq!((hooked.status, told.status), (200, 200));
        assert_eq!(
            *noted.lock().unwrap_or_else(PoisonError::into_inner),
            [true],
            "the body is read over the tree as the writer sees it, with the start of the session that the hook wrote before it"
        );
        running.stop().expect("the keeper stops");
    }

    /// The value of the header `Retry-After` of an answer, where it has one.
    fn retry_after(answer: &Answer) -> Option<&str> {
        answer
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("Retry-After"))
            .map(|(_, value)| value.as_str())
    }

    /// A keeper whose queue is full answers a body of telemetry `503` with `Retry-After`, which an
    /// exporter sends again, and a hook `503 busy`, which the shim spools. Neither writes anything,
    /// and both are taken once the keeper has room. A keeper that stopped answers them alike.
    #[test]
    fn a_busy_keeper_answers_telemetry_503_with_retry_after() {
        let mut hubbed = hub();
        let (keeper, running) = hubbed
            .hub
            .hand_over(|store| {
                let (keeper, running) = InMemory::start(store, NonZeroUsize::MIN)?;
                Ok((keeper.clone(), (keeper, running)))
            })
            .expect("the keeper starts");
        // A job holds the thread of the keeper, and another fills its queue of one.
        let (began, beginning) = mpsc::channel::<()>();
        let (release, released) = mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = began.send(());
                    let _ = released.recv_timeout(WAIT);
                    Ok(())
                },
                |_: Result<(), StoreError>| {},
            )
            .expect("the keeper takes the job that holds it");
        beginning
            .recv_timeout(WAIT)
            .expect("the keeper runs the job that holds it");
        let (ran, running_second) = mpsc::channel::<()>();
        keeper
            .try_run(
                move |_| {
                    let _ = ran.send(());
                    Ok(())
                },
                |_: Result<(), StoreError>| {},
            )
            .expect("the second job waits in the queue of one");
        let token = hubbed.token.clone();
        let path = format!("/telemetry/{HARNESS}/v1/logs");
        // The body of logs of the receiver is the input of the start of a session, so a hook of
        // Claude Code posts it too.
        let hook = logs(0);
        let asked = |hubbed: &mut Hubbed| {
            (
                hubbed.ask("POST", &path, &token, &[JSON], &logs(0)),
                hubbed.ask("POST", "/hooks/claude-code", &token, &[], &hook),
            )
        };
        let (telemetry, hooked) = asked(&mut hubbed);
        assert_eq!(
            (telemetry.status, code(&telemetry), retry_after(&telemetry)),
            (503, Some(ErrorCode::Busy), Some("1")),
            "a full queue answers telemetry 503 and tells the exporter when to send again"
        );
        assert_eq!(
            (hooked.status, code(&hooked)),
            (503, Some(ErrorCode::Busy)),
            "a full queue answers a hook 503 busy"
        );
        assert!(
            hubbed.texts().is_empty(),
            "nothing that a full queue refused is written"
        );
        drop(release);
        running_second
            .recv_timeout(WAIT)
            .expect("the keeper takes the job that waited");
        let (telemetry, hooked) = asked(&mut hubbed);
        assert_eq!(
            (telemetry.status, hooked.status),
            (200, 200),
            "both are taken once the keeper has room"
        );
        assert!(!hubbed.texts().is_empty(), "their events are in the log");
        running.stop().expect("the keeper stops");
        let (telemetry, hooked) = asked(&mut hubbed);
        assert_eq!(
            (
                telemetry.status,
                retry_after(&telemetry),
                hooked.status,
                code(&hooked)
            ),
            (503, Some("1"), 503, Some(ErrorCode::Busy)),
            "a keeper that stopped answers both as a full queue does"
        );
    }

    /// The job of a hook asks only that what it wrote be written, so that its answer waits for no
    /// sync of the disk (`hub.rs`), while the job of a body of telemetry asks that what it wrote
    /// be synced: the keeper of the test notes what each job asked. Its store in memory answers
    /// every job at once, whatever it asked, so the test holds what each job asks and not when it
    /// is answered, which the store on SQLite decides. Neither answer is held behind what waits
    /// for a sync of the store (`Hub::once_synced`).
    #[test]
    fn a_hook_is_answered_once_written_and_telemetry_once_synced() {
        let mut hubbed = hub();
        let (holding, running) = hubbed
            .hub
            .hand_over(|store| {
                let (holding, running) = Holding::start(store)?;
                Ok((holding.clone(), (holding, running)))
            })
            .expect("the keeper of the test starts");
        let token = hubbed.token.clone();
        let hooked = hubbed.ask("POST", "/hooks/claude-code", &token, &[], &logs(0));
        assert_eq!(hooked.status, 200, "the hook is answered");
        assert_eq!(
            holding.asked(),
            [Durability::Written],
            "the job of a hook asks only that what it wrote be written"
        );
        let path = format!("/telemetry/{HARNESS}/v1/logs");
        let told = hubbed.ask("POST", &path, &token, &[JSON], &logs(0));
        assert_eq!(told.status, 200, "the body of telemetry is answered");
        assert_eq!(
            holding.asked(),
            [Durability::Written, Durability::Synced],
            "the job of a body of telemetry asks for a sync"
        );
        assert_eq!(
            holding.waiting(),
            0,
            "neither answer waits for what waits for a sync of the store"
        );
        assert!(!hubbed.texts().is_empty(), "their events are in the log");
        running.stop().expect("the keeper stops");
    }

    /// A receiver of the tests whose parts are the lines of a body: it notes each part that
    /// reaches it, in its order, and observes nothing.
    struct Lines(Arc<Mutex<Vec<Vec<u8>>>>);

    impl Receiver for Lines {
        fn harness(&self) -> &str {
            HARNESS
        }

        fn takes(&self, _: Signal, _: &str) -> Result<(), NotReceived> {
            Ok(())
        }

        fn parts(&self, body: &[u8], _: usize) -> Vec<Vec<u8>> {
            body.split(|byte| *byte == b'\n')
                .map(<[u8]>::to_vec)
                .collect()
        }

        fn receive(&self, body: &[u8], _: &Cx<'_>) -> Result<Received, NotReceived> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(body.to_vec());
            Ok(Received {
                observed: Observed::default(),
                said: Vec::new(),
                said_once: Vec::new(),
            })
        }
    }

    /// A body is taken in the parts that its receiver makes, in their order, each a job of the
    /// keeper of its own: every part but the last asks only to be written, as a hook asks, and the
    /// last asks for the sync, which holds the parts before it (the module doc, In parts).
    #[test]
    fn a_body_is_taken_in_parts_each_a_job_of_its_own_and_the_last_synced() {
        let mut hubbed = hub();
        let notes = Arc::new(Mutex::new(Vec::new()));
        hubbed.hub.receiving(Arc::new(Lines(Arc::clone(&notes))));
        let (holding, running) = hubbed
            .hub
            .hand_over(|store| {
                let (holding, running) = Holding::start(store)?;
                Ok((holding.clone(), (holding, running)))
            })
            .expect("the keeper of the test starts");
        let token = hubbed.token.clone();
        let path = format!("/telemetry/{HARNESS}/v1/logs");
        let told = hubbed.ask("POST", &path, &token, &[JSON], b"one\ntwo\nthree");
        assert_eq!(told.status, 200, "the body is answered once its parts are");
        assert_eq!(
            *notes.lock().unwrap_or_else(PoisonError::into_inner),
            [b"one".to_vec(), b"two".to_vec(), b"three".to_vec()],
            "each part reaches the receiver once, in its order"
        );
        assert_eq!(
            holding.asked(),
            [Durability::Written, Durability::Written, Durability::Synced],
            "a job for each part, the last asking for the sync"
        );
        running.stop().expect("the keeper stops");
    }

    /// A record of a request of OTLP logs as JSON, numbered `n`, with a figure written as the
    /// text `1.50`, which a part keeps as it stands.
    fn record(n: u32) -> String {
        format!(
            r#"{{"timeUnixNano":"{n}","attributes":[{{"key":"n","value":{{"intValue":"{n}"}}}},{{"key":"cost","value":{{"doubleValue":1.50}}}}]}}"#
        )
    }

    /// A request of two resources: the first with two scopes, of the records 1 to 3 and 4, the
    /// second with the records 5 to 7, the last of them `last`.
    fn request(last: &str) -> String {
        let records = |numbers: &[u32]| {
            numbers
                .iter()
                .map(|n| record(*n))
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            r#"{{"resourceLogs":[{{"resource":{{"attributes":[{{"key":"r","value":{{"stringValue":"first"}}}}]}},"scopeLogs":[{{"scope":{{"name":"one"}},"logRecords":[{}]}},{{"scope":{{"name":"two"}},"logRecords":[{}]}}]}},{{"resource":{{"attributes":[{{"key":"r","value":{{"stringValue":"second"}}}}]}},"scopeLogs":[{{"logRecords":[{},{last}]}}]}}]}}"#,
            records(&[1, 2, 3]),
            records(&[4]),
            records(&[5, 6]),
        )
    }

    /// The receiver of Claude Code splits a request that the reader of block B13 reads into
    /// requests of at most the bound of records, in the order of the records, each record as the
    /// body wrote it and with the resource of its own, and leaves whole a body that the reader does
    /// not read, or that holds no more than the bound.
    #[test]
    fn a_request_of_logs_is_split_into_requests_of_its_records_in_their_order() {
        let body = request(&record(7));
        let parts = Joined::new().parts(body.as_bytes(), 3);
        let read: Vec<otlp::Logs> = parts
            .iter()
            .map(|part| otlp::read(part).expect("each part is a request of logs"))
            .collect();
        let counts: Vec<Vec<usize>> = read
            .iter()
            .map(|logs| {
                logs.resources
                    .iter()
                    .map(|resource| resource.records.len())
                    .collect()
            })
            .collect();
        assert_eq!(
            counts,
            [vec![3], vec![1, 2], vec![1]],
            "parts of at most three records, a resource split where a part ends"
        );
        let whole = otlp::read(body.as_bytes()).expect("the body reads");
        let (first, second) = (&whole.resources[0], &whole.resources[1]);
        let resources: Vec<&otlp::Attributes> = read
            .iter()
            .flat_map(|logs| logs.resources.iter().map(|resource| &resource.attributes))
            .collect();
        assert_eq!(
            resources,
            [
                &first.attributes,
                &first.attributes,
                &second.attributes,
                &second.attributes
            ],
            "each record keeps the attributes of its resource"
        );
        let records: Vec<&otlp::LogRecord> = read
            .iter()
            .flat_map(|logs| logs.resources.iter().flat_map(|resource| &resource.records))
            .collect();
        let held: Vec<&otlp::LogRecord> = whole
            .resources
            .iter()
            .flat_map(|resource| &resource.records)
            .collect();
        assert_eq!(records, held, "each record once, in its order");
        for part in &parts {
            let text = String::from_utf8_lossy(part);
            assert_eq!(
                text.matches(r#""doubleValue":1.50}"#).count(),
                text.matches("timeUnixNano").count(),
                "a part keeps the text of each record as the body wrote it: {text}"
            );
        }
        let joined = Joined::new();
        for (case, body) in [
            ("no more records than the bound", request(&record(7))),
            ("no request of logs", r#"{"resourceLogs":7}"#.to_owned()),
            (
                "a record that the reader does not read",
                request(r#"{"attributes":7}"#),
            ),
        ] {
            let most = if case.starts_with("no more") { 7 } else { 3 };
            assert_eq!(
                joined.parts(body.as_bytes(), most),
                [body.as_bytes().to_vec()],
                "{case}: the body goes whole"
            );
        }
    }

    /// A receiver of the tests that reads a body as [`AsHook`] does, and has the hub say
    /// [`ONCE`] once for the life of the daemon, as the receiver of Claude Code has it say that
    /// requests of a word that the adapter does not know came.
    struct SaysOnce;

    /// The line that [`SaysOnce`] has the hub say once.
    const ONCE: &str = "hive daemon: a line of the test, said once";

    impl Receiver for SaysOnce {
        fn harness(&self) -> &str {
            HARNESS
        }

        fn takes(&self, signal: Signal, content_type: &str) -> Result<(), NotReceived> {
            AsHook.takes(signal, content_type)
        }

        fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, NotReceived> {
            let mut received = AsHook.receive(body, cx)?;
            received.said_once.push(ONCE.to_owned());
            Ok(received)
        }
    }

    /// A body whose ingest fails, as where the append of its batch fails, does not use up the line
    /// that the hub says once (the module doc, Claude Code): the hub says it once a job that holds
    /// it is kept, so the body that is taken after the failed one says it, and a later one does
    /// not say it again.
    #[test]
    fn a_failed_ingest_does_not_use_up_the_line_said_once() {
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let entropy = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let (node, person, unfiled) = (
            made().id(NodeId::new),
            made().id(PersonId::new),
            made().id(ProjectId::new),
        );
        let store = MemoryStore::new(StoreId::new(made()));
        let key = Token::from_bytes([7; 32]);
        let token = format!("Bearer {}", key.as_str());
        let appends_fail = Arc::new(AtomicUsize::new(0));
        let (diagnostics, said) = Diagnostics::new();
        let mut hub = Hub::with(
            Parts {
                store: ReadsFail {
                    store,
                    fails: Arc::default(),
                    appends_fail: Arc::clone(&appends_fail),
                },
                ingest: Ingest::new(Home {
                    node,
                    person,
                    unfiled,
                }),
                adapters: vec![Arc::new(ClaudeCode::observing())],
                door: Door::new(
                    crate::daemon::hub::testing::PORT,
                    key.clone(),
                    Actor::Person { person },
                    Vec::new(),
                ),
                installation: InstallationFacts {
                    node,
                    person,
                    zone: "UTC".to_owned(),
                },
                clock,
                entropy,
                diagnostics,
            },
            Given {
                token: Some(key),
                ..Given::default()
            },
        );
        hub.receiving(Arc::new(SaysOnce));
        let host = format!("127.0.0.1:{}", crate::daemon::hub::testing::PORT);
        let mut post = |body: &[u8]| {
            hub.handle(&Request {
                method: "POST",
                path: &format!("/telemetry/{HARNESS}/v1/logs"),
                query: "",
                headers: &[("Host", &host), ("Authorization", &token), JSON],
                body,
            })
        };
        appends_fail.store(1, Ordering::SeqCst);
        let failed = post(&logs(0));
        assert_ne!(failed.status, 200, "the ingest of the first body fails");
        assert!(
            !said.taken().contains(ONCE),
            "a body whose ingest failed says nothing once"
        );
        assert_eq!(post(&logs(0)).status, 200, "the same body is taken again");
        assert_eq!(
            said.taken().matches(ONCE).count(),
            1,
            "the body that is kept says the line"
        );
        assert_eq!(post(&logs(1)).status, 200);
        assert!(
            !said.taken().contains(ONCE),
            "a later body does not say it again"
        );
    }
}
