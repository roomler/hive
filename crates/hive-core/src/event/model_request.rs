//! The model request family: a request to a model completed, failed, was retried, was refused, or
//! fell back to another model, and what a source reports of one of these
//! (`docs/concepts/model-and-effort.md`, `docs/concepts/cost.md`).
//!
//! A request is an act of the envelope's agent, reported by the harness, and names no actor. A
//! model is called in a session of an agent, inside a turn or between turns, so the kinds sit at
//! the depth of a session or of a turn: a request of a turn, the harness's own calls between turns
//! such as a title, a compaction, a rung of a template that an agent carries out, and a pass of the
//! analyser or the optimizer, whose agents Hive starts for the purpose. Every request that costs
//! something has a home in the tree that way.
//!
//! Its id is derived from the harness's own id of the request where the harness gives one, so that
//! one request seen through telemetry and a transcript is one event. Such a kind carries only what
//! every source of it reports alike: the request, the model as billed, the tokens by class and what
//! it was billed under. What only some sources know, the model asked for, the effort, the time to
//! the first token, the duration, the time the model thought, the harness's own cost figure, the
//! status of a failure, the wait before a retry and the cause of a fallback, is each source's
//! report, `model_request.reported`.
//!
//! The `at` of a `model_request.completed` is the end of the request. Its price and its day are read
//! at that time, also where the request began under an earlier price or on the day before.
//!
//! The model asked for has one place that stands: `from` of a `model_request.fell_back` of the
//! same request where one exists, since every source of a fallback reports it alike, else `asked`
//! of a report, else it is unknown. A report's `asked` that differs from the fallback's `from` is
//! a difference that a projection counts.
//! A request carries no cost that Hive computed: a projection prices it from the price table,
//! request by request, so that the same request can be priced again with another table. The
//! harness's own cost figure is a fact of a report, read from the harness's decimal text.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::cost::{Billing, BillingFields, Money, TokenCounts};
use crate::id::ExternalId;
use crate::placement::DialSetting;
use crate::time::Duration;

/// The depth of every kind of the family: a session, or a turn of it.
const IN_A_SESSION: (Depth, Depth) = (Depth::Session, Depth::Turn);

/// `model_request.completed`: a model answered a request.
///
/// It is written for every request that came back, whether the model answered or declined, with
/// its tokens and what it was billed under. A request that the model declined has
/// `model_request.refused` beside it as a marker, so that a request that one source calls completed
/// and another calls refused is priced once. The model that answered is kept here and the model
/// asked for in a report, so that a fallback or a silent reroute shows as drift on the session.
///
/// The second version adds to the billing that the uses of the request are not reported
/// ([`Billing::with_uses_unreported`]), where its source could not see them. A request is written
/// in the lowest version that holds it: one whose uses are reported in the first, byte for byte as
/// before the second version, and one whose uses are not reported in the second. The reader reads
/// both, the first as a request whose uses are reported, and refuses a text of the second version
/// whose uses are reported, which this build writes in the first. Serialised as
/// `{"harness_id":"req_01","model":"claude-opus-4-5","tokens":{...},"billing":{...}}`, and in the
/// second version with `"uses_unreported":true` at the end of the billing.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Completed {
    /// The harness's own id of the request.
    pub harness_id: Option<ExternalId>,
    /// The model that answered, as the harness wrote it. The price table lists every spelling.
    pub model: DialSetting,
    /// The tokens of the request, by class.
    pub tokens: TokenCounts,
    /// What the request was billed under, beside its tokens.
    pub billing: Billing,
}

/// The second version of `model_request.completed`, in which the billing may say that the uses
/// are not reported.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Kind for Completed {
    const NAME: &'static str = "model_request.completed";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }

    /// The first version for a request whose uses are reported, and the second for one whose uses
    /// are not reported, which the first cannot hold.
    fn version(&self) -> Version {
        if self.billing.uses_unreported() {
            SECOND
        } else {
            Version::FIRST
        }
    }

    /// The first version, which this build writes for every request whose uses are reported.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, CompletedV1::json_schema(generator))]
    }

    /// The first version: the request with its billing, whose uses are reported.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: CompletedV1 = read_kind(version, data)?;
        let billing = Billing::new(old.billing).map_err(|error| EventError::Data {
            kind: Self::NAME,
            reason: error.to_string(),
        })?;
        Ok(Self {
            harness_id: old.harness_id,
            model: old.model,
            tokens: old.tokens,
            billing,
        })
    }
}

