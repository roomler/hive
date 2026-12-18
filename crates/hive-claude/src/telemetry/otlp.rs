//! The reader of a request of OTLP logs over HTTP as JSON (`ExportLogsServiceRequest`): the
//! resources, each with its attributes and its records, and each record with its time and its
//! attributes. It reads no body of a record, which holds text, and nothing that it does not name.
//!
//! The mapping of protobuf to JSON writes a 64-bit integer as a string of decimal digits, and some
//! exporters write it as a number: both read as an integer. A double is never read as a float: it
//! is kept as the text of its number as the body wrote it ([`Value::Decimal`]), so that a figure
//! of money that comes as a double reaches `Money::from_dollars` as its text and never passes
//! through a float. A reader never panics, whatever the bytes: [`read`] is what the nightly fuzzing
//! lane of block B23 runs.
//!
//! The shape of the request is held: a body that is no JSON object with an array `resourceLogs`,
//! or whose resources, scopes, records or attributes are not of their shape, is no request of logs.
//! The value of one attribute is read alone: a value of a shape that the reader does not take, an
//! array, a map, bytes, a value of two kinds at once or an integer past 64 bits, reads as
//! [`Value::Other`] and leaves the rest of the body as it is. A key that the mapping does not name,
//! such as `body`, `severityText` or `droppedAttributesCount`, is passed over unread.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::value::RawValue;

/// The most bytes of one body: the bound of the daemon's door for telemetry.
pub const MOST: usize = 4 * 1024 * 1024;

/// One request of logs, as far as Hive reads it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Logs {
    /// The resources of the request, in their order.
    pub resources: Vec<Resource>,
}

/// One resource: the process that exported, with its records.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Resource {
    /// The attributes of the resource, such as `service.version`.
    pub attributes: Attributes,
    /// The records of every scope of the resource, in their order.
    pub records: Vec<LogRecord>,
}

/// One log record: one event of the harness.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LogRecord {
    /// `timeUnixNano`, where the record names one.
    pub time_unix_nano: Option<u64>,
    /// The attributes of the record, such as `event.name` and `session.id`.
    pub attributes: Attributes,
}

/// The attributes of a resource or a record, by key. A key named twice keeps its last value.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Attributes(pub BTreeMap<String, Value>);

impl Attributes {
    /// The text of a key, where its value is a string.
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.0.get(key) {
            Some(Value::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The count of a key: an integer from 0, or a string of decimal digits alone.
    pub fn count(&self, key: &str) -> Option<u64> {
        match self.0.get(key)? {
            Value::Integer(n) => u64::try_from(*n).ok(),
            Value::Text(text) if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) => {
                text.parse().ok()
            }
            _ => None,
        }
    }

    /// The truth of a key: a boolean, or the string `true` or `false`.
    pub fn truth(&self, key: &str) -> Option<bool> {
        match self.0.get(key)? {
            Value::Bool(truth) => Some(*truth),
            Value::Text(text) if text == "true" => Some(true),
            Value::Text(text) if text == "false" => Some(false),
            _ => None,
        }
    }

    /// The text of a number of a key, as the body wrote it: a double, an integer or a string, for a
    /// reader that takes the number from its text, as `Money::from_dollars` does.
    pub fn number_text(&self, key: &str) -> Option<String> {
        match self.0.get(key)? {
            Value::Decimal(text) | Value::Text(text) => Some(text.clone()),
            Value::Integer(n) => Some(n.to_string()),
            Value::Bool(_) | Value::Other => None,
        }
    }
}

/// The value of an attribute, as far as Hive reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Value {
    /// `stringValue`.
    Text(String),
    /// `intValue`, as a string of digits or as a number.
    Integer(i64),
    /// `boolValue`.
    Bool(bool),
    /// `doubleValue`, as the text of its number as the body wrote it, or the text of the string
    /// that the mapping writes for a double, such as `NaN`. It is never read as a float.
    Decimal(String),
    /// Any other value, an array, a map or bytes, which no reading of Hive takes.
    Other,
}

/// Why a body is no request of logs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotOtlp {
    /// It holds more than [`MOST`] bytes.
    TooLarge,
    /// It is no JSON, or no object with `resourceLogs`.
    NotLogs,
}

