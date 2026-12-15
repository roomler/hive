//! The messages of OTLP that the export sends, in the encoding JSON of the protocol: names of
//! fields in lower camel case, ids of traces and spans as lowercase hexadecimal text (32 digits
//! for a trace, 16 for a span), enumerations as numbers (kind 1 internal and 3 client, status 2
//! error, temporality 2 cumulative), and whole numbers of 64 bits as decimal text, times in
//! nanoseconds among them. An empty parent and an empty URL of a schema are left out. Only the
//! fields that the export fills stand here.
//!
//! The bytes are the same for the same input: the attributes of a span stand in the order of their
//! keys, and the fields in the order of their types. A number with a fraction that is not finite
//! has no form in JSON, and its attribute is left out.
//!
//! Every key passes the gate of [`privacy::allowed`] where a batch is written: a key that it
//! refuses is never written, and a build with debug assertions, as every test is, fails at it, so a
//! key on a path that no sample reaches cannot pass unseen.

use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::super::conventions::{self, key};
use super::super::measures::{self, Metric as Measured, Point, Series};
use super::super::privacy;
use super::super::spans::{self, SpanId, SpanKind, Trace, TraceId};
use super::VERSION;

/// The kind of a span of work within Hive.
pub const KIND_INTERNAL: u8 = 1;

/// The kind of a span of a call to a model's provider.
pub const KIND_CLIENT: u8 = 3;

/// The status of a span that did not fail.
pub const STATUS_UNSET: u8 = 0;

/// The status of a span that failed.
pub const STATUS_ERROR: u8 = 2;

/// The temporality of every metric of the export: cumulative.
pub const CUMULATIVE: u8 = 2;

/// A batch of spans: the body of a post to `/v1/traces`.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTraceServiceRequest {
    /// The spans, under the one resource of the daemon.
    pub resource_spans: Vec<ResourceSpans>,
}

/// The spans of one resource.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceSpans {
    /// The resource.
    pub resource: Resource,
    /// The spans, under the one scope of the export.
    pub scope_spans: Vec<ScopeSpans>,
    /// The URL of the schema of the conventions, left out while they publish none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub schema_url: String,
}

/// What sends: the daemon.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    /// `service.name` and `service.version`.
    pub attributes: Vec<KeyValue>,
}

/// The scope of what the export sends.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstrumentationScope {
    /// `hive`.
    pub name: String,
    /// The version of Hive.
    pub version: String,
    /// The version of the conventions for generative-AI systems.
    pub attributes: Vec<KeyValue>,
}

/// The spans of the scope.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeSpans {
    /// The scope.
    pub scope: InstrumentationScope,
    /// The spans.
    pub spans: Vec<Span>,
    /// The URL of the schema of the conventions, left out while they publish none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub schema_url: String,
}

/// A span.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    /// The id of the trace, 32 hexadecimal digits.
    pub trace_id: String,
    /// The id of the span, 16 hexadecimal digits.
    pub span_id: String,
    /// The id of the parent, empty for the run's span.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parent_span_id: String,
    /// The name.
    pub name: String,
    /// 1 for internal, 3 for client.
    pub kind: u8,
    /// The start, in nanoseconds since the epoch of Unix, as decimal text.
    pub start_time_unix_nano: String,
    /// The end, the same way.
    pub end_time_unix_nano: String,
    /// The attributes.
    pub attributes: Vec<KeyValue>,
    /// The status.
    pub status: Status,
}

/// The status of a span.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// 0 unset, 2 error.
    pub code: u8,
    /// The class of the error, empty where it is unset.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
}

/// An attribute.
#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct KeyValue {
    /// The key.
    pub key: String,
    /// The value.
    pub value: AnyValue,
}

/// The value of an attribute.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AnyValue {
    /// A text.
    StringValue(String),
    /// A whole number, as decimal text.
    IntValue(String),
    /// A number with a fraction.
    DoubleValue(f64),
    /// A truth.
    BoolValue(bool),
}

/// A batch of metrics: the body of a post to `/v1/metrics`.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMetricsServiceRequest {
    /// The metrics, under the one resource of the daemon.
    pub resource_metrics: Vec<ResourceMetrics>,
}

/// The metrics of one resource.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceMetrics {
    /// The resource.
    pub resource: Resource,
    /// The metrics, under the one scope of the export.
    pub scope_metrics: Vec<ScopeMetrics>,
    /// The URL of the schema of the conventions, left out while they publish none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub schema_url: String,
}

/// The metrics of the scope.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeMetrics {
    /// The scope.
    pub scope: InstrumentationScope,
    /// The metrics.
    pub metrics: Vec<Metric>,
    /// The URL of the schema of the conventions, left out while they publish none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub schema_url: String,
}

/// A metric.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    /// Its name.
    pub name: String,
    /// Its unit.
    pub unit: String,
    /// Its points, as a sum or as a histogram.
    #[serde(flatten)]
    pub data: Data,
}

/// The points of a metric.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Data {
    /// A sum.
    Sum(Sum),
    /// A histogram.
    Histogram(Histogram),
}

/// A sum: cumulative and only growing, in every metric of the export.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sum {
    /// One point for each series.
    pub data_points: Vec<NumberDataPoint>,
    /// 2: cumulative.
    pub aggregation_temporality: u8,
    /// Whether it only grows.
    pub is_monotonic: bool,
}

/// A point of a sum.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberDataPoint {
    /// The attributes of its series.
    pub attributes: Vec<KeyValue>,
    /// The time from which it sums, as decimal text of nanoseconds.
    pub start_time_unix_nano: String,
    /// The time of the point.
    pub time_unix_nano: String,
    /// The sum, as decimal text.
    pub as_int: String,
}