/// The first version of `model_request.completed`, which this build writes for a request whose
/// uses are reported and reads through the upcast of the second: the same facts, with a billing of
/// its conditions and its uses alone, which says nothing of whether the uses are reported and so
/// says that they are. Serialised as
/// `{"harness_id":"req_01","model":"claude-opus-4-5","tokens":{...},"billing":{"conditions":[],"uses":[]}}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CompletedV1 {
    harness_id: Option<ExternalId>,
    model: DialSetting,
    tokens: TokenCounts,
    billing: BillingFields,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for CompletedV1 {}

impl Kind for CompletedV1 {
    const NAME: &'static str = "model_request.completed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;
}

/// `model_request.failed`: a request ended without an answer.
///
/// The error is the harness's or the vendor's own name for it, such as `overloaded_error`, and never
/// its message. Serialised as `{"harness_id":null,"error":"overloaded_error"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Failed {
    /// The harness's own id of the request.
    pub harness_id: Option<ExternalId>,
    /// The name of the error, as the harness or the vendor gives it.
    pub error: ExternalId,
}

impl Kind for Failed {
    const NAME: &'static str = "model_request.failed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `model_request.retried`: the harness sent a request again after a failure.
///
/// The harness's id is the harness's own id of the attempt that failed, where the harness gives
/// each attempt an id of its own. A harness that gives no id per attempt writes `harness_id: null`,
/// and the event gets a made id, so that two retries of one request are never one event; then one
/// source writes it. The attempt is 2 or more. Serialised as `{"harness_id":null,"attempt":2}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Retried {
    /// The harness's own id of the attempt that failed, where the harness gives each attempt one.
    pub harness_id: Option<ExternalId>,
    /// Which attempt this is: 2 for the first retry.
    pub attempt: Attempt,
}

impl Kind for Retried {
    const NAME: &'static str = "model_request.retried";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// Which attempt at a request a retry is: a whole number from 2, for the first retry, to
/// 4294967295. The first attempt is no retry. A leaf type.
///
/// Serialised as the number: `2`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u32", into = "u32")]
#[schemars(schema_with = "attempt_schema")]
pub struct Attempt(u32);

impl Attempt {
    /// The attempt with this number, or [`EventError::Attempt`] for the first attempt or none.
    pub const fn new(number: u32) -> Result<Self, EventError> {
        if number < 2 {
            Err(EventError::Attempt)
        } else {
            Ok(Self(number))
        }
    }

    /// The number: 2 for the first retry.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for Attempt {
    type Error = EventError;

    fn try_from(number: u32) -> Result<Self, EventError> {
        Self::new(number)
    }
}

impl From<Attempt> for u32 {
    fn from(attempt: Attempt) -> Self {
        attempt.0
    }
}

/// The status code of an answer over HTTP, a whole number from 100 to 599. A leaf type.
///
/// Serialised as the number: `529`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "u16", into = "u16")]
#[schemars(schema_with = "status_schema")]
pub struct Status(u16);

impl Status {
    /// The status with this code, or [`EventError::Status`] outside 100 to 599.
    pub fn new(code: u16) -> Result<Self, EventError> {
        if (100..=599).contains(&code) {
            Ok(Self(code))
        } else {
            Err(EventError::Status)
        }
    }

    /// The code.
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for Status {
    type Error = EventError;

    fn try_from(code: u16) -> Result<Self, EventError> {
        Self::new(code)
    }
}

impl From<Status> for u16 {
    fn from(status: Status) -> Self {
        status.0
    }
}

/// The schema of an attempt: a whole number from 2.
fn attempt_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(2, u32::MAX.into())
}

/// The schema of a status: a whole number from 100 to 599.
fn status_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(100, 599)
}