/// Reads a request of logs. It never panics.
pub fn read(bytes: &[u8]) -> Result<Logs, NotOtlp> {
    if bytes.len() > MOST {
        return Err(NotOtlp::TooLarge);
    }
    let request: Request<'_> = serde_json::from_slice(bytes).map_err(|_| NotOtlp::NotLogs)?;
    let resources = request
        .resource_logs
        .into_iter()
        .map(|logs| Resource {
            attributes: attributes(logs.resource.and_then(|resource| resource.attributes)),
            records: logs
                .scope_logs
                .unwrap_or_default()
                .into_iter()
                .flat_map(|scope| scope.log_records.unwrap_or_default())
                .map(|record| LogRecord {
                    time_unix_nano: record
                        .time_unix_nano
                        .and_then(|raw| integer(raw.get()))
                        .and_then(|nanos| u64::try_from(nanos).ok()),
                    attributes: attributes(record.attributes),
                })
                .collect(),
        })
        .collect();
    Ok(Logs { resources })
}

/// `ExportLogsServiceRequest`, as far as it is read. A field that the mapping leaves out, or
/// writes as `null`, is the empty list, as protobuf reads it.
#[derive(Deserialize)]
struct Request<'a> {
    #[serde(rename = "resourceLogs", borrow)]
    resource_logs: Vec<ResourceLogs<'a>>,
}

#[derive(Deserialize)]
struct ResourceLogs<'a> {
    #[serde(default, borrow)]
    resource: Option<ResourceJson<'a>>,
    #[serde(rename = "scopeLogs", default, borrow)]
    scope_logs: Option<Vec<ScopeLogs<'a>>>,
}

#[derive(Deserialize)]
struct ResourceJson<'a> {
    #[serde(default, borrow)]
    attributes: Option<Vec<KeyValue<'a>>>,
}

#[derive(Deserialize)]
struct ScopeLogs<'a> {
    #[serde(rename = "logRecords", default, borrow)]
    log_records: Option<Vec<RecordJson<'a>>>,
}

#[derive(Deserialize)]
struct RecordJson<'a> {
    #[serde(rename = "timeUnixNano", default, borrow)]
    time_unix_nano: Option<&'a RawValue>,
    #[serde(default, borrow)]
    attributes: Option<Vec<KeyValue<'a>>>,
}

#[derive(Deserialize)]
struct KeyValue<'a> {
    key: String,
    #[serde(default, borrow)]
    value: Option<&'a RawValue>,
}

/// `AnyValue`: one of its kinds, each read where the mapping writes it.
#[derive(Deserialize)]
struct AnyValue<'a> {
    #[serde(rename = "stringValue", default)]
    string_value: Option<String>,
    #[serde(rename = "boolValue", default)]
    bool_value: Option<bool>,
    #[serde(rename = "intValue", default, borrow)]
    int_value: Option<&'a RawValue>,
    #[serde(rename = "doubleValue", default, borrow)]
    double_value: Option<&'a RawValue>,
}

/// The attributes of a list of keys and values: a key named twice keeps its last value.
fn attributes(list: Option<Vec<KeyValue<'_>>>) -> Attributes {
    let mut read = BTreeMap::new();
    for pair in list.unwrap_or_default() {
        let value = pair.value.map_or(Value::Other, value);
        read.insert(pair.key, value);
    }
    Attributes(read)
}

/// The value of one attribute, read alone: [`Value::Other`] where it is of no kind that the reader
/// takes, or of more than one.
fn value(raw: &RawValue) -> Value {
    let Ok(any) = serde_json::from_str::<AnyValue<'_>>(raw.get()) else {
        return Value::Other;
    };
    match (
        any.string_value,
        any.bool_value,
        any.int_value,
        any.double_value,
    ) {
        (Some(text), None, None, None) => Value::Text(text),
        (None, Some(truth), None, None) => Value::Bool(truth),
        (None, None, Some(raw), None) => integer(raw.get()).map_or(Value::Other, Value::Integer),
        (None, None, None, Some(raw)) => decimal(raw.get()).map_or(Value::Other, Value::Decimal),
        _ => Value::Other,
    }
}