/// A histogram: cumulative, in every metric of the export.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Histogram {
    /// One point for each series.
    pub data_points: Vec<HistogramDataPoint>,
    /// 2: cumulative.
    pub aggregation_temporality: u8,
}

/// A point of a histogram.
#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistogramDataPoint {
    /// The attributes of its series.
    pub attributes: Vec<KeyValue>,
    /// The time from which it sums.
    pub start_time_unix_nano: String,
    /// The time of the point.
    pub time_unix_nano: String,
    /// The count, as decimal text.
    pub count: String,
    /// The sum.
    pub sum: f64,
    /// The count in each bucket, as decimal text.
    pub bucket_counts: Vec<String>,
    /// The bounds of the buckets.
    pub explicit_bounds: Vec<f64>,
    /// The least.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    /// The greatest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

/// The body of an answer that took a batch, where the collector says it refused part of it.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResponse {
    /// What it refused, if anything.
    #[serde(default)]
    pub partial_success: Option<PartialSuccess>,
}

/// What a collector refused of a batch that it took.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialSuccess {
    /// The spans refused, as decimal text or a number.
    #[serde(default)]
    pub rejected_spans: Option<serde_json::Value>,
    /// The points refused, as decimal text or a number.
    #[serde(default)]
    pub rejected_data_points: Option<serde_json::Value>,
    /// Why, as the collector says it.
    #[serde(default)]
    pub error_message: String,
}

/// A batch of spans, with the spans that it holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Batch {
    /// The body of the post.
    pub body: Vec<u8>,
    /// The spans in it, by the ids of their trace and their own, in the order of the traces.
    pub spans: Vec<(TraceId, SpanId)>,
}

/// The batches of spans of some traces, none longer than `most` bytes; a trace whose spans pass
/// it goes over several batches, each of them a whole request. A span that is longer than `most`
/// alone goes in a batch of its own.
pub fn traces(traces: &[Trace], resource: &Resource, most: usize) -> Vec<Vec<u8>> {
    batches(traces, resource, most)
        .into_iter()
        .map(|batch| batch.body)
        .collect()
}

/// The batches of [`traces`], each with the spans that it holds, so that the export knows which
/// spans a batch carried that the collector took, refused or dropped.
pub fn batches(traces: &[Trace], resource: &Resource, most: usize) -> Vec<Batch> {
    // The body of a batch is its envelope with the spans between the brackets of `spans`,
    // separated by commas, so its length is known before it is written.
    let envelope = json(&trace_request(resource, Vec::new())).len();
    let mut batches = Vec::new();
    let mut spans = Vec::new();
    let mut ids = Vec::new();
    let mut length = envelope;
    for trace in traces {
        for built in &trace.spans {
            let written = span(trace.id, built);
            let own = json(&written).len();
            if !spans.is_empty() && length + 1 + own > most {
                batches.push(batch(resource, &mut spans, &mut ids, length));
                length = envelope;
            }
            length += own + usize::from(!spans.is_empty());
            spans.push(written);
            ids.push((trace.id, built.id));
        }
    }
    if !spans.is_empty() {
        batches.push(batch(resource, &mut spans, &mut ids, length));
    }
    batches
}

/// Writes the spans gathered so far as one batch, and empties them.
fn batch(
    resource: &Resource,
    spans: &mut Vec<Span>,
    ids: &mut Vec<(TraceId, SpanId)>,
    length: usize,
) -> Batch {
    let body = json(&trace_request(resource, core::mem::take(spans)));
    debug_assert_eq!(
        body.len(),
        length,
        "the length of a batch is known before it is written"
    );
    Batch {
        body,
        spans: core::mem::take(ids),
    }
}

/// The request of some spans, under the resource and the scope of the export.
fn trace_request(resource: &Resource, spans: Vec<Span>) -> ExportTraceServiceRequest {
    ExportTraceServiceRequest {
        resource_spans: vec![ResourceSpans {
            resource: resource.clone(),
            scope_spans: vec![ScopeSpans {
                scope: scope(),
                spans,
                schema_url: schema_url(),
            }],
            schema_url: schema_url(),
        }],
    }
}

/// A span of the export as OTLP writes it.
pub fn span(trace: TraceId, span: &spans::Span) -> Span {
    Span {
        trace_id: hex(&trace.0),
        span_id: hex(&span.id.0),
        parent_span_id: span
            .parent
            .map_or_else(String::new, |parent| hex(&parent.0)),
        name: span.name.clone(),
        kind: match span.kind {
            SpanKind::Internal => KIND_INTERNAL,
            SpanKind::Client => KIND_CLIENT,
        },
        start_time_unix_nano: nanos(span.start),
        end_time_unix_nano: nanos(span.end),
        attributes: span
            .attributes
            .iter()
            .filter_map(|(key, value)| attribute(key, value))
            .collect(),
        status: match &span.status {
            spans::Status::Unset => Status {
                code: STATUS_UNSET,
                message: String::new(),
            },
            spans::Status::Error(class) => Status {
                code: STATUS_ERROR,
                message: class.clone(),
            },
        },
    }
}

/// An attribute, or none for a number that is not finite, and for a key that the gate refuses.
fn attribute(key: &str, value: &spans::Value) -> Option<KeyValue> {
    if !gate(key) {
        return None;
    }
    let value = match value {
        spans::Value::Text(text) => AnyValue::StringValue(text.clone()),
        spans::Value::Integer(integer) => AnyValue::IntValue(integer.to_string()),
        spans::Value::Float(float) => AnyValue::DoubleValue(float.is_finite().then_some(*float)?),
        spans::Value::Bool(truth) => AnyValue::BoolValue(*truth),
    };
    Some(KeyValue {
        key: key.to_owned(),
        value,
    })
}