/// `model_request.refused`: the model declined to answer a request.
///
/// A marker beside the request's `model_request.completed`, which carries its tokens and what it
/// was billed under. It carries the harness's id of the request and nothing that is counted or
/// priced, so that a request is priced once whatever its sources call it. The id is needed: a
/// source that cannot form the key does not write the marker, so that a refusal is counted once.
/// Serialised as `{"harness_id":"req_01"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    /// The harness's own id of the request.
    pub harness_id: ExternalId,
}

impl Kind for Refused {
    const NAME: &'static str = "model_request.refused";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        Some(&self.harness_id)
    }
}

/// `model_request.fell_back`: the harness moved a request from the model asked for to another.
///
/// The two models differ. Serialised as
/// `{"harness_id":null,"from":"claude-opus-4-5","to":"claude-sonnet-4-5"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FellBack {
    /// The harness's own id of the request.
    pub harness_id: Option<ExternalId>,
    /// The model asked for. Where a request fell back, this is the model asked for that stands,
    /// before `asked` of any report on the request.
    pub from: DialSetting,
    /// The model the request moved to.
    pub to: DialSetting,
}

impl Kind for FellBack {
    const NAME: &'static str = "model_request.fell_back";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    /// A move to the model asked for is no fallback.
    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        if self.from == self.to {
            return Err(EventError::SameModel);
        }
        Ok(())
    }

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `model_request.reported`: what a source saw of one event of a model request that the event does
/// not say, a source's report.
///
/// It names the event it adds to by that event's id, and the kind of that event, under which its
/// facts sit: one id of the harness often stands for more than one event, as a request that failed
/// and its retry share the id of the attempt, and the kind says which facts fit, so that a wait is
/// never said of a completion. Every fact is optional, and an absent fact means that this source
/// does not say. A report whose kind differs from the kind of its event is a difference that a
/// projection counts; no rule between two events is checked here. A projection that needs one
/// value of a fact that several sources report picks it by a precedence that the projection states.
/// A refusal is a marker with nothing to add, and no report is about it. Serialised as
/// `{"about":"<id>","on":{"kind":"retried","waited":4000}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the facts that the source adds to it.
    pub on: ReportOn,
}

/// The kind of the event of the model request family that a report is about, by the second word of
/// its name, with the facts that fit it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "ModelRequestReportOn")]
pub enum ReportOn {
    /// A `model_request.completed`.
    Completed {
        /// The model the request asked for, as this source saw it. Where the request fell back,
        /// `from` of the fallback stands before it.
        asked: Option<DialSetting>,
        /// The effort the request was made with.
        effort: Option<DialSetting>,
        /// How long the first token took.
        first_token: Option<Duration>,
        /// How long the request took.
        duration: Option<Duration>,
        /// How long the model thought before it answered, where the harness reports it.
        thinking: Option<Duration>,
        /// The harness's own cost figure for the request.
        harness_cost: Option<Money>,
    },
    /// A `model_request.failed`.
    Failed {
        /// The model the request asked for.
        asked: Option<DialSetting>,
        /// The status code that the failed answer came with. A request that failed without any
        /// answer says so by the error of its `model_request.failed`.
        status: Option<Status>,
    },
    /// A `model_request.retried`.
    Retried {
        /// How long the harness waited before the retry.
        waited: Option<Duration>,
    },
    /// A `model_request.fell_back`.
    FellBack {
        /// Why, as the harness names it.
        cause: Option<ExternalId>,
    },
}

