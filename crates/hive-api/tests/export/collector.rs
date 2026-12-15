//! A collector of OTLP over HTTP for the tests, on a port of the loopback address: it takes posts
//! to `/v1/traces` and `/v1/metrics`, answers each with the next status of its script (200 once
//! the script is done), and keeps the posts that it answered with a status of 2xx, and the spans
//! of those posts by the ids of their trace and their own, the last copy winning.
//!
//! It is strict where a real collector may be lenient: a post whose head is not the head that the
//! export writes, or whose body is not OTLP in the encoding JSON as the export writes it (ids of
//! lowercase hexadecimal digits of their lengths, whole numbers of 64 bits as decimal text, the
//! numbers of the kinds, no field that the protocol does not name), is answered with 400 and kept
//! as a fault, which a test reads with [`Collector::faults`].
//!
//! It runs on a thread of its own and stops when it is dropped. It can hold the posts that come,
//! unanswered, until it is released, as a collector that hangs does. No test waits for real time:
//! a test that waits for a post waits on a condition of the collector, within a bound that only a
//! collector that never answers reaches.

use std::collections::{BTreeMap, VecDeque};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_api::export::settings::Endpoint;
use serde_json::{Map, Value};

/// The longest wait of the socket of the collector for the bytes of a post.
const READ: Duration = Duration::from_secs(30);

/// The longest head of a post that the collector reads.
const MOST_HEAD: usize = 64 * 1024;

/// The longest body of a post that the collector reads: twice the batch of the export.
const MOST_BODY: usize = 8 * 1024 * 1024;

/// One post that the collector took.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Post {
    /// The path: `/v1/traces` or `/v1/metrics`, below the path of the endpoint.
    pub path: String,
    /// The headers, by their names in lower case.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Post {
    /// The value of a header, by its name in lower case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(own, _)| own == name)
            .map(|(_, value)| value.as_str())
    }
}

/// A span that the collector took, as it read it.
#[derive(Clone, PartialEq, Debug)]
pub struct Collected {
    /// The id of its trace: 32 lowercase hexadecimal digits.
    pub trace: String,
    /// Its id: 16 lowercase hexadecimal digits.
    pub span: String,
    /// The id of its parent, where it has one.
    pub parent: Option<String>,
    /// Its name.
    pub name: String,
    /// Its kind: 1 internal, 3 client.
    pub kind: u64,
    /// Its start, in nanoseconds.
    pub start: u64,
    /// Its end, in nanoseconds.
    pub end: u64,
    /// Its attributes: each value as the object of OTLP, such as `{"stringValue": "chat"}`.
    pub attributes: BTreeMap<String, Value>,
    /// The code of its status: 0 unset, 2 error.
    pub status: u64,
}

impl Collected {
    /// The text of a text attribute.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.attributes.get(key)?.get("stringValue")?.as_str()
    }
}

/// A collector on the loopback address.
#[derive(Debug)]
pub struct Collector {
    address: SocketAddr,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// What the thread of the collector and the test share.
#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    stopped: AtomicBool,
}

/// What the collector saw.
#[derive(Debug, Default)]
struct State {
    script: VecDeque<u16>,
    held: bool,
    arrived: usize,
    taken: Vec<Post>,
    spans: BTreeMap<(String, String), Collected>,
    faults: Vec<String>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Collector {
    /// A collector on a free port of `127.0.0.1` that answers every post with 200.
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port of the loopback address");
        let address = listener.local_addr().expect("the address of the collector");
        let shared = Arc::new(Shared::default());
        let serving = Arc::clone(&shared);
        let thread = thread::spawn(move || {
            for stream in listener.incoming() {
                if serving.stopped.load(Ordering::SeqCst) {
                    return;
                }
                if let Ok(stream) = stream {
                    serve(&serving, stream);
                }
            }
        });
        Self {
            address,
            shared,
            thread: Some(thread),
        }
    }

    /// Its address.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Its address as the endpoint of the export, with no path.
    pub fn endpoint(&self) -> Endpoint {
        Endpoint {
            host: self.address.ip().to_string(),
            port: self.address.port(),
            path: String::new(),
        }
    }

    /// Answers the next posts with these statuses, in order.
    pub fn answer(&self, statuses: &[u16]) {
        self.shared.state().script.extend(statuses);
    }

    /// Holds every post that comes, unanswered, until [`Collector::release`].
    pub fn hold(&self) {
        self.shared.state().held = true;
    }

    /// Answers the posts that it held, and every later one at once.
    pub fn release(&self) {
        self.shared.state().held = false;
        self.shared.changed.notify_all();
    }

    /// The posts that it took, in the order they came.
    pub fn taken(&self) -> Vec<Post> {
        self.shared.state().taken.clone()
    }

    /// The spans of the posts that it took, in the order of their trace and their own ids, each
    /// as its last copy.
    pub fn spans(&self) -> Vec<Collected> {
        self.shared.state().spans.values().cloned().collect()
    }