/// A text attribute, or none for a key that the gate refuses.
fn text(key: &str, value: &str) -> Option<KeyValue> {
    gate(key).then(|| KeyValue {
        key: key.to_owned(),
        value: AnyValue::StringValue(value.to_owned()),
    })
}

/// Whether a key may be written: [`privacy::allowed`], held where every batch is written. A key
/// that it refuses is left out, and a build with debug assertions fails at it.
fn gate(key: &str) -> bool {
    let allowed = privacy::allowed(key);
    debug_assert!(
        allowed,
        "the export writes no key that privacy::allowed refuses: {key}"
    );
    allowed
}

/// Bytes as lowercase hexadecimal text, two digits for each.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// A time as nanoseconds since the epoch of Unix in decimal text: its milliseconds times a
/// million. OTLP holds them in 64 bits, which reach into the year 2554; a later time is written
/// as the greatest that they hold.
pub fn nanos(at: Timestamp) -> String {
    let nanos = u128::from(at.unix_millis().unsigned_abs()) * 1_000_000;
    u64::try_from(nanos).unwrap_or(u64::MAX).to_string()
}

/// The scope of everything that the export sends: `hive`, the version of Hive, and the attributes
/// that the conventions give every scope, which name the version of the conventions for
/// generative-AI systems ([`conventions::SCOPE_ATTRIBUTES`]).
fn scope() -> InstrumentationScope {
    InstrumentationScope {
        name: conventions::SCOPE.to_owned(),
        version: VERSION.to_owned(),
        attributes: conventions::SCOPE_ATTRIBUTES
            .iter()
            .filter_map(|(key, value)| text(key, value))
            .collect(),
    }
}

/// The URL of the schema, empty and so left out while the conventions publish none.
fn schema_url() -> String {
    conventions::SCHEMA_URL.unwrap_or_default().to_owned()
}

/// The batch of the metrics at the time `at`. Each point sums from the time that `start` gives for
/// its metric and its series: the time of the switch-on, or the time of a batch at which its sum
/// started again. A metric with no series is left out.
pub fn metrics(
    metrics: &[Measured],
    resource: &Resource,
    at: Timestamp,
    start: &dyn Fn(&Measured, &Series) -> Timestamp,
) -> Vec<u8> {
    let metrics = metrics
        .iter()
        .filter_map(|measured| metric(measured, at, start))
        .collect();
    json(&ExportMetricsServiceRequest {
        resource_metrics: vec![ResourceMetrics {
            resource: resource.clone(),
            scope_metrics: vec![ScopeMetrics {
                scope: scope(),
                metrics,
                schema_url: schema_url(),
            }],
            schema_url: schema_url(),
        }],
    })
}

/// A metric as OTLP writes it: a cumulative sum that only grows where its points are sums, else a
/// cumulative histogram. A point of the other form than the first is left out.
fn metric(
    measured: &Measured,
    at: Timestamp,
    start: &dyn Fn(&Measured, &Series) -> Timestamp,
) -> Option<Metric> {
    let mut sums = Vec::new();
    let mut histograms = Vec::new();
    for (series, point) in &measured.series {
        let attributes = measured
            .attributes(series)
            .iter()
            .filter_map(|(key, value)| attribute(key, value))
            .collect();
        let start = nanos(start(measured, series));
        match point {
            Point::Sum(sum) => sums.push(NumberDataPoint {
                attributes,
                start_time_unix_nano: start,
                time_unix_nano: nanos(at),
                as_int: i64::try_from(*sum).unwrap_or(i64::MAX).to_string(),
            }),
            Point::Histogram(histogram) => {
                histograms.push(histogram_point(histogram, attributes, start, nanos(at)))
            }
        }
    }
    let first_is_sum = matches!(measured.series.values().next()?, Point::Sum(_));
    let data = if first_is_sum {
        Data::Sum(Sum {
            data_points: sums,
            aggregation_temporality: CUMULATIVE,
            is_monotonic: true,
        })
    } else {
        Data::Histogram(Histogram {
            data_points: histograms,
            aggregation_temporality: CUMULATIVE,
        })
    };
    Some(Metric {
        name: measured.name.to_owned(),
        unit: measured.unit.to_owned(),
        data,
    })
}

/// A point of a histogram with the bounds of the conventions: one count more than there are
/// bounds, the counts past the last kept in the last bucket. A sum, a least or a greatest that is
/// not finite is written as none.
fn histogram_point(
    histogram: &measures::Histogram,
    attributes: Vec<KeyValue>,
    start: String,
    time: String,
) -> HistogramDataPoint {
    let buckets = conventions::DURATION_BOUNDS.len() + 1;
    let mut counts = histogram.buckets.clone();
    if counts.len() > buckets {
        let past: u64 = counts[buckets - 1..].iter().sum();
        counts.truncate(buckets - 1);
        counts.push(past);
    }
    counts.resize(buckets, 0);
    let finite = |value: f64| value.is_finite().then_some(value);
    HistogramDataPoint {
        attributes,
        start_time_unix_nano: start,
        time_unix_nano: time,
        count: histogram.count.to_string(),
        sum: finite(histogram.sum).unwrap_or(0.0),
        bucket_counts: counts.iter().map(u64::to_string).collect(),
        explicit_bounds: conventions::DURATION_BOUNDS.to_vec(),
        min: histogram.min.and_then(finite),
        max: histogram.max.and_then(finite),
    }
}

/// The resource of the daemon: `service.name` and `service.version`.
pub fn resource(version: &str) -> Resource {
    Resource {
        attributes: [
            text(key::SERVICE_NAME, conventions::SERVICE),
            text(key::SERVICE_VERSION, version),
        ]
        .into_iter()
        .flatten()
        .collect(),
    }
}