impl Kind for Reported {
    const NAME: &'static str = "model_request.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = IN_A_SESSION;
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};
    use crate::event::{Data, Event};

    const TOKENS: &str = r#"{"input":12,"output":3400,"cache_read":171000,"cache_write":[{"lifetime":300000,"tokens":2200}]}"#;
    const BILLING: &str = r#"{"conditions":[{"name":"speed","setting":"fast"}],"uses":[]}"#;

    #[test]
    fn a_request_carries_its_model_tokens_and_billing_and_no_cost_of_hive() {
        let completed = format!(
            r#"{{"harness_id":null,"model":"claude-opus-4-5","tokens":{TOKENS},"billing":{BILLING}}}"#
        );
        round_trip(&text(
            EVENT,
            "model_request.completed",
            &completed,
            "null",
            Depth::Turn,
        ));
        round_trip(&text(
            EVENT,
            "model_request.refused",
            r#"{"harness_id":"req_01"}"#,
            "null",
            Depth::Turn,
        ));
        let no_key = read(&text(
            EVENT,
            "model_request.refused",
            r#"{"harness_id":null}"#,
            "null",
            Depth::Turn,
        ));
        assert!(matches!(no_key.unwrap_err(), EventError::Data { .. }));
        let refused_with_tokens = read(&text(
            EVENT,
            "model_request.refused",
            &completed,
            "null",
            Depth::Turn,
        ));
        assert!(matches!(
            refused_with_tokens.unwrap_err(),
            EventError::Data { .. }
        ));
        for fact in [
            r#""cost":1250"#,
            r#""harness_cost":1250"#,
            r#""asked":"claude-opus-4-5""#,
            r#""effort":"high""#,
            r#""duration":5200"#,
            r#""thinking":2100"#,
        ] {
            let more = completed.replace(
                r#""harness_id":null"#,
                &format!(r#""harness_id":null,{fact}"#),
            );
            let read_more = read(&text(
                EVENT,
                "model_request.completed",
                &more,
                "null",
                Depth::Turn,
            ));
            assert!(
                matches!(read_more.unwrap_err(), EventError::Data { .. }),
                "{fact}"
            );
        }
        let by_person = read(&text(
            EVENT,
            "model_request.completed",
            &completed,
            PERSON,
            Depth::Turn,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
        let between_turns = text(
            EVENT,
            "model_request.completed",
            &completed,
            "null",
            Depth::Session,
        );
        round_trip(&between_turns);
        let at_agent = read(&text(
            EVENT,
            "model_request.completed",
            &completed,
            "null",
            Depth::Agent,
        ));
        assert_eq!(at_agent.unwrap_err(), EventError::TooShallow);
    }

    /// A request whose uses are reported is written in the first version, byte for byte as before
    /// the second version came, and one whose uses are not reported in the second. Both read back,
    /// the first as a request whose uses are reported. A text of the second version whose uses are
    /// reported, a text of the first that says they are not, and a member written `false` are
    /// refused, so that a request has one stored form.
    #[test]
    fn a_request_is_written_in_the_lowest_version_that_holds_it() {
        let completed = format!(
            r#"{{"harness_id":null,"model":"claude-opus-4-5","tokens":{TOKENS},"billing":{BILLING}}}"#
        );
        let first = text(EVENT, Completed::NAME, &completed, "null", Depth::Turn);
        let event = round_trip(&first);
        assert_eq!(event.data.version(), Version::FIRST);
        let Data::ModelRequestCompleted(reported) = &event.data else {
            panic!("a completed request: {event:?}");
        };
        assert!(!reported.billing.uses_unreported());
        let second = |data: &str| {
            text(EVENT, Completed::NAME, data, "null", Depth::Turn)
                .replace(r#""version":1,"#, r#""version":2,"#)
        };
        let unreported = completed.replace(r#""uses":[]}"#, r#""uses":[],"uses_unreported":true}"#);
        let event = round_trip(&second(&unreported));
        assert_eq!(event.data.version(), SECOND);
        let Data::ModelRequestCompleted(read_back) = event.data.clone() else {
            panic!("a completed request: {event:?}");
        };
        assert_eq!(
            read_back.billing,
            reported.billing.clone().with_uses_unreported()
        );
        // Made by a node, the request whose uses are reported is the first version again.
        let mut made = event.into_fields();
        made.data = Data::from(Completed {
            billing: reported.billing.clone(),
            ..read_back
        });
        let made = Event::new(made).unwrap();
        assert_eq!(serde_json::to_string(&made).unwrap(), first);
        let falsely = completed.replace(r#""uses":[]}"#, r#""uses":[],"uses_unreported":false}"#);
        for refused in [
            second(&completed),
            text(EVENT, Completed::NAME, &unreported, "null", Depth::Turn),
            text(EVENT, Completed::NAME, &falsely, "null", Depth::Turn),
            second(&falsely),
        ] {
            assert!(
                matches!(read(&refused), Err(EventError::Data { .. })),
                "{refused} is read. A request is written in the lowest version that holds it, and read only there: Completed::version and read_kind in src/event/kind.rs"
            );
        }
        let third = second(&unreported).replace(r#""version":2,"#, r#""version":3,"#);
        assert!(matches!(read(&third), Err(EventError::LaterVersion)));
    }

    #[test]
    fn a_retry_is_a_later_attempt_and_a_fallback_moves_to_another_model() {
        let failed = r#"{"harness_id":null,"error":"overloaded_error"}"#;
        round_trip(&text(
            EVENT,
            "model_request.failed",
            failed,
            "null",
            Depth::Turn,
        ));
        let retried = |attempt: u32| {
            let data = format!(r#"{{"harness_id":null,"attempt":{attempt}}}"#);
            read(&text(
                EVENT,
                "model_request.retried",
                &data,
                "null",
                Depth::Turn,
            ))
        };
        assert!(retried(2).is_ok());
        assert!(retried(u32::MAX).is_ok());
        for attempt in [0, 1] {
            let error = retried(attempt).unwrap_err().to_string();
            let expected = "the data of model_request.retried: a retry is attempt 2 or later";
            assert!(error.starts_with(expected), "{error}");
        }
        let fell_back = |to: &str| {
            let data = format!(r#"{{"harness_id":null,"from":"claude-opus-4-5","to":"{to}"}}"#);
            read(&text(
                EVENT,
                "model_request.fell_back",
                &data,
                "null",
                Depth::Turn,
            ))
        };
        round_trip(&serde_json::to_string(&fell_back("claude-sonnet-4-5").unwrap()).unwrap());
        assert_eq!(
            fell_back("claude-opus-4-5").unwrap_err(),
            EventError::SameModel
        );
    }

    #[test]
    fn a_source_reports_what_only_it_knows_of_a_request() {
        for on in [
            r#"{"kind":"completed","asked":"claude-opus-4-5","effort":"high","first_token":800,"duration":5200,"thinking":2100,"harness_cost":1250}"#,
            r#"{"kind":"failed","asked":"claude-opus-4-5","status":529}"#,
            r#"{"kind":"retried","waited":4000}"#,
            r#"{"kind":"fell_back","cause":"overloaded_error"}"#,
        ] {
            let report = format!(r#"{{"about":"{EVENT}","on":{on}}}"#);
            round_trip(&text(
                EVENT,
                "model_request.reported",
                &report,
                "null",
                Depth::Turn,
            ));
        }
        for on in [
            r#"{"kind":"completed","waited":4000}"#,
            r#"{"kind":"refused"}"#,
            r#"{"waited":4000}"#,
        ] {
            let report = format!(r#"{{"about":"{EVENT}","on":{on}}}"#);
            assert!(
                matches!(
                    read(&text(
                        EVENT,
                        "model_request.reported",
                        &report,
                        "null",
                        Depth::Turn,
                    )),
                    Err(EventError::Data { .. })
                ),
                "{on}"
            );
        }
        let failed = |status: &str| {
            let report = format!(
                r#"{{"about":"{EVENT}","on":{{"kind":"failed","asked":null,"status":{status}}}}}"#
            );
            read(&text(
                EVENT,
                "model_request.reported",
                &report,
                "null",
                Depth::Turn,
            ))
        };
        for status in ["100", "599", "null"] {
            round_trip(&serde_json::to_string(&failed(status).unwrap()).unwrap());
        }
        for status in ["0", "99", "600", "65535", "65536", "-1", "529.0"] {
            assert!(
                matches!(failed(status), Err(EventError::Data { .. })),
                "{status}"
            );
        }
        let silent = format!(
            r#"{{"about":"{EVENT}","on":{{"kind":"completed","asked":null,"effort":null,"first_token":null,"duration":null,"thinking":null,"harness_cost":null}}}}"#
        );
        round_trip(&text(
            EVENT,
            "model_request.reported",
            &silent,
            "null",
            Depth::Session,
        ));
        let by_person = read(&text(
            EVENT,
            "model_request.reported",
            &silent,
            PERSON,
            Depth::Turn,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }
}