    /// Why it refused the posts that were not as the export writes them.
    pub fn faults(&self) -> Vec<String> {
        self.shared.state().faults.clone()
    }

    /// Waits until `count` posts came, answered or held, or `within` passed. Whether they came.
    pub fn arrived(&self, count: usize, within: Duration) -> bool {
        self.wait(within, |state| state.arrived >= count)
    }

    /// Waits until it took `count` posts, or `within` passed. Whether it took them.
    pub fn took(&self, count: usize, within: Duration) -> bool {
        self.wait(within, |state| state.taken.len() >= count)
    }

    fn wait(&self, within: Duration, done: impl Fn(&State) -> bool) -> bool {
        let state = self.shared.state();
        let (state, _) = self
            .shared
            .changed
            .wait_timeout_while(state, within, |state| !done(state))
            .unwrap_or_else(PoisonError::into_inner);
        done(&state)
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        self.release();
        // A connection wakes the thread from its wait for the next one, and it sees the stop.
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Reads one post, answers it, and keeps what it took.
fn serve(shared: &Shared, mut stream: TcpStream) {
    if stream.set_read_timeout(Some(READ)).is_err() {
        return;
    }
    let Ok(Some(request)) = read(&mut stream) else {
        return;
    };
    let mut state = shared.state();
    state.arrived += 1;
    shared.changed.notify_all();
    while state.held && !shared.stopped.load(Ordering::SeqCst) {
        state = shared
            .changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
    }
    let status = match check(&request) {
        Ok(spans) => {
            let status = state.script.pop_front().unwrap_or(200);
            if (200..300).contains(&status) {
                for span in spans {
                    state
                        .spans
                        .insert((span.trace.clone(), span.span.clone()), span);
                }
                state.taken.push(request);
            }
            status
        }
        Err(fault) => {
            state.faults.push(fault);
            400
        }
    };
    shared.changed.notify_all();
    drop(state);
    let body = "{}";
    let answer = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        reason(status),
        body.len()
    );
    let _ = stream.write_all(answer.as_bytes());
    let _ = stream.flush();
}

/// The reason phrase of a status, which no reader needs.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

/// Reads the head and the body of a post. `None` for a connection that sent nothing, as the
/// collector's own wake at its stop does.
fn read(stream: &mut TcpStream) -> io::Result<Option<Post>> {
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 16 * 1024];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
        if bytes.len() > MOST_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a long head"));
        }
        match stream.read(&mut chunk)? {
            0 if bytes.is_empty() => return Ok(None),
            0 => return Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
            read => bytes.extend_from_slice(&chunk[..read]),
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let line = lines.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MOST_BODY);
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length {
        match stream.read(&mut chunk)? {
            0 => break,
            read => body.extend_from_slice(&chunk[..read]),
        }
    }
    let path = match line.split(' ').collect::<Vec<_>>()[..] {
        ["POST", path, "HTTP/1.1"] => path.to_owned(),
        _ => format!("not a post of HTTP/1.1: {line}"),
    };
    Ok(Some(Post {
        path,
        headers,
        body,
    }))
}

/// Checks a post against the head and the body that the export writes, and gives the spans of a
/// post of traces.
fn check(post: &Post) -> Result<Vec<Collected>, String> {
    let header = |name: &str| post.header(name).ok_or(format!("no header {name}"));
    if header("content-type")? != "application/json" {
        return Err("the body is not declared JSON".to_owned());
    }
    if header("connection")? != "close" {
        return Err("the connection is not closed after the post".to_owned());
    }
    if !header("user-agent")?.starts_with("hive/") {
        return Err("the user agent is not Hive".to_owned());
    }
    header("host")?;
    if header("content-length")? != post.body.len().to_string() {
        return Err("the length is not the length of the body".to_owned());
    }
    if post.header("transfer-encoding").is_some() {
        return Err("a post of the export has no transfer encoding".to_owned());
    }
    let body: Value =
        serde_json::from_slice(&post.body).map_err(|error| format!("not JSON: {error}"))?;
    if post.path.ends_with("/v1/traces") {
        traces(&body)
    } else if post.path.ends_with("/v1/metrics") {
        metrics(&body).map(|()| Vec::new())
    } else {
        Err(format!("the path {} is no signal of OTLP", post.path))
    }
}

/// An object with these fields and no others, the required ones among them.
fn object<'a>(
    value: &'a Value,
    at: &str,
    fields: &[&str],
    required: &[&str],
) -> Result<&'a Map<String, Value>, String> {
    let object = value.as_object().ok_or(format!("{at} is not an object"))?;
    if let Some(field) = object
        .keys()
        .find(|field| !fields.contains(&field.as_str()))
    {
        return Err(format!(
            "{at} has the field {field}, which OTLP does not name"
        ));
    }
    if let Some(field) = required.iter().find(|field| !object.contains_key(**field)) {
        return Err(format!("{at} has no field {field}"));
    }
    Ok(object)
}