/// The JSON of a message. Writing these types cannot fail: every map has keys of text, and a
/// number that is not finite is written as `null`, which none of them holds.
fn json<T: Serialize>(message: &T) -> Vec<u8> {
    serde_json::to_vec(message).expect("a message of OTLP is written as JSON")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_core::id::{RANDOM_BYTES, RunId};
    use proptest::prelude::*;
    use serde_json::{Value as Json, json};
    use uuid::Uuid;

    use super::super::MOST_BATCH;
    use super::*;
    use crate::export::conventions::{hive, metric};
    use crate::export::spans::{Of, Value};

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("a time in range")
    }

    fn run(seed: u8) -> RunId {
        RunId::new(at(1_765_000_000_000), [seed; RANDOM_BYTES])
    }

    fn built(id: [u8; 8], parent: Option<[u8; 8]>, name: &str) -> spans::Span {
        spans::Span {
            of: Of::Call(Uuid::from_bytes([id[0]; 16])),
            id: SpanId(id),
            parent: parent.map(SpanId),
            name: name.to_owned(),
            kind: SpanKind::Internal,
            start: at(1_765_000_000_000),
            end: at(1_765_000_002_500),
            attributes: BTreeMap::new(),
            status: spans::Status::Unset,
        }
    }

    fn read(body: &[u8]) -> Json {
        serde_json::from_slice(body).expect("a batch is JSON")
    }

    #[test]
    fn a_span_is_written_in_the_json_encoding_of_otlp() {
        let run = run(7);
        let root = built(
            [1, 2, 3, 4, 5, 6, 7, 8],
            None,
            "invoke_workflow nightly-import",
        );
        let mut chat = built([0xab; 8], Some([1, 2, 3, 4, 5, 6, 7, 8]), "chat model-a");
        chat.kind = SpanKind::Client;
        chat.status = spans::Status::Error("overloaded".to_owned());
        chat.attributes = BTreeMap::from([
            (key::OPERATION_NAME, Value::Text("chat".to_owned())),
            (key::INPUT_TOKENS, Value::Integer(1200)),
            (key::TIME_TO_FIRST_CHUNK, Value::Float(0.75)),
            (hive::OPEN, Value::Bool(true)),
            (hive::COST, Value::Float(f64::NAN)),
        ]);
        let trace = Trace {
            run,
            id: spans::trace_id(run),
            spans: vec![root, chat],
        };
        let bodies = traces(&[trace], &resource("9.9.9"), MOST_BATCH);
        assert_eq!(bodies.len(), 1);
        let trace_id = hex(run.as_bytes());
        let expected = json!({
            "resourceSpans": [{
                "resource": {"attributes": [
                    {"key": "service.name", "value": {"stringValue": "hive"}},
                    {"key": "service.version", "value": {"stringValue": "9.9.9"}},
                ]},
                "scopeSpans": [{
                    "scope": {
                        "name": "hive",
                        "version": VERSION,
                        "attributes": [
                            {"key": "hive.gen_ai.conventions", "value": {"stringValue": "0.1.0"}},
                        ],
                    },
                    "spans": [
                        {
                            "traceId": trace_id,
                            "spanId": "0102030405060708",
                            "name": "invoke_workflow nightly-import",
                            "kind": 1,
                            "startTimeUnixNano": "1765000000000000000",
                            "endTimeUnixNano": "1765000002500000000",
                            "attributes": [],
                            "status": {"code": 0},
                        },
                        {
                            "traceId": trace_id,
                            "spanId": "abababababababab",
                            "parentSpanId": "0102030405060708",
                            "name": "chat model-a",
                            "kind": 3,
                            "startTimeUnixNano": "1765000000000000000",
                            "endTimeUnixNano": "1765000002500000000",
                            "attributes": [
                                {"key": "gen_ai.operation.name", "value": {"stringValue": "chat"}},
                                {"key": "gen_ai.response.time_to_first_chunk", "value": {"doubleValue": 0.75}},
                                {"key": "gen_ai.usage.input_tokens", "value": {"intValue": "1200"}},
                                {"key": "hive.open", "value": {"boolValue": true}},
                            ],
                            "status": {"code": 2, "message": "overloaded"},
                        },
                    ],
                }],
            }],
        });
        assert_eq!(read(&bodies[0]), expected);
        assert!(
            !String::from_utf8_lossy(&bodies[0]).contains("schemaUrl"),
            "an empty URL of a schema is left out"
        );
    }

    /// `privacy::allowed` is the gate where a batch is written: a span that holds a key of
    /// content is written without it, and a build with debug assertions, as every test is, fails
    /// at it.
    #[test]
    #[cfg_attr(
        debug_assertions,
        should_panic(expected = "the export writes no key that privacy::allowed refuses")
    )]
    fn a_key_that_privacy_refuses_is_never_written() {
        let run = run(9);
        let mut span = built([9; 8], None, "chat");
        span.attributes
            .insert("gen_ai.input.messages", Value::Text("planted".to_owned()));
        span.attributes
            .insert(key::OPERATION_NAME, Value::Text("chat".to_owned()));
        let trace = Trace {
            run,
            id: spans::trace_id(run),
            spans: vec![span],
        };
        let bodies = traces(&[trace], &resource("1.0.0"), MOST_BATCH);
        // Reached only by a build without debug assertions: the key is left out, and the rest is
        // written.
        let body = String::from_utf8_lossy(&bodies[0]).into_owned();
        assert!(!body.contains("gen_ai.input.messages"), "{body}");
        assert!(!body.contains("planted"), "{body}");
        assert!(body.contains(key::OPERATION_NAME), "{body}");
    }

    #[test]
    fn ids_are_lowercase_hexadecimal_and_times_decimal_text() {
        assert_eq!(hex(&[0x00, 0x0f, 0xa0, 0xff]), "000fa0ff");
        let run = run(0xcd);
        let trace = hex(&spans::trace_id(run).0);
        assert_eq!(trace.len(), 32);
        assert_eq!(
            trace,
            run.to_string().replace('-', ""),
            "the trace id is the run id"
        );
        let span = hex(&SpanId([0xfe; 8]).0);
        assert_eq!(span, "fefefefefefefefe");
        assert!(
            trace
                .bytes()
                .chain(span.bytes())
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'))
        );
        assert_eq!(nanos(Timestamp::MIN), "0");
        assert_eq!(nanos(at(1)), "1000000");
        assert_eq!(nanos(at(1_765_000_000_123)), "1765000000123000000");
        assert_eq!(
            nanos(Timestamp::MAX),
            u64::MAX.to_string(),
            "a time past what 64 bits of nanoseconds hold is the greatest that they hold"
        );
        let integer = attribute(key::INPUT_TOKENS, &Value::Integer(-5)).expect("an attribute");
        assert_eq!(integer.value, AnyValue::IntValue("-5".to_owned()));
        assert_eq!(
            serde_json::to_value(&integer).expect("an attribute is written"),
            json!({"key": "gen_ai.usage.input_tokens", "value": {"intValue": "-5"}})
        );
    }

    #[test]
    fn a_trace_larger_than_a_batch_goes_in_several_whole_batches() {
        let run = run(3);
        let spans: Vec<spans::Span> = (0_u8..60)
            .map(|n| {
                let mut span = built([n + 1; 8], Some([1; 8]), &format!("execute_tool step-{n}"));
                span.attributes
                    .insert(key::TOOL_NAME, Value::Text("x".repeat(usize::from(n) * 7)));
                span
            })
            .collect();
        let trace = Trace {
            run,
            id: spans::trace_id(run),
            spans,
        };
        let resource = resource("1.0.0");
        let whole = traces(std::slice::from_ref(&trace), &resource, MOST_BATCH);
        assert_eq!(whole.len(), 1, "a trace that fits goes in one batch");
        let most = whole[0].len() / 5;
        let split = batches(std::slice::from_ref(&trace), &resource, most);
        assert!(split.len() >= 5, "{} batches", split.len());
        let mut sent = Vec::new();
        for batch in &split {
            assert!(batch.body.len() <= most, "a batch longer than its bound");
            let request = read(&batch.body);
            let spans = request["resourceSpans"][0]["scopeSpans"][0]["spans"]
                .as_array()
                .expect("each batch is a whole request");
            assert_eq!(spans.len(), batch.spans.len());
            for (written, (trace_id, span_id)) in spans.iter().zip(&batch.spans) {
                assert_eq!(written["traceId"], hex(&trace_id.0));
                assert_eq!(written["spanId"], hex(&span_id.0));
            }
            sent.extend(batch.spans.iter().map(|(_, span)| *span));
        }
        let all: Vec<SpanId> = trace.spans.iter().map(|span| span.id).collect();
        assert_eq!(sent, all, "every span once, in order");

        let one = batches(std::slice::from_ref(&trace), &resource, 10);
        assert_eq!(one.len(), 60, "a span longer than the bound goes alone");
        assert!(super::traces(&[], &resource, MOST_BATCH).is_empty());
    }

    #[test]
    fn a_metric_is_written_as_a_cumulative_sum_or_a_histogram_in_seconds() {
        let chat = Series {
            operation: "chat",
            provider: Some("anthropic"),
            request_model: None,
            model: Some("model-a".to_owned()),
            harness: "claude-code".to_owned(),
            tool: None,
        };
        let tool = Series {
            operation: "execute_tool",
            provider: None,
            request_model: None,
            model: None,
            harness: "claude-code".to_owned(),
            tool: Some("Read".to_owned()),
        };
        let mut durations = measures::Histogram {
            buckets: vec![0; 15],
            count: 3,
            sum: 1.5,
            min: Some(0.25),
            max: Some(1.0),
        };
        durations.buckets[5] = 1;
        durations.buckets[7] = 2;
        let input = Measured {
            name: "gen_ai.client.inference.usage.input_tokens",
            unit: "{token}",
            series: BTreeMap::from([(chat.clone(), Point::Sum(1500))]),
        };
        let tools = Measured {
            name: "gen_ai.execute_tool.duration",
            unit: "s",
            series: BTreeMap::from([(tool.clone(), Point::Histogram(durations))]),
        };
        let empty = Measured {
            name: "hive.cost",
            unit: "{microdollar}",
            series: BTreeMap::new(),
        };
        let since = at(1_765_000_000_000);
        let restarted = at(1_765_000_030_000);
        let start = |metric: &Measured, _: &Series| {
            if metric.unit == "s" { restarted } else { since }
        };
        let body = metrics(
            &[input, tools, empty],
            &resource("1.0.0"),
            at(1_765_000_060_000),
            &start,
        );
        let expected = json!({
            "resourceMetrics": [{
                "resource": {"attributes": [
                    {"key": "service.name", "value": {"stringValue": "hive"}},
                    {"key": "service.version", "value": {"stringValue": "1.0.0"}},
                ]},
                "scopeMetrics": [{
                    "scope": {
                        "name": "hive",
                        "version": VERSION,
                        "attributes": [
                            {"key": "hive.gen_ai.conventions", "value": {"stringValue": "0.1.0"}},
                        ],
                    },
                    "metrics": [
                        {
                            "name": "gen_ai.client.inference.usage.input_tokens",
                            "unit": "{token}",
                            "sum": {
                                "dataPoints": [{
                                    "attributes": [
                                        {"key": "gen_ai.operation.name", "value": {"stringValue": "chat"}},
                                        {"key": "gen_ai.provider.name", "value": {"stringValue": "anthropic"}},
                                        {"key": "gen_ai.response.model", "value": {"stringValue": "model-a"}},
                                        {"key": "gen_ai.token.modality", "value": {"stringValue": "unknown"}},
                                        {"key": "hive.harness", "value": {"stringValue": "claude-code"}},
                                    ],
                                    "startTimeUnixNano": "1765000000000000000",
                                    "timeUnixNano": "1765000060000000000",
                                    "asInt": "1500",
                                }],
                                "aggregationTemporality": 2,
                                "isMonotonic": true,
                            },
                        },
                        {
                            "name": "gen_ai.execute_tool.duration",
                            "unit": "s",
                            "histogram": {
                                "dataPoints": [{
                                    "attributes": [
                                        {"key": "gen_ai.operation.name", "value": {"stringValue": "execute_tool"}},
                                        {"key": "gen_ai.tool.name", "value": {"stringValue": "Read"}},
                                        {"key": "hive.harness", "value": {"stringValue": "claude-code"}},
                                    ],
                                    "startTimeUnixNano": "1765000030000000000",
                                    "timeUnixNano": "1765000060000000000",
                                    "count": "3",
                                    "sum": 1.5,
                                    "bucketCounts": ["0", "0", "0", "0", "0", "1", "0", "2", "0", "0", "0", "0", "0", "0", "0"],
                                    "explicitBounds": conventions::DURATION_BOUNDS,
                                    "min": 0.25,
                                    "max": 1.0,
                                }],
                                "aggregationTemporality": 2,
                            },
                        },
                    ],
                }],
            }],
        });
        assert_eq!(read(&body), expected);
    }

    /// The points of the metrics of a body, each with the name of its metric.
    fn points(body: &[u8]) -> Vec<(String, Json)> {
        let read = read(body);
        let metrics = read["resourceMetrics"][0]["scopeMetrics"][0]["metrics"]
            .as_array()
            .expect("the metrics of the batch")
            .clone();
        let mut points = Vec::new();
        for metric in metrics {
            let name = metric["name"].as_str().expect("a name").to_owned();
            let data = if metric["sum"].is_null() {
                &metric["histogram"]
            } else {
                &metric["sum"]
            };
            for point in data["dataPoints"].as_array().expect("the points") {
                points.push((name.clone(), point.clone()));
            }
        }
        points
    }

    #[test]
    fn a_series_whose_harness_is_not_known_names_none() {
        let unknown = Series {
            operation: "execute_tool",
            provider: None,
            request_model: None,
            model: None,
            harness: String::new(),
            tool: Some("Read".to_owned()),
        };
        let calls = Measured {
            name: "gen_ai.execute_tool.duration",
            unit: "s",
            series: BTreeMap::from([(unknown, Point::Histogram(measures::Histogram::default()))]),
        };
        let start = at(1_765_000_000_000);
        let body = metrics(&[calls], &resource("1.0.0"), start, &|_, _| start);
        let points = points(&body);
        assert_eq!(points.len(), 1, "one series gives one point");
        let keys: Vec<&str> = points[0].1["attributes"]
            .as_array()
            .expect("attributes")
            .iter()
            .filter_map(|pair| pair["key"].as_str())
            .collect();
        assert_eq!(keys, [key::OPERATION_NAME, key::TOOL_NAME]);
    }

    /// The wire writes the attributes of a series as `Metric::attributes` of measures.rs gives them,
    /// and no others: the one place that names them, the modality of a counter of tokens among
    /// them.
    #[test]
    fn each_series_is_written_with_the_attributes_that_its_metric_gives() {
        let series = |operation: &'static str,
                      provider: Option<&'static str>,
                      model: Option<&str>,
                      harness: &str,
                      tool: Option<&str>| {
            Series {
                operation,
                provider,
                request_model: None,
                model: model.map(str::to_owned),
                harness: harness.to_owned(),
                tool: tool.map(str::to_owned),
            }
        };
        let known = series(
            "chat",
            Some("anthropic"),
            Some("model-a"),
            "claude-code",
            None,
        );
        let unknown = series("chat", None, Some("model-b"), "", None);
        let call = series("execute_tool", None, None, "", Some("Read"));
        let written = [
            Measured {
                name: metric::OUTPUT_TOKENS,
                unit: "{token}",
                series: BTreeMap::from([
                    (known.clone(), Point::Sum(7)),
                    (unknown.clone(), Point::Sum(2)),
                ]),
            },
            Measured {
                name: metric::COST,
                unit: "{microdollar}",
                series: BTreeMap::from([(known.clone(), Point::Sum(1_250))]),
            },
            Measured {
                name: metric::TOOL_DURATION,
                unit: "s",
                series: BTreeMap::from([(call, Point::Histogram(measures::Histogram::default()))]),
            },
        ];
        let start = at(1_765_000_000_000);
        let body = metrics(&written, &resource("1.0.0"), start, &|_, _| start);
        let points = points(&body);
        let wanted: Vec<(String, Json)> = written
            .iter()
            .flat_map(|measured| {
                measured.series.keys().map(|series| {
                    let attributes: Vec<Json> = measured
                        .attributes(series)
                        .into_iter()
                        .map(|(key, value)| match value {
                            Value::Text(text) => {
                                json!({"key": key, "value": {"stringValue": text}})
                            }
                            other => panic!("a series holds text alone, not {other:?}"),
                        })
                        .collect();
                    (measured.name.to_owned(), Json::Array(attributes))
                })
            })
            .collect();
        let got: Vec<(String, Json)> = points
            .into_iter()
            .map(|(name, point)| (name, point["attributes"].clone()))
            .collect();
        assert_eq!(
            got, wanted,
            "each point carries the attributes of Metric::attributes in crates/hive-api/src/export/measures.rs, in their order"
        );
        let modality = json!({"key": key::TOKEN_MODALITY, "value": {"stringValue": conventions::MODALITY_UNKNOWN}});
        for (name, attributes) in &got {
            let has = attributes
                .as_array()
                .is_some_and(|all| all.contains(&modality));
            assert_eq!(
                has,
                name == metric::OUTPUT_TOKENS,
                "{name}: a counter of tokens, and no other metric, names the modality of conventions.rs"
            );
        }
    }

    /// Every batch that the wire writes, of spans and of metrics alike, names in its scope the
    /// version of the conventions for generative-AI systems that conventions.rs gives, and no URL
    /// of a schema while the conventions publish none.
    #[test]
    fn every_batch_names_the_version_of_the_conventions_in_its_scope() {
        let run = run(9);
        let trace = Trace {
            run,
            id: spans::trace_id(run),
            spans: vec![built([9; 8], None, "invoke_workflow nightly-import")],
        };
        let spent = Measured {
            name: metric::COST,
            unit: "{microdollar}",
            series: BTreeMap::from([(
                Series {
                    operation: "chat",
                    provider: None,
                    request_model: None,
                    model: None,
                    harness: String::new(),
                    tool: None,
                },
                Point::Sum(3),
            )]),
        };
        let start = at(1_765_000_000_000);
        let spans = traces(&[trace], &resource("1.0.0"), MOST_BATCH);
        assert_eq!(spans.len(), 1);
        let measured = metrics(&[spent], &resource("1.0.0"), start, &|_, _| start);
        let version = json!({
            "key": hive::GEN_AI_CONVENTIONS,
            "value": {"stringValue": conventions::GEN_AI_CONVENTIONS},
        });
        let wanted: Vec<Json> = conventions::SCOPE_ATTRIBUTES
            .iter()
            .map(|(key, value)| json!({"key": key, "value": {"stringValue": value}}))
            .collect();
        for (what, body, scope) in [
            (
                "spans",
                &spans[0],
                read(&spans[0])["resourceSpans"][0]["scopeSpans"][0].clone(),
            ),
            (
                "metrics",
                &measured,
                read(&measured)["resourceMetrics"][0]["scopeMetrics"][0].clone(),
            ),
        ] {
            assert_eq!(scope["scope"]["name"], conventions::SCOPE, "{what}");
            assert_eq!(
                scope["scope"]["attributes"],
                Json::Array(wanted.clone()),
                "{what}: the scope carries SCOPE_ATTRIBUTES of conventions.rs"
            );
            assert!(
                scope["scope"]["attributes"]
                    .as_array()
                    .is_some_and(|attributes| attributes.contains(&version)),
                "{what}: the scope names the version {} under {}",
                conventions::GEN_AI_CONVENTIONS,
                hive::GEN_AI_CONVENTIONS
            );
            assert_eq!(conventions::SCHEMA_URL, None);
            assert!(
                !String::from_utf8_lossy(body).contains("schemaUrl"),
                "{what}: no URL of a schema while the conventions publish none"
            );
        }
    }

    #[test]
    fn the_buckets_of_a_histogram_are_one_more_than_its_bounds() {
        let bounds = conventions::DURATION_BOUNDS.len();
        let short = measures::Histogram::default();
        let point = histogram_point(&short, Vec::new(), "0".to_owned(), "0".to_owned());
        assert_eq!(point.bucket_counts.len(), bounds + 1);
        let long = measures::Histogram {
            buckets: vec![1; bounds + 3],
            count: 17,
            sum: f64::INFINITY,
            min: Some(f64::NAN),
            max: Some(2.0),
        };
        let point = histogram_point(&long, Vec::new(), "0".to_owned(), "0".to_owned());
        assert_eq!(point.bucket_counts.len(), bounds + 1);
        assert_eq!(
            point.bucket_counts.last().map(String::as_str),
            Some("3"),
            "the counts past the last bucket are kept in it"
        );
        assert_eq!((point.sum, point.min, point.max), (0.0, None, Some(2.0)));
    }

    /// The keys that the generated spans carry.
    const KEYS: [&str; 7] = [
        key::OPERATION_NAME,
        key::AGENT_NAME,
        key::INPUT_TOKENS,
        key::TIME_TO_FIRST_CHUNK,
        key::ERROR_TYPE,
        hive::RUN_ID,
        hive::OPEN,
    ];

    fn value() -> impl Strategy<Value = Value> {
        prop_oneof![
            any::<String>().prop_map(Value::Text),
            any::<i64>().prop_map(Value::Integer),
            any::<f64>().prop_map(Value::Float),
            any::<bool>().prop_map(Value::Bool),
        ]
    }

    fn any_span() -> impl Strategy<Value = spans::Span> {
        (
            (
                any::<[u8; 16]>(),
                any::<[u8; 8]>(),
                any::<Option<[u8; 8]>>(),
            ),
            (any::<String>(), any::<bool>()),
            (
                0..=Timestamp::MAX.unix_millis(),
                0..=Timestamp::MAX.unix_millis(),
            ),
            prop::collection::btree_map(prop::sample::select(KEYS.to_vec()), value(), 0..7),
            any::<Option<String>>(),
        )
            .prop_map(
                |((of, id, parent), (name, client), (start, end), attributes, error)| {
                    let of = Of::Request(Uuid::from_bytes(of));
                    spans::Span {
                        of,
                        id: SpanId(if id == [0; 8] { [1; 8] } else { id }),
                        parent: parent.filter(|parent| *parent != [0; 8]).map(SpanId),
                        name,
                        kind: if client {
                            SpanKind::Client
                        } else {
                            SpanKind::Internal
                        },
                        start: at(start),
                        end: at(end),
                        attributes,
                        status: error.map_or(spans::Status::Unset, spans::Status::Error),
                    }
                },
            )
    }

    fn any_trace() -> impl Strategy<Value = Trace> {
        (
            any::<[u8; RANDOM_BYTES]>(),
            0..=Timestamp::MAX.unix_millis(),
            prop::collection::vec(any_span(), 0..12),
        )
            .prop_map(|(random, made, spans)| {
                let run = RunId::new(at(made), random);
                Trace {
                    run,
                    id: spans::trace_id(run),
                    spans,
                }
            })
    }

    /// Whether a text is `digits` lowercase hexadecimal digits.
    fn is_hex(text: &Json, digits: usize) -> bool {
        text.as_str().is_some_and(|text| {
            text.len() == digits && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
    }

    /// The value that an attribute read back stands for.
    fn read_value(value: &Json) -> Option<Value> {
        let object = value.as_object()?;
        if object.len() != 1 {
            return None;
        }
        let (form, inner) = object.iter().next()?;
        match form.as_str() {
            "stringValue" => inner.as_str().map(|text| Value::Text(text.to_owned())),
            "intValue" => inner.as_str()?.parse().ok().map(Value::Integer),
            "doubleValue" => inner.as_f64().map(Value::Float),
            "boolValue" => inner.as_bool().map(Value::Bool),
            _ => None,
        }
    }

    /// Whether a value read back is the value that was written: a number with a fraction to its
    /// last place or so, since the reader of JSON may round its last digit.
    fn same_value(read: &Value, written: &Value) -> bool {
        match (read, written) {
            (Value::Float(read), Value::Float(written)) => {
                (read - written).abs() <= written.abs() * 1e-15
            }
            (read, written) => read == written,
        }
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        #[test]
        fn every_batch_reads_back_as_otlp_json(
            traces in prop::collection::vec(any_trace(), 0..4),
            most in 200_usize..6000,
        ) {
            let resource = resource("1.0.0");
            let batches = batches(&traces, &resource, most);
            let mut read_back = Vec::new();
            for batch in &batches {
                prop_assert!(
                    batch.body.len() <= most || batch.spans.len() == 1,
                    "wire::batches in wire.rs wrote a batch of {} spans longer than its bound",
                    batch.spans.len()
                );
                let request: Json = serde_json::from_slice(&batch.body).expect("a batch is JSON");
                let resource_spans = request["resourceSpans"].as_array().expect("resourceSpans");
                prop_assert_eq!(resource_spans.len(), 1);
                let scope_spans = resource_spans[0]["scopeSpans"].as_array().expect("scopeSpans");
                prop_assert_eq!(scope_spans.len(), 1);
                prop_assert_eq!(&scope_spans[0]["scope"]["name"], "hive");
                let spans = scope_spans[0]["spans"].as_array().expect("spans");
                prop_assert_eq!(spans.len(), batch.spans.len());
                read_back.extend(spans.iter().cloned());
            }
            let written: Vec<(TraceId, &spans::Span)> = traces
                .iter()
                .flat_map(|trace| trace.spans.iter().map(move |span| (trace.id, span)))
                .collect();
            prop_assert_eq!(read_back.len(), written.len(), "every span is sent once");
            for (read, (trace, span)) in read_back.iter().zip(written) {
                prop_assert!(is_hex(&read["traceId"], 32), "the id of a trace is 32 lowercase hexadecimal digits");
                prop_assert_eq!(&read["traceId"], &hex(&trace.0));
                prop_assert!(is_hex(&read["spanId"], 16), "the id of a span is 16 lowercase hexadecimal digits");
                prop_assert_eq!(&read["spanId"], &hex(&span.id.0));
                match span.parent {
                    Some(parent) => prop_assert_eq!(&read["parentSpanId"], &hex(&parent.0)),
                    None => prop_assert!(read.get("parentSpanId").is_none(), "an empty parent is left out"),
                }
                prop_assert_eq!(&read["name"], &span.name);
                let kind = if span.kind == SpanKind::Client { 3 } else { 1 };
                prop_assert_eq!(&read["kind"], kind);
                prop_assert_eq!(&read["startTimeUnixNano"], &nanos(span.start));
                prop_assert_eq!(&read["endTimeUnixNano"], &nanos(span.end));
                for time in ["startTimeUnixNano", "endTimeUnixNano"] {
                    let digits = read[time].as_str().expect("a time is text");
                    prop_assert!(digits.parse::<u64>().is_ok(), "a time is decimal text of 64 bits");
                }
                let attributes = read["attributes"].as_array().expect("attributes");
                let keys: Vec<&str> = attributes.iter().map(|pair| pair["key"].as_str().expect("a key")).collect();
                let mut sorted = keys.clone();
                sorted.sort_unstable();
                prop_assert_eq!(&keys, &sorted, "the attributes stand in the order of their keys");
                let expected: Vec<(&str, &Value)> = span
                    .attributes
                    .iter()
                    .filter(|(_, value)| !matches!(value, Value::Float(float) if !float.is_finite()))
                    .map(|(key, value)| (*key, value))
                    .collect();
                prop_assert_eq!(attributes.len(), expected.len());
                for (pair, (key, value)) in attributes.iter().zip(expected) {
                    prop_assert_eq!(&pair["key"], key);
                    let read = read_value(&pair["value"]).expect("an attribute of one form");
                    prop_assert!(same_value(&read, value), "{:?} read back as {:?}", value, read);
                }
                match &span.status {
                    spans::Status::Unset => prop_assert_eq!(&read["status"], &json!({"code": 0})),
                    spans::Status::Error(class) if class.is_empty() => prop_assert_eq!(&read["status"], &json!({"code": 2})),
                    spans::Status::Error(class) => prop_assert_eq!(&read["status"], &json!({"code": 2, "message": class})),
                }
            }
        }
    }
}
