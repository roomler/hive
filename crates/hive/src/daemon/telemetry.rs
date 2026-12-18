//! The endpoint of telemetry: the daemon is the collector of the telemetry that a harness already
//! sends (`docs/concepts/observability.md`), on `POST /telemetry/<harness>/v1/<signal>`, the paths
//! of the HTTP form of OpenTelemetry under a base of the harness's own.
//!
//! This module carries the requests: the token of `api.json` alone (`paths.rs`), the bound of a
//! body ([`TELEMETRY_MOST`]), the content type, and the answer that an exporter of OpenTelemetry
//! reads. What a body says is the receiver's of the harness ([`Receiver`], block B13 for Claude
//! Code), which gives the events that the daemon takes as it takes those of a hook: as a job of the
//! keeper, whose answer the socket waits for outside the lock of the hub (`keep.rs`). A harness
//! without a receiver is answered `404`, a signal that its receiver does not take `404` as well, a
//! content type that it does not read `415`, and a body that it refuses `400` with its reason.
//! Receivers are named in `parts.rs`.
//!
//! An exporter retries an answer of `429` and `503` and drops a batch on `400`. So a busy keeper is
//! answered `503` with `Retry-After`, and a body that does not read `400`.

use hive_api::contract::door::headers;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::server::{self, Answer};

use super::keep::Busy;

/// The most bytes of one body of telemetry: a batch of an exporter is larger than a hook.
pub const TELEMETRY_MOST: usize = 4 * 1024 * 1024;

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

    /// The events that a body of a signal says, in the order in which they are taken.
    fn receive(
        &self,
        signal: Signal,
        content_type: &str,
        body: &[u8],
    ) -> Result<Vec<hive_core::event::Event>, NotReceived>;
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
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use hive_adapter::{Adapter, Cx, Input, Known, Tree as SessionTree};
    use hive_api::contract::error::ErrorCode;
    use hive_claude::adapter::ClaudeCode;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::event::{Event, Source};
    use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
    use hive_core::spine::EndCause;
    use hive_core::time::Timestamp;
    use hive_store::contract::StoreError;
    use hive_store::sqlite::Durability;

    use super::*;
    use crate::daemon::hub::testing::{Hubbed, code, hub_with};
    use crate::daemon::hub::{Given, Hub};
    use crate::daemon::keep::testing::Holding;
    use crate::daemon::keep::{InMemory, Keeper as _};

    /// The harness of the receiver of the tests.
    const HARNESS: &str = "otel-test";

    /// How long a test waits for the thread of the keeper, a channel timeout: far past what a job
    /// takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A receiver of the tests: it reads a body of logs as the input of a hook of Claude Code, and
    /// refuses a body that does not read so, a signal other than logs, and a content type that is
    /// neither JSON nor protobuf, and a body of which it reads no event.
    struct AsHook;

    struct Nothing;

    impl Known for Nothing {
        fn session(&self, _harness_id: &ExternalId) -> Option<SessionTree> {
            None
        }

        fn ended(&self, _session: SessionId) -> Option<EndCause> {
            None
        }

        fn started(&self, _session: SessionId) -> bool {
            false
        }
    }

    impl Receiver for AsHook {
        fn harness(&self) -> &str {
            HARNESS
        }

        fn receive(
            &self,
            signal: Signal,
            content_type: &str,
            body: &[u8],
        ) -> Result<Vec<Event>, NotReceived> {
            if signal != Signal::Logs {
                return Err(NotReceived::Signal);
            }
            if !is_json(content_type) && content_type != "application/x-protobuf" {
                return Err(NotReceived::ContentType);
            }
            let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
            let clock = SimulatedClock::new(at);
            let entropy = SeededEntropy::new(3);
            let node = NodeId::new(at, [3; RANDOM_BYTES]);
            let cx = Cx::new(node, &clock, &entropy, &Nothing);
            let observed = ClaudeCode::observing()
                .observe(Input::new(&Source::Hook, body), &cx)
                .map_err(|why| NotReceived::Body(format!("{why:?}")))?;
            if observed.events.is_empty() {
                return Err(NotReceived::Body("it says nothing".to_owned()));
            }
            Ok(observed.events)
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
                "/telemetry/claude-code/v1/logs".to_owned(),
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
}