/// An array.
fn array<'a>(value: Option<&'a Value>, at: &str) -> Result<&'a [Value], String> {
    value
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or(format!("{at} is not an array"))
}

/// A text.
fn text<'a>(value: Option<&'a Value>, at: &str) -> Result<&'a str, String> {
    value
        .and_then(Value::as_str)
        .ok_or(format!("{at} is not a text"))
}

/// Lowercase hexadecimal digits, as many as the id has, and not all zero.
fn id(value: Option<&Value>, digits: usize, at: &str) -> Result<String, String> {
    let id = text(value, at)?;
    let hex = id
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if id.len() != digits || !hex {
        return Err(format!("{at} is not {digits} lowercase hexadecimal digits"));
    }
    if id.bytes().all(|byte| byte == b'0') {
        return Err(format!("{at} is all zero"));
    }
    Ok(id.to_owned())
}

/// A whole number of 64 bits without a sign, as decimal text with no sign and no leading zero.
fn decimal(value: Option<&Value>, at: &str) -> Result<u64, String> {
    let digits = text(value, at)?;
    let canonical = !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    canonical
        .then(|| digits.parse().ok())
        .flatten()
        .ok_or(format!("{at} is not decimal text of 64 bits"))
}

/// A whole number, as the protocol has it.
fn whole(value: Option<&Value>, at: &str) -> Result<u64, String> {
    value
        .and_then(Value::as_u64)
        .ok_or(format!("{at} is not a whole number"))
}

/// The attributes: each a key, once, and a value of one form.
fn attributes(value: Option<&Value>, at: &str) -> Result<BTreeMap<String, Value>, String> {
    let mut read = BTreeMap::new();
    for pair in array(value, at)? {
        let pair = object(pair, at, &["key", "value"], &["key", "value"])?;
        let key = text(pair.get("key"), at)?;
        let value = object(
            &pair["value"],
            at,
            &["stringValue", "intValue", "doubleValue", "boolValue"],
            &[],
        )?;
        let [(form, inner)] = value.iter().collect::<Vec<_>>()[..] else {
            return Err(format!("the value of {key} is not of one form"));
        };
        let valid = match form.as_str() {
            "stringValue" => inner.is_string(),
            "intValue" => inner
                .as_str()
                .is_some_and(|digits| digits.parse::<i64>().is_ok() && !digits.starts_with('+')),
            "doubleValue" => inner.is_number(),
            _ => inner.is_boolean(),
        };
        if key.is_empty() || !valid {
            return Err(format!("the attribute {key} of {at} is not of its form"));
        }
        if read.insert(key.to_owned(), pair["value"].clone()).is_some() {
            return Err(format!("the key {key} stands twice in {at}"));
        }
    }
    Ok(read)
}

/// The resource and the scope of a batch.
fn resource_and_scope(resource: &Value, scope: &Value) -> Result<(), String> {
    let resource = object(resource, "the resource", &["attributes"], &["attributes"])?;
    attributes(resource.get("attributes"), "the resource")?;
    let scope = object(
        scope,
        "the scope",
        &["name", "version", "attributes"],
        &["name"],
    )?;
    if text(scope.get("name"), "the scope")?.is_empty() {
        return Err("the scope has no name".to_owned());
    }
    if scope.contains_key("version") {
        text(scope.get("version"), "the version of the scope")?;
    }
    if scope.contains_key("attributes") {
        attributes(scope.get("attributes"), "the scope")?;
    }
    Ok(())
}

/// The spans of a batch of traces.
fn traces(body: &Value) -> Result<Vec<Collected>, String> {
    let body = object(body, "the request", &["resourceSpans"], &["resourceSpans"])?;
    let mut collected = Vec::new();
    for resource in array(body.get("resourceSpans"), "resourceSpans")? {
        let resource = object(
            resource,
            "resourceSpans",
            &["resource", "scopeSpans", "schemaUrl"],
            &["resource", "scopeSpans"],
        )?;
        for scope in array(resource.get("scopeSpans"), "scopeSpans")? {
            let scope = object(
                scope,
                "scopeSpans",
                &["scope", "spans", "schemaUrl"],
                &["scope", "spans"],
            )?;
            resource_and_scope(&resource["resource"], &scope["scope"])?;
            for span in array(scope.get("spans"), "spans")? {
                collected.push(span_of(span)?);
            }
        }
    }
    Ok(collected)
}