/// An integer of 64 bits from the raw text of a JSON value: a number of digits alone, with a
/// minus sign where it is below 0, or such digits in a string.
fn integer(raw: &str) -> Option<i64> {
    let digits = unquoted(raw)?;
    let unsigned = digits.strip_prefix('-').unwrap_or(digits);
    if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The text of a double from the raw text of a JSON value: a number as it was written, or the
/// text of a string of printable ASCII without a quote or a backslash.
fn decimal(raw: &str) -> Option<String> {
    let text = unquoted(raw)?;
    let plain = !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\');
    plain.then(|| text.to_owned())
}

/// The raw text of a JSON number, or the inside of a JSON string written without escapes.
fn unquoted(raw: &str) -> Option<&str> {
    match raw.strip_prefix('"') {
        Some(inside) => inside
            .strip_suffix('"')
            .filter(|text| !text.contains(['"', '\\'])),
        None => Some(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body of one resource with one record, with the attributes given as the JSON of a list.
    fn body(resource: &str, record: &str) -> String {
        format!(
            r#"{{"resourceLogs":[{{"resource":{{"attributes":{resource}}},"scopeLogs":[{{"scope":{{"name":"a-scope"}},"logRecords":[{record}]}}]}}]}}"#
        )
    }

    fn logs(text: &str) -> Logs {
        read(text.as_bytes()).unwrap_or_else(|why| panic!("{text} reads: {why:?}"))
    }

    #[test]
    fn a_request_reads_into_its_resources_records_and_attributes() {
        let text = body(
            r#"[{"key":"service.version","value":{"stringValue":"2.1.400"}}]"#,
            r#"{"timeUnixNano":"1893456000123000000","observedTimeUnixNano":"1","severityNumber":9,
               "body":{"stringValue":"claude_code.api_request"},
               "attributes":[{"key":"event.name","value":{"stringValue":"api_request"}},
                             {"key":"duration_ms","value":{"intValue":"5200"}},
                             {"key":"ttft_ms","value":{"intValue":800}},
                             {"key":"success","value":{"boolValue":true}},
                             {"key":"cost_usd","value":{"doubleValue":0.0123456}},
                             {"key":"tags","value":{"arrayValue":{"values":[]}}}],
               "droppedAttributesCount":0}"#,
        );
        let read = logs(&text);
        let [resource] = read.resources.as_slice() else {
            panic!("one resource: {read:?}");
        };
        assert_eq!(resource.attributes.text("service.version"), Some("2.1.400"));
        let [record] = resource.records.as_slice() else {
            panic!("one record: {resource:?}");
        };
        assert_eq!(record.time_unix_nano, Some(1_893_456_000_123_000_000));
        let attributes = &record.attributes;
        assert_eq!(attributes.text("event.name"), Some("api_request"));
        assert_eq!(attributes.count("duration_ms"), Some(5200), "a string");
        assert_eq!(attributes.count("ttft_ms"), Some(800), "a number");
        assert_eq!(attributes.truth("success"), Some(true));
        assert_eq!(
            attributes.0.get("cost_usd"),
            Some(&Value::Decimal("0.0123456".to_owned())),
            "a double is the text of its number"
        );
        assert_eq!(
            attributes.number_text("cost_usd").as_deref(),
            Some("0.0123456")
        );
        assert_eq!(attributes.0.get("tags"), Some(&Value::Other));
        assert!(
            !attributes.0.contains_key("body") && attributes.0.len() == 6,
            "the body of a record is not read: {attributes:?}"
        );
    }

    #[test]
    fn the_records_of_every_scope_and_resource_keep_their_order() {
        let record = |name: &str| {
            format!(
                r#"{{"attributes":[{{"key":"event.name","value":{{"stringValue":"{name}"}}}}]}}"#
            )
        };
        let text = format!(
            r#"{{"resourceLogs":[
                {{"scopeLogs":[{{"logRecords":[{},{}]}},{{"logRecords":[{}]}}]}},
                {{"resource":null,"scopeLogs":null}},
                {{"scopeLogs":[{{"logRecords":[{}]}}]}}]}}"#,
            record("a"),
            record("b"),
            record("c"),
            record("d"),
        );
        let read = logs(&text);
        let names: Vec<Vec<&str>> = read
            .resources
            .iter()
            .map(|resource| {
                resource
                    .records
                    .iter()
                    .filter_map(|record| record.attributes.text("event.name"))
                    .collect()
            })
            .collect();
        assert_eq!(names, [vec!["a", "b", "c"], vec![], vec!["d"]]);
        assert_eq!(logs(r#"{"resourceLogs":[]}"#), Logs::default());
    }

    #[test]
    fn a_key_named_twice_keeps_its_last_value() {
        let text = body(
            "[]",
            r#"{"attributes":[{"key":"k","value":{"stringValue":"first"}},{"key":"k","value":{"stringValue":"last"}}]}"#,
        );
        let read = logs(&text);
        assert_eq!(
            read.resources[0].records[0].attributes.text("k"),
            Some("last")
        );
    }

    #[test]
    fn a_value_of_no_kind_or_of_two_reads_as_other_and_the_body_still_reads() {
        for value in [
            r#"{}"#,
            r#"null"#,
            r#"{"stringValue":"a","intValue":"1"}"#,
            r#"{"intValue":"1.5"}"#,
            r#"{"intValue":"99999999999999999999"}"#,
            r#"{"intValue":true}"#,
            r#"{"doubleValue":"\u0031"}"#,
            r#"{"kvlistValue":{"values":[]}}"#,
            r#"{"bytesValue":"AAEC"}"#,
            r#"[1,2]"#,
            r#""text""#,
        ] {
            let text = body(
                "[]",
                &format!(r#"{{"attributes":[{{"key":"k","value":{value}}}]}}"#),
            );
            let read = logs(&text);
            assert_eq!(
                read.resources[0].records[0].attributes.0.get("k"),
                Some(&Value::Other),
                "{value}"
            );
        }
        let text = body("[]", r#"{"attributes":[{"key":"k"}]}"#);
        assert_eq!(
            logs(&text).resources[0].records[0].attributes.0.get("k"),
            Some(&Value::Other),
            "no value"
        );
    }

    #[test]
    fn an_integer_reads_from_a_string_or_a_number_and_a_count_is_from_0() {
        let cases = [
            (r#"{"intValue":"-7"}"#, Some(Value::Integer(-7)), None),
            (r#"{"intValue":-7}"#, Some(Value::Integer(-7)), None),
            (r#"{"intValue":"0"}"#, Some(Value::Integer(0)), Some(0)),
            (
                r#"{"intValue":9223372036854775807}"#,
                Some(Value::Integer(i64::MAX)),
                Some(i64::MAX.unsigned_abs()),
            ),
            (
                r#"{"stringValue":"42"}"#,
                Some(Value::Text("42".into())),
                Some(42),
            ),
            (
                r#"{"stringValue":"+42"}"#,
                Some(Value::Text("+42".into())),
                None,
            ),
            (
                r#"{"stringValue":""}"#,
                Some(Value::Text(String::new())),
                None,
            ),
        ];
        for (value, read, count) in cases {
            let text = body(
                "[]",
                &format!(r#"{{"attributes":[{{"key":"k","value":{value}}}]}}"#),
            );
            let attributes = &logs(&text).resources[0].records[0].attributes;
            assert_eq!(attributes.0.get("k"), read.as_ref(), "{value}");
            assert_eq!(attributes.count("k"), count, "{value}");
        }
    }

    #[test]
    fn a_time_reads_from_a_string_or_a_number_and_is_none_otherwise() {
        for (time, read) in [
            (r#""1893456000000000000""#, Some(1_893_456_000_000_000_000)),
            ("1893456000000000000", Some(1_893_456_000_000_000_000)),
            (r#""-1""#, None),
            (r#""soon""#, None),
            ("1.5e18", None),
            ("null", None),
            (r#"{"low":1,"high":2}"#, None),
        ] {
            let text = body("[]", &format!(r#"{{"timeUnixNano":{time}}}"#));
            assert_eq!(
                logs(&text).resources[0].records[0].time_unix_nano,
                read,
                "{time}"
            );
        }
    }

    #[test]
    fn a_body_that_is_no_request_of_logs_is_refused() {
        for text in [
            "",
            "not JSON",
            "[]",
            "{}",
            r#"{"resourceLogs":{}}"#,
            r#"{"resourceLogs":null}"#,
            r#"{"resourceLogs":[1]}"#,
            r#"{"resourceLogs":[{"scopeLogs":[{"logRecords":[{"attributes":{}}]}]}]}"#,
            r#"{"resourceLogs":[{"scopeLogs":[{"logRecords":[{"attributes":[{"value":{}}]}]}]}]}"#,
            r#"{"resourceMetrics":[]}"#,
            r#"{"resourceLogs":[]} trailing"#,
        ] {
            assert_eq!(read(text.as_bytes()), Err(NotOtlp::NotLogs), "{text}");
        }
        let large = format!(r#"{{"resourceLogs":[],"pad":"{}"}}"#, "x".repeat(MOST));
        assert_eq!(read(large.as_bytes()), Err(NotOtlp::TooLarge));
        assert_eq!(read(&[0xff, 0xfe]), Err(NotOtlp::NotLogs));
    }
}