/// One span.
fn span_of(span: &Value) -> Result<Collected, String> {
    let fields = [
        "traceId",
        "spanId",
        "parentSpanId",
        "name",
        "kind",
        "startTimeUnixNano",
        "endTimeUnixNano",
        "attributes",
        "status",
    ];
    let required: Vec<&str> = fields
        .iter()
        .copied()
        .filter(|field| *field != "parentSpanId")
        .collect();
    let span = object(span, "a span", &fields, &required)?;
    let trace = id(span.get("traceId"), 32, "the id of a trace")?;
    let own = id(span.get("spanId"), 16, "the id of a span")?;
    let parent = match span.get("parentSpanId") {
        Some(parent) => Some(id(Some(parent), 16, "the id of a parent")?),
        None => None,
    };
    let name = text(span.get("name"), "the name of a span")?;
    if name.is_empty() {
        return Err("a span has no name".to_owned());
    }
    let kind = whole(span.get("kind"), "the kind of a span")?;
    if !matches!(kind, 1 | 3) {
        return Err(format!("the kind {kind} is not one that the export writes"));
    }
    let start = decimal(span.get("startTimeUnixNano"), "the start of a span")?;
    let end = decimal(span.get("endTimeUnixNano"), "the end of a span")?;
    if end < start {
        return Err(format!("the span {own} ends before it starts"));
    }
    let status = object(&span["status"], "a status", &["code", "message"], &["code"])?;
    let code = whole(status.get("code"), "the code of a status")?;
    if !matches!(code, 0 | 2) {
        return Err(format!(
            "the status {code} is not one that the export writes"
        ));
    }
    if status.contains_key("message") {
        text(status.get("message"), "the message of a status")?;
    }
    Ok(Collected {
        trace,
        span: own,
        parent,
        name: name.to_owned(),
        kind,
        start,
        end,
        attributes: attributes(span.get("attributes"), "a span")?,
        status: code,
    })
}

/// A batch of metrics.
fn metrics(body: &Value) -> Result<(), String> {
    let body = object(
        body,
        "the request",
        &["resourceMetrics"],
        &["resourceMetrics"],
    )?;
    for resource in array(body.get("resourceMetrics"), "resourceMetrics")? {
        let resource = object(
            resource,
            "resourceMetrics",
            &["resource", "scopeMetrics", "schemaUrl"],
            &["resource", "scopeMetrics"],
        )?;
        for scope in array(resource.get("scopeMetrics"), "scopeMetrics")? {
            let scope = object(
                scope,
                "scopeMetrics",
                &["scope", "metrics", "schemaUrl"],
                &["scope", "metrics"],
            )?;
            resource_and_scope(&resource["resource"], &scope["scope"])?;
            for metric in array(scope.get("metrics"), "metrics")? {
                metric_of(metric)?;
            }
        }
    }
    Ok(())
}

/// One metric: a cumulative sum that only grows, or a cumulative histogram.
fn metric_of(metric: &Value) -> Result<(), String> {
    let metric = object(
        metric,
        "a metric",
        &["name", "unit", "description", "sum", "histogram"],
        &["name", "unit"],
    )?;
    let name = text(metric.get("name"), "the name of a metric")?;
    let times = |point: &Map<String, Value>| -> Result<(), String> {
        attributes(point.get("attributes"), name)?;
        let start = decimal(point.get("startTimeUnixNano"), name)?;
        let time = decimal(point.get("timeUnixNano"), name)?;
        if time < start {
            return Err(format!("a point of {name} stands before its start"));
        }
        Ok(())
    };
    match (metric.get("sum"), metric.get("histogram")) {
        (Some(sum), None) => {
            let sum = object(
                sum,
                name,
                &["dataPoints", "aggregationTemporality", "isMonotonic"],
                &["dataPoints", "aggregationTemporality", "isMonotonic"],
            )?;
            if whole(sum.get("aggregationTemporality"), name)? != 2
                || sum.get("isMonotonic") != Some(&Value::Bool(true))
            {
                return Err(format!("{name} is not a cumulative sum that only grows"));
            }
            for data in array(sum.get("dataPoints"), name)? {
                let fields = ["attributes", "startTimeUnixNano", "timeUnixNano", "asInt"];
                let data = object(data, name, &fields, &fields)?;
                times(data)?;
                let value = text(data.get("asInt"), name)?;
                if value.parse::<i64>().is_err() {
                    return Err(format!("a point of {name} is not decimal text"));
                }
            }
        }
        (None, Some(histogram)) => {
            let histogram = object(
                histogram,
                name,
                &["dataPoints", "aggregationTemporality"],
                &["dataPoints", "aggregationTemporality"],
            )?;
            if whole(histogram.get("aggregationTemporality"), name)? != 2 {
                return Err(format!("{name} is not a cumulative histogram"));
            }
            for data in array(histogram.get("dataPoints"), name)? {
                let fields = [
                    "attributes",
                    "startTimeUnixNano",
                    "timeUnixNano",
                    "count",
                    "sum",
                    "bucketCounts",
                    "explicitBounds",
                ];
                let mut allowed = fields.to_vec();
                allowed.extend(["min", "max"]);
                let object = object(data, name, &allowed, &fields)?;
                times(object)?;
                let count = decimal(object.get("count"), name)?;
                let buckets = array(object.get("bucketCounts"), name)?
                    .iter()
                    .map(|bucket| decimal(Some(bucket), name))
                    .collect::<Result<Vec<u64>, String>>()?;
                let bounds = array(object.get("explicitBounds"), name)?;
                let bounds: Vec<f64> = bounds.iter().filter_map(Value::as_f64).collect();
                if buckets.len() != bounds.len() + 1 {
                    return Err(format!("{name} has not one bucket more than its bounds"));
                }
                if bounds.windows(2).any(|pair| pair[0] >= pair[1]) {
                    return Err(format!("the bounds of {name} do not rise"));
                }
                if buckets.iter().sum::<u64>() != count {
                    return Err(format!("the buckets of {name} do not sum to its count"));
                }
                for field in ["sum", "min", "max"] {
                    if object.get(field).is_some_and(|value| !value.is_number()) {
                        return Err(format!("the {field} of {name} is not a number"));
                    }
                }
            }
        }
        _ => return Err(format!("{name} is not one sum or one histogram")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The tests of the post of a batch over HTTP against the collector, on three systems.

    use std::collections::BTreeMap;
    use std::io::{self, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, mpsc};
    use std::thread;

    use hive_api::export::measures::{Metric, Point, Series};
    use hive_api::export::otlp::http::{Http, IO, MOST_POST};
    use hive_api::export::otlp::{MOST_BATCH, Outcome, Signal, Transport, outcome, wire};
    use hive_api::export::settings::{Endpoint, Header, HeaderValue};
    use hive_api::export::spans::{Of, Span, SpanId, SpanKind, Status, Trace, Value, trace_id};
    use hive_core::clock::SimulatedClock;
    use hive_core::id::RunId;
    use hive_core::time::{Duration as Lapse, Timestamp};

    use super::{Collector, Duration};

    /// The bound of a wait for the collector, which only a collector that never answers reaches.
    const WITHIN: Duration = Duration::from_secs(120);

    /// The length of a post that fills the buffers of the loopback address on every system, so
    /// that its write waits where its collector reads nothing.
    const LARGE: usize = 32 * 1024 * 1024;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("a time in range")
    }

    /// A clock of Hive that stands still until a test moves it.
    fn clock() -> SimulatedClock {
        SimulatedClock::new(at(1_765_000_000_000))
    }

    /// A transport whose clock stands still, so no post reaches its deadline.
    fn http(endpoint: Endpoint, headers: Vec<Header>) -> Http {
        Http::new(endpoint, headers, Arc::new(clock()))
    }

    /// Moves the clock of a post past its deadline.
    fn past_the_deadline(clock: &SimulatedClock) {
        let most = u64::try_from(MOST_POST.as_millis()).expect("a bound of a minute");
        clock.advance(Lapse::from_millis(most + 1).expect("a bound of a minute"));
    }

    /// A trace of one run with its span and one tool call below it.
    fn trace() -> Trace {
        let run = RunId::new(at(1_765_000_000_000), [9; 10]);
        let root = Span {
            of: Of::Run(run),
            id: SpanId([1, 2, 3, 4, 5, 6, 7, 8]),
            parent: None,
            name: "invoke_workflow nightly-import".to_owned(),
            kind: SpanKind::Internal,
            start: at(1_765_000_000_000),
            end: at(1_765_000_009_000),
            attributes: BTreeMap::from([("hive.open", Value::Bool(true))]),
            status: Status::Unset,
        };
        let call = Span {
            of: Of::Call(uuid::Uuid::from_bytes([4; 16])),
            id: SpanId([0xa1; 8]),
            parent: Some(root.id),
            name: "execute_tool Read".to_owned(),
            kind: SpanKind::Client,
            start: at(1_765_000_001_000),
            end: at(1_765_000_001_250),
            attributes: BTreeMap::from([
                ("gen_ai.tool.name", Value::Text("Read".to_owned())),
                ("hive.tool.result_size", Value::Integer(2048)),
            ]),
            status: Status::Error("refused".to_owned()),
        };
        Trace {
            run,
            id: trace_id(run),
            spans: vec![root, call],
        }
    }

    fn body() -> Vec<u8> {
        let mut batches = wire::traces(&[trace()], &wire::resource("1.0.0"), MOST_BATCH);
        assert_eq!(batches.len(), 1);
        batches.remove(0)
    }

    fn scope_header() -> Header {
        Header {
            name: "x-scope".to_owned(),
            value: HeaderValue::Plain("team-a".to_owned()),
        }
    }

    /// A server of one connection on the loopback address, beside the collector: it reads one
    /// post, then does on the socket what `answer` does, and closes it.
    fn one(answer: impl FnOnce(&mut TcpStream) + Send + 'static) -> Endpoint {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address");
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept()
                && stream.set_read_timeout(Some(super::READ)).is_ok()
                && let Ok(Some(_)) = super::read(&mut stream)
            {
                answer(&mut stream);
            }
        });
        Endpoint {
            host: address.ip().to_string(),
            port: address.port(),
            path: String::new(),
        }
    }

    /// RFC 9110, 15.2: a client reads past the interim answers that come before the answer, even
    /// where it asked for none. A collector, or a proxy before it, that sends `100 Continue` and
    /// then 200 took the batch, which is not sent again.
    #[test]
    fn an_interim_answer_before_the_answer_is_passed_over() {
        let endpoint = one(|stream| {
            let _ = stream.write_all(
                b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
            );
        });
        let mut http = http(endpoint, Vec::new());
        assert_eq!(
            outcome(http.post(Signal::Traces, &body())),
            Outcome::Taken { refused: 0 },
            "the collector took the batch with 200 after an interim 100"
        );
    }

    #[test]
    fn a_post_reaches_the_test_collector_on_the_loopback_address() {
        let collector = Collector::start();
        let mut http = http(collector.endpoint(), vec![scope_header()]);
        let answer = http.post(Signal::Traces, &body());
        assert_eq!(outcome(answer), Outcome::Taken { refused: 0 });
        assert!(collector.faults().is_empty(), "{:?}", collector.faults());
        let taken = collector.taken();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].path, "/v1/traces");
        assert_eq!(taken[0].header("x-scope"), Some("team-a"));
        assert_eq!(taken[0].header("content-type"), Some("application/json"));
        assert_eq!(taken[0].body, body());

        let spans = collector.spans();
        assert_eq!(spans.len(), 2);
        let trace = trace();
        let trace_id = wire::hex(&trace.id.0);
        let root = &spans[0];
        assert_eq!(
            (
                root.trace.as_str(),
                root.span.as_str(),
                root.parent.as_deref()
            ),
            (trace_id.as_str(), "0102030405060708", None)
        );
        assert_eq!(
            (root.name.as_str(), root.kind, root.status),
            ("invoke_workflow nightly-import", 1, 0)
        );
        assert_eq!(
            (root.start, root.end),
            (1_765_000_000_000_000_000, 1_765_000_009_000_000_000)
        );
        let call = &spans[1];
        assert_eq!(call.span, "a1a1a1a1a1a1a1a1");
        assert_eq!(call.parent.as_deref(), Some("0102030405060708"));
        assert_eq!((call.kind, call.status), (3, 2));
        assert_eq!(call.text("gen_ai.tool.name"), Some("Read"));
        assert_eq!(
            call.attributes.get("hive.tool.result_size"),
            Some(&serde_json::json!({"intValue": "2048"}))
        );

        let measured = Metric {
            name: "gen_ai.client.inference.usage.output_tokens",
            unit: "{token}",
            series: BTreeMap::from([(
                Series {
                    operation: "chat",
                    provider: Some("anthropic"),
                    request_model: None,
                    model: Some("model-a".to_owned()),
                    harness: "claude-code".to_owned(),
                    tool: None,
                },
                Point::Sum(42),
            )]),
        };
        let metrics = wire::metrics(
            &[measured],
            &wire::resource("1.0.0"),
            at(1_765_000_060_000),
            &|_, _| at(1_765_000_000_000),
        );
        let answer = http.post(Signal::Metrics, &metrics);
        assert_eq!(outcome(answer), Outcome::Taken { refused: 0 });
        assert!(collector.faults().is_empty(), "{:?}", collector.faults());
        assert_eq!(collector.taken()[1].path, "/v1/metrics");
    }

    #[test]
    fn localhost_reaches_a_collector_on_127_0_0_1_on_every_system() {
        let collector = Collector::start();
        let endpoint = Endpoint {
            host: "localhost".to_owned(),
            port: collector.address().port(),
            path: "/otlp".to_owned(),
        };
        let mut http = http(endpoint, Vec::new());
        let answer = http.post(Signal::Traces, &body());
        assert_eq!(outcome(answer), Outcome::Taken { refused: 0 });
        assert_eq!(collector.taken()[0].path, "/otlp/v1/traces");
        assert!(
            collector.taken()[0]
                .header("host")
                .is_some_and(|host| host.starts_with("localhost:"))
        );
    }

    #[test]
    fn a_refused_connection_is_an_outcome_again() {
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
            listener.local_addr().expect("its address")
        };
        let endpoint = Endpoint {
            host: closed.ip().to_string(),
            port: closed.port(),
            path: String::new(),
        };
        let mut http = http(endpoint, Vec::new());
        let answer = http.post(Signal::Traces, &body());
        assert!(answer.is_err(), "{answer:?}");
        assert_eq!(outcome(answer), Outcome::Again { after: None });
    }

    #[test]
    fn a_stop_ends_a_post_in_flight() {
        let collector = Collector::start();
        collector.hold();
        let mut http = http(collector.endpoint(), Vec::new());
        let stop = http.stop();
        let (ended, end) = mpsc::channel();
        let posting = thread::spawn(move || {
            let answer = http.post(Signal::Traces, &body());
            let _ = ended.send(());
            (answer, http)
        });
        assert!(
            collector.arrived(1, WITHIN),
            "the post reached the collector"
        );
        stop.stop();
        // The read of the answer gives up after IO: a post that ends within half of it ended by
        // the stop, which the collector that holds it never answers.
        assert!(
            end.recv_timeout(IO / 2).is_ok(),
            "the stop did not end the post before the bound of its read"
        );
        let (answer, mut http) = posting.join().expect("the post ends");
        let error = answer.expect_err("a stopped post has no answer");
        assert_eq!(
            error.kind(),
            io::ErrorKind::Interrupted,
            "the stop ended the post, not the timeout of its socket: {error}"
        );
        let later = http.post(Signal::Traces, &body());
        assert_eq!(
            later.map_err(|error| error.kind()).err(),
            Some(io::ErrorKind::Interrupted)
        );
        collector.release();
        assert!(
            !collector.arrived(2, Duration::ZERO),
            "a stopped transport posts nothing"
        );
        assert!(collector.taken().len() <= 1);
    }

    #[test]
    fn a_scripted_status_comes_back_as_its_outcome_and_a_held_post_is_answered_on_release() {
        let collector = Collector::start();
        collector.answer(&[503, 413, 404]);
        let mut http = http(collector.endpoint(), Vec::new());
        assert_eq!(
            outcome(http.post(Signal::Traces, &body())),
            Outcome::Again { after: None }
        );
        assert_eq!(
            outcome(http.post(Signal::Traces, &body())),
            Outcome::TooLarge
        );
        assert_eq!(
            outcome(http.post(Signal::Traces, &body())),
            Outcome::Refused { status: 404 }
        );
        assert!(collector.taken().is_empty(), "no post was taken yet");
        collector.hold();
        let posting = thread::spawn(move || http.post(Signal::Traces, &body()));
        assert!(collector.arrived(4, WITHIN));
        assert!(collector.taken().is_empty(), "a held post is not answered");
        collector.release();
        assert!(collector.took(1, WITHIN));
        let answer = posting.join().expect("the post ends");
        assert_eq!(outcome(answer), Outcome::Taken { refused: 0 });
    }

    #[test]
    fn the_collector_refuses_a_body_that_is_not_otlp_json_as_the_export_writes_it() {
        let collector = Collector::start();
        let mut http = http(collector.endpoint(), Vec::new());
        let good = String::from_utf8(body()).expect("a batch is text");
        let span_id = "\"spanId\":\"0102030405060708\"";
        assert!(good.contains(span_id));
        let start = "\"startTimeUnixNano\":\"1765000000000000000\"";
        assert!(good.contains(start));
        let bad = [
            good.replace(span_id, "\"spanId\":\"0102030405060708AB\""),
            good.replace(span_id, "\"spanId\":\"01020304050607GG\""),
            good.replace(span_id, "\"spanId\":\"0000000000000000\""),
            good.replace(start, "\"startTimeUnixNano\":1765000000000000000"),
            good.replace("\"kind\":1", "\"kind\":\"SPAN_KIND_INTERNAL\""),
            good.replace("\"traceId\"", "\"trace_id\""),
            good.replace(
                "{\"boolValue\":true}",
                "{\"boolValue\":true,\"intValue\":\"1\"}",
            ),
            good.replace("{\"intValue\":\"2048\"}", "{\"intValue\":2048}"),
            "not json".to_owned(),
        ];
        for (n, body) in bad.iter().enumerate() {
            assert_ne!(body, &good, "the fault {n} changes the batch");
            let answer = http.post(Signal::Traces, body.as_bytes());
            assert_eq!(
                outcome(answer),
                Outcome::Dropped { status: 400 },
                "the fault {n}"
            );
            assert_eq!(collector.faults().len(), n + 1, "the fault {n}");
        }
        let answer = http.post(Signal::Metrics, good.as_bytes());
        assert_eq!(
            outcome(answer),
            Outcome::Dropped { status: 400 },
            "traces posted as metrics"
        );
        assert!(collector.taken().is_empty());
        assert!(collector.spans().is_empty());
    }

    /// A server of one connection on the loopback address that reads nothing of what comes: it
    /// says on `accepted` that it took the connection, and holds it until `held` ends.
    fn deaf(accepted: mpsc::Sender<()>, held: mpsc::Receiver<()>) -> Endpoint {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address");
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                let _ = accepted.send(());
                let _ = held.recv();
                drop(stream);
            }
        });
        Endpoint {
            host: address.ip().to_string(),
            port: address.port(),
            path: String::new(),
        }
    }

    /// A collector that sends its answer a byte at a time never lets a read wait for `IO`. The
    /// deadline of the post, on the clock of Hive, ends it all the same, as a collector that
    /// cannot be reached, which the export says as `Behind`.
    #[test]
    fn a_post_ends_at_its_deadline_however_the_collector_trickles() {
        let clock = clock();
        let (began, begun) = mpsc::channel();
        let (more, asked) = mpsc::channel::<()>();
        let endpoint = one(move |stream| {
            if stream.write_all(b"H").is_err() || began.send(()).is_err() {
                return;
            }
            // One byte more of the head each time the test asks, until it asks no more.
            for byte in b"TTP/1.1 200 OK\r\n".iter().cycle() {
                if asked.recv().is_err() || stream.write_all(&[*byte]).is_err() {
                    return;
                }
            }
        });
        let mut http = Http::new(endpoint, Vec::new(), Arc::new(clock.clone()));
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let _ = ended.send(http.post(Signal::Traces, &body()));
        });
        begun
            .recv_timeout(WITHIN)
            .expect("the collector began its answer");
        past_the_deadline(&clock);
        let _ = more.send(());
        let answer = end
            .recv_timeout(IO / 2)
            .expect("the deadline ended the post before the bound of a read");
        drop(more);
        let error = answer
            .as_ref()
            .expect_err("a post past its deadline has no answer");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert_eq!(outcome(answer), Outcome::Again { after: None });
    }

    /// A collector that reads nothing of a post holds its write, where the post is longer than
    /// the buffers of the system. The deadline of the post ends it all the same.
    #[test]
    fn a_post_that_its_collector_does_not_read_ends_at_its_deadline() {
        let clock = clock();
        let (accepted, taken) = mpsc::channel();
        let (hold, held) = mpsc::channel::<()>();
        let mut http = Http::new(deaf(accepted, held), Vec::new(), Arc::new(clock.clone()));
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let _ = ended.send(http.post(Signal::Traces, &vec![b' '; LARGE]));
        });
        taken
            .recv_timeout(WITHIN)
            .expect("the server took the connection");
        past_the_deadline(&clock);
        let answer = end
            .recv_timeout(IO / 2)
            .expect("the deadline ended the post before the bound of a write");
        drop(hold);
        let error = answer
            .as_ref()
            .expect_err("a post past its deadline has no answer");
        assert_eq!(error.kind(), io::ErrorKind::TimedOut, "{error}");
        assert_eq!(outcome(answer), Outcome::Again { after: None });
    }

    /// A stop ends a post whose collector reads nothing of it: a write that waits on Linux and
    /// macOS, which the shut socket wakes, and on Windows, which takes the whole post at once, a
    /// read that waits in slices.
    #[test]
    fn a_stop_ends_a_post_that_its_collector_does_not_read() {
        let (accepted, taken) = mpsc::channel();
        let (hold, held) = mpsc::channel::<()>();
        let mut http = http(deaf(accepted, held), Vec::new());
        let stop = http.stop();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let _ = ended.send(http.post(Signal::Traces, &vec![b' '; LARGE]));
        });
        taken
            .recv_timeout(WITHIN)
            .expect("the server took the connection");
        stop.stop();
        let answer = end
            .recv_timeout(IO / 2)
            .expect("the stop ended the post before the bound of a write");
        drop(hold);
        let error = answer.expect_err("a stopped post has no answer");
        assert_eq!(
            error.kind(),
            io::ErrorKind::Interrupted,
            "the stop ended the post, not a bound: {error}"
        );
    }

    /// A stop ends a post to a host that no collector listens on well within a second and a half,
    /// whether it lands before the post connects, while it looks up the name or while it tries an
    /// address. On Windows a refused connection on the loopback address takes about two seconds,
    /// and `localhost` gives two addresses; on Linux and macOS the refusal comes at once. The stop
    /// comes as soon as the post begins, with no pause, so this test does not choose the step
    /// that it lands in: the unit test of the transport,
    /// `a_stop_while_an_address_is_tried_ends_the_post_and_tries_no_other`, holds a stop while
    /// an address is tried.
    #[test]
    fn a_stop_ends_a_post_that_connects_within_a_second_and_a_half() {
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
            listener.local_addr().expect("its address").port()
        };
        for host in ["127.0.0.1", "localhost"] {
            let mut http = http(
                Endpoint {
                    host: host.to_owned(),
                    port: closed,
                    path: String::new(),
                },
                Vec::new(),
            );
            let stop = http.stop();
            let (begun, begin) = mpsc::channel();
            let (ended, end) = mpsc::channel();
            // The batch is made before the post begins, so the post starts to connect at once.
            let batch = body();
            thread::spawn(move || {
                let _ = begun.send(());
                let _ = ended.send(http.post(Signal::Traces, &batch));
            });
            begin.recv_timeout(WITHIN).expect("the post begins");
            stop.stop();
            let answer = end
                .recv_timeout(Duration::from_millis(1500))
                .unwrap_or_else(|_| {
                    panic!("{host}: the post ended within a second and a half of the stop")
                });
            assert!(answer.is_err(), "{host}: no collector listens: {answer:?}");
        }
    }
}
