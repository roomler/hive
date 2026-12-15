//! The settings of the export: the file `export.toml` in the home of Hive.
//!
//! The export is off while the file is absent. The daemon reads the file at its start and gives
//! its bytes to [`read`]; a change takes effect at the next start of the daemon. A file that does
//! not read keeps the export off, and the daemon says why in its log and goes on.
//!
//! ```toml
//! endpoint = "http://127.0.0.1:4318"
//! sampling = 0.25
//! settle = 30
//! interval = 60
//!
//! [headers]
//! x-scope = "team-a"
//! ```
//!
//! - `endpoint` is the base of OTLP over HTTP: the export posts to `<endpoint>/v1/traces` and
//!   `<endpoint>/v1/metrics`. Only `http` is read in phase 1; a collector on the node carries the
//!   data on where a backend asks for TLS. The port is 4318, the port of OTLP over HTTP, where
//!   none is written. One dot at the end of the host is passed over, and a host that ends in a
//!   number is refused unless it is an IPv4 address of four decimal numbers, since a resolver
//!   reads `127.1` as 127.0.0.1. The daemon's own port on this node is refused, `localhost` and a
//!   name below it included, so the export never sends to the daemon itself.
//! - `off_node_in_clear = true` lets the endpoint name a host that is not this node: not
//!   `localhost`, a loopback address or the unspecified address. Without it such a host is
//!   refused, since `http` carries the names of runs, agents, projects and nodes to it in clear,
//!   and the headers with them. The export says at its start whether it sends to such a host.
//! - `headers` are sent with every request. A name is a token of HTTP, read in lower case; the
//!   names that the export writes itself (`host`, `content-length`, `content-type`, `connection`,
//!   `transfer-encoding` and `user-agent`) are refused, and so are `expect`, which asks for an
//!   interim answer that the export does not wait for, and a value with a line break. From
//!   phase 2 a value may be a handle of the vault, `authorization = { handle = "vault:otel/token" }`,
//!   which this build refuses with its reason. No value is ever written to a log or shown, and no
//!   error holds one.
//! - `sampling` is the share of runs whose traces are sent, from 0 to 1, by the id of the trace:
//!   a run is sent whole or not at all, and the metrics are never sampled. Every run is sent where
//!   it is not written.
//! - `settle` and `interval` are whole seconds from 1 to 3600, 30 and 60 where they are not
//!   written.
//! - `late` is how long the export waits for a fact that comes late before it goes on without
//!   it: the report of the lineage of a session that the person started by hand, before the first
//!   send of the run that Hive opened around it, and the start of a session, before its steps
//!   count in the metrics. Whole seconds from 1 to 3600, as `settle` and `interval` are. Where it
//!   is not written it is twice `settle`, cut to an hour where that would pass it.
//!
//! A byte order mark at the start is passed over, and lines ended by CRLF read as lines ended by
//! LF, as editors on Windows write them.

use core::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use hive_core::handle::Handle;
use hive_core::id::RunId;
use hive_core::time::Duration;
use serde::Deserialize;

use super::spans::trace_id;

/// The settings of a switched-on export.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// Where the collector is.
    pub endpoint: Endpoint,
    /// What is sent with every request, in the order of their names.
    pub headers: Vec<Header>,
    /// Which runs are sent.
    pub sampling: Sampling,
    /// How long no event of a run comes before its spans are sent.
    pub settle: Duration,
    /// How often the spans of a run that keeps changing are sent, and the metrics.
    pub interval: Duration,
    /// How long the export waits for a fact that comes late before it goes on without it.
    pub late: Duration,
}

impl Settings {
    /// Whether the names of runs, agents, projects and nodes go in clear to a host off the node:
    /// `http`, which phase 1 alone sends, to a host that is not this node, which [`read`] takes
    /// only where the file holds `off_node_in_clear = true`. The export says so when it starts.
    pub fn names_in_clear(&self) -> bool {
        !self.endpoint.is_this_node()
    }

    /// Whether headers go in clear to a host off the node: as [`Settings::names_in_clear`], with
    /// at least one header. The export says so when it starts.
    pub fn headers_in_clear(&self) -> bool {
        !self.headers.is_empty() && self.names_in_clear()
    }
}

/// The base of OTLP over HTTP. Only `http`, a host and a port, and a path that may be empty.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Endpoint {
    /// The host in lower case: a name, an IPv4 address, or an IPv6 address in brackets.
    pub host: String,
    /// The port: 4318, the port of OTLP over HTTP, where none is written.
    pub port: u16,
    /// The path before `/v1/traces`, with no slash at its end.
    pub path: String,
}

/// The port of OTLP over HTTP.
pub const OTLP_PORT: u16 = 4318;

impl Endpoint {
    /// Whether the host is this node: `localhost`, a loopback address, or the unspecified address,
    /// which reaches this node too. A name below `localhost` is not counted: a resolver that does
    /// not keep the rule of RFC 6761 for it asks its server of names, whose answer may be a host
    /// off the node.
    pub fn is_this_node(&self) -> bool {
        let host = self.host.trim_start_matches('[').trim_end_matches(']');
        if host == "localhost" {
            return true;
        }
        match host.parse::<IpAddr>() {
            Ok(IpAddr::V4(address)) => address.is_loopback() || address.is_unspecified(),
            Ok(IpAddr::V6(address)) => {
                address.is_loopback()
                    || address.is_unspecified()
                    || address
                        .to_ipv4_mapped()
                        .is_some_and(|mapped| mapped.is_loopback() || mapped.is_unspecified())
            }
            Err(_) => false,
        }
    }

    /// Whether the host may be this node, which the guard against sending into the daemon itself
    /// takes: this node, and besides a name below `localhost`, which a resolver that keeps the
    /// rule of RFC 6761 sends to the loopback address.
    pub fn may_be_this_node(&self) -> bool {
        self.is_this_node() || self.host.ends_with(".localhost")
    }
}

impl fmt::Display for Endpoint {
    /// The endpoint as a URL, `http://<host>:<port><path>`: the text by which the state of the
    /// export names the collector that it is for.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "http://{}:{}{}", self.host, self.port, self.path)
    }
}

/// A header sent with every request. Its value never shows: [`fmt::Debug`] leaves it out.
#[derive(Clone, PartialEq, Eq)]
pub struct Header {
    /// The name, in lower case.
    pub name: String,
    /// The value, or where it is kept.
    pub value: HeaderValue,
}

/// The value of a header.
#[derive(Clone, PartialEq, Eq)]
pub enum HeaderValue {
    /// The value as the file holds it.
    Plain(String),
    /// A handle of the vault, read from phase 2 on.
    Handle(Handle),
}

impl fmt::Debug for Header {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Header")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The share of runs that are sent, in millionths.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sampling(pub u32);

/// The share of every run, in millionths.
const WHOLE: u32 = 1_000_000;

/// The numbers that the 56 bits at the right of a trace id hold.
const RANDOMNESS: u128 = 1 << 56;

impl Sampling {
    /// Every run.
    pub const ALL: Self = Self(WHOLE);

    /// Whether the run is sent. As the sampler of OpenTelemetry by the ratio of trace ids does,
    /// the 56 bits at the right of the id of its trace, read as a number, are compared with a
    /// threshold below which runs are left out: the share of all such numbers that is not kept.
    /// The same run gives the same answer on every node, and with any other sampler that follows
    /// the rule, a run that a lower share keeps is kept by every higher one.
    pub fn keeps(self, run: RunId) -> bool {
        let id = trace_id(run).0;
        let mut right = [0_u8; 8];
        right[1..].copy_from_slice(&id[9..]);
        let randomness = u128::from(u64::from_be_bytes(right));
        let kept = RANDOMNESS * u128::from(self.0.min(WHOLE)) / u128::from(WHOLE);
        randomness >= RANDOMNESS - kept
    }
}

/// Why a file of settings does not read. None of them holds the value of a header.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum SettingsError {
    /// It is not TOML, or holds a key that this build does not know. The text says why, with no
    /// text of the file in it but the names of keys.
    NotToml(String),
    /// The endpoint is not an `http` URL with a host. The text says why, with no part of the URL
    /// in it.
    Endpoint(String),
    /// The endpoint is `https`, which phase 1 does not send to.
    Https,
    /// The endpoint is the daemon's own address, which would send the export back into the log.
    OwnAddress,
    /// The endpoint is a host off the node, to which `http` would carry the names of runs,
    /// agents, projects and nodes in clear, and the file does not hold `off_node_in_clear = true`.
    OffNode,
    /// A header name or value that HTTP does not allow, such as one with a line break, or a name
    /// that the export writes itself.
    Header {
        /// The name of the header.
        name: String,
    },
    /// A header is given by a handle, which this build does not read.
    HandleBeforeVault {
        /// The name of the header.
        name: String,
    },
    /// The sampling is not a number from 0 to 1.
    Sampling,
    /// `settle`, `interval` or `late` is not a whole number of seconds from 1 to 3600.
    Seconds(&'static str),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotToml(why) => write!(f, "export.toml does not read: {why}"),
            Self::Endpoint(why) => write!(f, "the endpoint of export.toml is not an http URL with a host: {why}"),
            Self::Https => f.write_str("the endpoint of export.toml is https, which this build does not send to: a collector on the node can carry the data on over TLS"),
            Self::OwnAddress => f.write_str("the endpoint of export.toml is the daemon's own address"),
            Self::OffNode => f.write_str("the endpoint of export.toml is a host off the node, to which http carries the names of runs, agents, projects and nodes in clear: off_node_in_clear = true in the file allows it, and a collector on the node can carry the data on over TLS"),
            Self::Header { name } => write!(f, "the header {name:?} of export.toml is not one that the export can send"),
            Self::HandleBeforeVault { name } => write!(f, "the header {name:?} of export.toml is given by a handle of the vault, which this build does not read"),
            Self::Sampling => f.write_str("the sampling of export.toml is not a number from 0 to 1"),
            Self::Seconds(key) => write!(f, "{key} in export.toml is not a whole number of seconds from 1 to 3600"),
        }
    }
}

impl std::error::Error for SettingsError {}

/// The settle of a file that does not name one, in seconds.
pub const SETTLE: u64 = 30;

/// The interval of a file that does not name one, in seconds.
pub const INTERVAL: u64 = 60;

/// The longest settle, interval and late, in seconds: an hour.
pub const LONGEST_SECONDS: u64 = 3600;

/// The headers that the export writes itself, which the file may not name.
pub const OWN_HEADERS: [&str; 6] = [
    "host",
    "content-length",
    "content-type",
    "connection",
    "transfer-encoding",
    "user-agent",
];

/// The header that asks the collector for an interim answer before the body, which the file may
/// not name either: the export sends its body at once and asks for none.
pub const EXPECT: &str = "expect";

/// The file as TOML gives it, before its values are checked. Every value is taken as TOML gives
/// it, so that a value of the wrong type is refused by the checks below, whose errors hold no
/// value, and not by the reader of TOML, whose errors may.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    endpoint: Option<toml::Value>,
    off_node_in_clear: Option<toml::Value>,
    headers: Option<toml::Value>,
    sampling: Option<toml::Value>,
    settle: Option<toml::Value>,
    interval: Option<toml::Value>,
    late: Option<toml::Value>,
}

/// Reads the bytes of `export.toml`. `own_port` is the port on which the daemon serves, which the
/// endpoint may not name on this node.
pub fn read(bytes: &[u8], own_port: Option<u16>) -> Result<Settings, SettingsError> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = core::str::from_utf8(bytes)
        .map_err(|_| SettingsError::NotToml("it is not UTF-8".to_owned()))?;
    let file: File = toml::from_str(text).map_err(|error| not_toml(text, &error))?;
    let endpoint = match &file.endpoint {
        Some(toml::Value::String(url)) => endpoint(url)?,
        Some(_) => return Err(SettingsError::Endpoint("it is not a text".to_owned())),
        None => return Err(SettingsError::Endpoint("the file names none".to_owned())),
    };
    if own_port == Some(endpoint.port) && endpoint.may_be_this_node() {
        return Err(SettingsError::OwnAddress);
    }
    let off_node_in_clear = match &file.off_node_in_clear {
        Some(toml::Value::Boolean(allowed)) => *allowed,
        Some(_) => {
            return Err(SettingsError::NotToml(
                "off_node_in_clear is not true or false".to_owned(),
            ));
        }
        None => false,
    };
    if !endpoint.is_this_node() && !off_node_in_clear {
        return Err(SettingsError::OffNode);
    }
    let headers = match &file.headers {
        Some(toml::Value::Table(table)) => headers(table)?,
        Some(_) => return Err(SettingsError::NotToml("headers is not a table".to_owned())),
        None => Vec::new(),
    };
    let settle = seconds(file.settle.as_ref(), "settle", SETTLE)?;
    // Twice the settle, cut to the bound that a written `late` keeps.
    let twice = (settle.as_millis() / 1000 * 2).min(LONGEST_SECONDS);
    Ok(Settings {
        endpoint,
        headers,
        sampling: sampling(file.sampling.as_ref())?,
        settle,
        interval: seconds(file.interval.as_ref(), "interval", INTERVAL)?,
        late: seconds(file.late.as_ref(), "late", twice)?,
    })
}

/// Why the reader of TOML refused the text, with the line, and with no text of the file but the
/// names of keys: the reason up to the first quote or colon, where the reader may go on to quote
/// a value.
fn not_toml(text: &str, error: &toml::de::Error) -> SettingsError {
    let message = error.message().trim();
    let named = ["unknown field", "missing field", "duplicate key"]
        .iter()
        .any(|start| message.starts_with(start));
    let reason = if named {
        message
            .split(['"', '\'', '\n'])
            .next()
            .unwrap_or_default()
            .trim_end_matches([',', ' '])
    } else {
        message
            .split(['"', '\'', '`', ':', '\n'])
            .next()
            .unwrap_or_default()
            .trim_end_matches([',', ' '])
    };
    // A reason cut before what the reader expected ends in the word alone, which says nothing.
    let reason = reason
        .strip_suffix("expected")
        .unwrap_or(reason)
        .trim_end_matches([',', ' ']);
    let reason = if reason.is_empty() {
        "not TOML"
    } else {
        reason
    };
    match error.span() {
        Some(span) => {
            let line = text
                .get(..span.start)
                .map_or(0, |before| before.matches('\n').count())
                + 1;
            SettingsError::NotToml(format!("{reason}, at line {line}"))
        }
        None => SettingsError::NotToml(reason.to_owned()),
    }
}

/// Reads the endpoint: `http://`, a host, a port or none, and a path or none, with no user, no
/// query and no fragment.
fn endpoint(url: &str) -> Result<Endpoint, SettingsError> {
    let refused = |why: &str| SettingsError::Endpoint(why.to_owned());
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| refused("it names no scheme"))?;
    if scheme.eq_ignore_ascii_case("https") {
        return Err(SettingsError::Https);
    }
    if !scheme.eq_ignore_ascii_case("http") {
        return Err(refused("its scheme is not http"));
    }
    if rest.contains(['?', '#']) {
        return Err(refused("it has a query or a fragment"));
    }
    let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    if authority.contains('@') {
        return Err(refused("it names a user, which the export does not send"));
    }
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (address, after) = bracketed
            .split_once(']')
            .ok_or_else(|| refused("its IPv6 address has no closing bracket"))?;
        address
            .parse::<Ipv6Addr>()
            .map_err(|_| refused("its IPv6 address does not read"))?;
        let port = match after {
            "" => None,
            _ => Some(
                after
                    .strip_prefix(':')
                    .ok_or_else(|| refused("text follows its IPv6 address"))?,
            ),
        };
        (format!("[{}]", address.to_ascii_lowercase()), port)
    } else {
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };
        let name = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_');
        if host.is_empty() || !host.bytes().all(name) {
            return Err(refused("its host is not a name or an address"));
        }
        // The root of the names, as in `localhost.`, names the same host as the name without it.
        let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
        if host.split('.').any(str::is_empty) {
            return Err(refused("its host has a label that is empty"));
        }
        // The URL standard reads a host whose last label is a number, in decimal or in hex, as an
        // IPv4 address, and so does the resolver of many systems: `127.1`, `2130706433` and
        // `0x7f000001` all reach 127.0.0.1. Only the four decimal numbers of the dotted form are
        // read, so that the host is the address that it says.
        let last = host.rsplit('.').next().unwrap_or_default();
        let numeric = last.bytes().all(|byte| byte.is_ascii_digit()) || last.starts_with("0x");
        if numeric && host.parse::<Ipv4Addr>().is_err() {
            return Err(refused(
                "its host ends in a number and is not an IPv4 address of four decimal numbers",
            ));
        }
        (host, port)
    };
    let port = match port {
        None => OTLP_PORT,
        Some(digits) => {
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(refused("its port is not a number"));
            }
            match digits.parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => return Err(refused("its port is not from 1 to 65535")),
            }
        }
    };
    if !path.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(refused(
            "its path holds a space, a control or a letter outside ASCII",
        ));
    }
    Ok(Endpoint {
        host,
        port,
        path: path.trim_end_matches('/').to_owned(),
    })
}

/// Reads the headers, in the order of their names in lower case.
fn headers(table: &toml::Table) -> Result<Vec<Header>, SettingsError> {
    let mut headers: Vec<Header> = Vec::with_capacity(table.len());
    for (written, value) in table {
        let name = written.to_ascii_lowercase();
        let refused = || SettingsError::Header { name: name.clone() };
        let token = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte);
        if name.is_empty()
            || !name.bytes().all(token)
            || OWN_HEADERS.contains(&name.as_str())
            || name == EXPECT
        {
            return Err(refused());
        }
        let value = match value {
            toml::Value::String(text) => {
                let allowed = |c: char| c == '\t' || !c.is_control();
                if !text.chars().all(allowed) {
                    return Err(refused());
                }
                HeaderValue::Plain(text.clone())
            }
            toml::Value::Table(inner) => match inner.get("handle") {
                Some(toml::Value::String(handle)) if inner.len() == 1 => {
                    Handle::try_from(handle.clone()).map_err(|_| refused())?;
                    return Err(SettingsError::HandleBeforeVault { name });
                }
                _ => return Err(refused()),
            },
            _ => return Err(refused()),
        };
        if headers.iter().any(|header| header.name == name) {
            return Err(refused());
        }
        headers.push(Header { name, value });
    }
    headers.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(headers)
}

/// Reads the sampling: a number from 0 to 1, in millionths.
fn sampling(value: Option<&toml::Value>) -> Result<Sampling, SettingsError> {
    let share = match value {
        None => return Ok(Sampling::ALL),
        Some(toml::Value::Float(share)) => *share,
        Some(toml::Value::Integer(0)) => 0.0,
        Some(toml::Value::Integer(1)) => 1.0,
        Some(_) => return Err(SettingsError::Sampling),
    };
    if !(0.0..=1.0).contains(&share) {
        return Err(SettingsError::Sampling);
    }
    let millionths = (share * f64::from(WHOLE)).round();
    // The share lies in 0 to 1, so the millionths lie in 0 to a million.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a number from 0 to a million"
    )]
    let millionths = millionths as u32;
    Ok(Sampling(millionths.min(WHOLE)))
}

/// Reads `settle`, `interval` or `late`: whole seconds from 1 to 3600.
fn seconds(
    value: Option<&toml::Value>,
    key: &'static str,
    unwritten: u64,
) -> Result<Duration, SettingsError> {
    let seconds = match value {
        None => unwritten,
        Some(toml::Value::Integer(seconds)) => u64::try_from(*seconds)
            .ok()
            .filter(|seconds| (1..=LONGEST_SECONDS).contains(seconds))
            .ok_or(SettingsError::Seconds(key))?,
        Some(_) => return Err(SettingsError::Seconds(key)),
    };
    Duration::from_millis(seconds * 1000).map_err(|_| SettingsError::Seconds(key))
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use proptest::prelude::*;

    use super::*;

    /// The example of the module doc, as the doc holds it.
    fn example() -> String {
        let source = include_str!("settings.rs");
        let lines: Vec<&str> = source
            .lines()
            .map_while(|line| line.strip_prefix("//!"))
            .map(|line| line.strip_prefix(' ').unwrap_or(line))
            .skip_while(|line| *line != "```toml")
            .skip(1)
            .take_while(|line| *line != "```")
            .collect();
        assert!(!lines.is_empty(), "the module doc holds an example");
        lines.join("\n") + "\n"
    }

    fn seconds(seconds: u64) -> Duration {
        Duration::from_millis(seconds * 1000).expect("a short duration")
    }

    /// A text as a basic string of TOML: in quotes, with a quote, a backslash and every control
    /// escaped.
    fn quoted(text: &str) -> String {
        let mut quoted = String::from("\"");
        for c in text.chars() {
            match c {
                '"' => quoted.push_str("\\\""),
                '\\' => quoted.push_str("\\\\"),
                c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", u32::from(c))),
                c => quoted.push(c),
            }
        }
        quoted.push('"');
        quoted
    }

    fn file(text: &str) -> Result<Settings, SettingsError> {
        read(text.as_bytes(), Some(7070))
    }

    fn run(right: [u8; 7]) -> RunId {
        let mut random = [0x5a; RANDOM_BYTES];
        random[3..].copy_from_slice(&right);
        RunId::new(
            Timestamp::from_unix_millis(1_765_000_000_000).expect("a time"),
            random,
        )
    }

    /// The page of observability, by its path from the folder of this crate, so that the scope of
    /// CI counts it as a page that this crate reads (`tools/ci/scope.mjs`).
    const PAGE: &str = "../../docs/concepts/observability.md";

    /// The heading of the section of the page that shows `export.toml`.
    const SWITCHING_ON: &str = "### Switching it on";

    /// The example of `export.toml` on the page of observability: the text of the first fence of
    /// the section that shows the file.
    fn example_of_the_page() -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PAGE);
        let page = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .replace("\r\n", "\n");
        let lines: Vec<&str> = page
            .lines()
            .skip_while(|line| *line != SWITCHING_ON)
            .skip_while(|line| !line.starts_with("```"))
            .skip(1)
            .take_while(|line| !line.starts_with("```"))
            .collect();
        assert!(
            !lines.is_empty(),
            "docs/concepts/observability.md shows export.toml in a fence under {SWITCHING_ON:?}"
        );
        lines.join("\n") + "\n"
    }

    #[test]
    fn the_example_of_export_toml_on_the_page_of_observability_reads_as_the_module_doc() {
        let page = file(&example_of_the_page()).unwrap_or_else(|error| {
            panic!(
                "the example of export.toml in docs/concepts/observability.md does not read: {error}. Next: write the page's example as the module doc of crates/hive-api/src/export/settings.rs writes it"
            )
        });
        let doc = file(&example()).expect("the example of the module doc reads");
        assert_eq!(
            page, doc,
            "the page of observability shows the example of the module doc of settings.rs"
        );
    }

    #[test]
    fn the_example_of_the_module_doc_reads() {
        let settings = file(&example()).expect("the example reads");
        assert_eq!(
            settings.endpoint,
            Endpoint {
                host: "127.0.0.1".to_owned(),
                port: 4318,
                path: String::new(),
            }
        );
        assert_eq!(settings.endpoint.to_string(), "http://127.0.0.1:4318");
        assert_eq!(
            settings.headers,
            [Header {
                name: "x-scope".to_owned(),
                value: HeaderValue::Plain("team-a".to_owned()),
            }]
        );
        assert_eq!(settings.sampling, Sampling(250_000));
        assert_eq!(settings.settle, seconds(30));
        assert_eq!(settings.interval, seconds(60));
        assert!(
            !settings.headers_in_clear(),
            "the collector is on this node"
        );
    }

    #[test]
    fn what_a_file_does_not_name_takes_its_default() {
        let settings =
            file("endpoint = \"http://Collector.Example/otlp/\"\noff_node_in_clear = true\n")
                .expect("a file");
        assert_eq!(
            settings.endpoint,
            Endpoint {
                host: "collector.example".to_owned(),
                port: OTLP_PORT,
                path: "/otlp".to_owned(),
            }
        );
        assert_eq!(
            settings.endpoint.to_string(),
            "http://collector.example:4318/otlp"
        );
        assert!(settings.headers.is_empty());
        assert_eq!(settings.sampling, Sampling::ALL);
        assert_eq!(settings.settle, seconds(SETTLE));
        assert_eq!(settings.interval, seconds(INTERVAL));
        assert!(!settings.headers_in_clear(), "no header goes in clear");
        assert!(settings.names_in_clear(), "the names go in clear");

        let settings =
            file("endpoint = \"http://[::1]:9000\"\n[headers]\nX-Scope = \"a\"\n").expect("a file");
        assert_eq!(settings.endpoint.host, "[::1]");
        assert_eq!(settings.endpoint.port, 9000);
        assert_eq!(
            settings.headers[0].name, "x-scope",
            "a name is read in lower case"
        );
        assert!(!settings.headers_in_clear());
        assert!(!settings.names_in_clear());

        let settings = file(
            "endpoint = \"http://collector.example\"\noff_node_in_clear = true\nheaders = { x-scope = \"a\" }\n",
        )
        .expect("a file");
        assert!(
            settings.headers_in_clear(),
            "a header to a host off the node goes in clear"
        );
    }

    /// `http` carries the names of runs, agents, projects and nodes in clear: a host that is not
    /// this node is refused, unless the file says that they may go to it in clear.
    #[test]
    fn a_host_off_the_node_is_refused_unless_the_file_lets_the_data_go_in_clear() {
        for host in [
            "collector.example",
            "192.0.2.10",
            "[2001:db8::10]",
            "a.localhost",
            "localhost.example",
        ] {
            let text = format!("endpoint = \"http://{host}:4318\"\n");
            let error = file(&text).expect_err(host);
            assert_eq!(error, SettingsError::OffNode, "{host}");
            assert!(
                !error.to_string().contains(host),
                "no part of the URL shows: {error}"
            );
            assert!(error.to_string().contains("off_node_in_clear"), "{error}");
            assert_eq!(
                file(&format!("{text}off_node_in_clear = false\n")),
                Err(SettingsError::OffNode),
                "{host}"
            );
            let allowed = file(&format!("{text}off_node_in_clear = true\n"))
                .unwrap_or_else(|error| panic!("{host}: {error}"));
            assert!(allowed.names_in_clear(), "{host}");
            assert!(!allowed.headers_in_clear(), "{host} with no header");
        }
        for host in ["127.0.0.1", "localhost", "[::1]", "0.0.0.0"] {
            let text = format!("endpoint = \"http://{host}:4318\"\n");
            for allowed in ["", "off_node_in_clear = true\n"] {
                let settings = file(&format!("{text}{allowed}"))
                    .unwrap_or_else(|error| panic!("{host}: {error}"));
                assert!(!settings.names_in_clear(), "{host}");
            }
        }
        assert_eq!(
            file("endpoint = \"http://127.0.0.1:4318\"\noff_node_in_clear = \"yes\"\n"),
            Err(SettingsError::NotToml(
                "off_node_in_clear is not true or false".to_owned()
            ))
        );
    }

    /// The URL standard, and the resolver of many systems, read a host whose last label is a
    /// number as an IPv4 address, so `127.1` and `2130706433` reach 127.0.0.1. The endpoint takes
    /// no such host but the dotted form of four decimal numbers, and passes over one dot at the
    /// end of a name, so the guards read the host that the system reaches.
    #[test]
    fn a_host_is_read_as_the_system_reaches_it() {
        for host in [
            "127.1",
            "2130706433",
            "0x7f000001",
            "0X7F000001",
            "0x7f.1",
            "127.0.0.01",
            "0177.0.0.1",
            "256.0.0.1",
            "1.2.3.4.5",
            "collector.123",
            "collector.0x1",
            "127.1.",
            "localhost..",
            "a..localhost",
            ".localhost",
            ".",
        ] {
            let text = format!("endpoint = \"http://{host}:4318\"\noff_node_in_clear = true\n");
            let error = file(&text).expect_err(host);
            assert!(
                matches!(error, SettingsError::Endpoint(_)),
                "{host}: {error:?}"
            );
            assert!(
                host.len() < 3 || !error.to_string().contains(host),
                "no part of the URL shows: {error}"
            );
        }
        for (written, host) in [
            ("localhost.", "localhost"),
            ("LOCALHOST.", "localhost"),
            ("127.0.0.1.", "127.0.0.1"),
            ("collector.example.", "collector.example"),
            ("10.1.2.3", "10.1.2.3"),
            ("1st-collector.example", "1st-collector.example"),
        ] {
            let text = format!("endpoint = \"http://{written}:4318\"\noff_node_in_clear = true\n");
            let settings = file(&text).unwrap_or_else(|error| panic!("{written}: {error}"));
            assert_eq!(settings.endpoint.host, host, "{written}");
        }
    }

    #[test]
    fn an_unknown_key_is_refused_with_its_name() {
        let error = file("endpoint = \"http://127.0.0.1:4318\"\nsampling_rate = 0.5\n")
            .expect_err("an unknown key");
        let SettingsError::NotToml(why) = &error else {
            panic!("{error:?}");
        };
        assert!(why.contains("sampling_rate"), "{why}");
        assert!(why.contains("line 2"), "{why}");
        assert!(error.to_string().contains("sampling_rate"));
    }

    #[test]
    fn https_is_refused_with_its_reason() {
        let error = file("endpoint = \"https://collector.example:4318\"\n").expect_err("https");
        assert_eq!(error, SettingsError::Https);
        assert!(error.to_string().contains("https"), "{error}");
        assert!(error.to_string().contains("TLS"), "{error}");
        assert_eq!(
            file("endpoint = \"HTTPS://collector.example\"\n"),
            Err(SettingsError::Https)
        );
    }

    #[test]
    fn an_endpoint_that_is_not_an_http_url_with_a_host_is_refused() {
        for url in [
            "collector.example:4318",
            "ftp://collector.example",
            "http://",
            "http:///v1",
            "http://collector.example:0",
            "http://collector.example:65536",
            "http://collector.example:",
            "http://collector.example:43a8",
            "http://user:secret@collector.example",
            "http://collector.example/otlp?tenant=a",
            "http://collector.example/#top",
            "http://collector example",
            "http://collector.example/a path",
            "http://[::1",
            "http://[not-an-address]",
            "http://[::1]x",
        ] {
            let error = file(&format!("endpoint = \"{url}\"\n")).expect_err(url);
            assert!(
                matches!(error, SettingsError::Endpoint(_)),
                "{url}: {error:?}"
            );
            assert!(
                !error.to_string().contains("secret"),
                "no part of the URL shows: {error}"
            );
        }
        assert!(matches!(
            file("endpoint = 4318\n"),
            Err(SettingsError::Endpoint(_))
        ));
        assert!(matches!(
            file("sampling = 1\n"),
            Err(SettingsError::Endpoint(_))
        ));
    }

    #[test]
    fn the_daemons_own_port_on_loopback_is_refused() {
        for host in [
            "127.0.0.1",
            "127.1.2.3",
            "localhost",
            "LocalHost",
            "[::1]",
            "0.0.0.0",
            "[::]",
            "[::ffff:127.0.0.1]",
            "localhost.",
            "LOCALHOST.",
            "127.0.0.1.",
        ] {
            let text = format!("endpoint = \"http://{host}:7070\"\n");
            assert_eq!(file(&text), Err(SettingsError::OwnAddress), "{host}");
            assert!(
                file(&text.replace("7070", "7071")).is_ok(),
                "another port of {host}"
            );
            assert!(
                read(text.as_bytes(), None).is_ok(),
                "{host} where the daemon serves no port"
            );
        }
        // A name below `localhost` may reach the loopback address, so the daemon's port on it is
        // refused, even where the file lets the data go off the node.
        for host in ["otel.localhost", "a.b.localhost", "otel.localhost."] {
            let text = format!("endpoint = \"http://{host}:7070\"\noff_node_in_clear = true\n");
            assert_eq!(file(&text), Err(SettingsError::OwnAddress), "{host}");
            assert!(
                file(&text.replace("7070", "7071")).is_ok(),
                "another port of {host}"
            );
        }
        assert!(
            file("endpoint = \"http://collector.example:7070\"\noff_node_in_clear = true\n")
                .is_ok(),
            "the port on another host"
        );
    }

    #[test]
    fn a_header_by_handle_is_refused_until_the_vault() {
        let text = "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = { handle = \"vault:otel/token\" }\n";
        let error = file(text).expect_err("a handle");
        assert_eq!(
            error,
            SettingsError::HandleBeforeVault {
                name: "authorization".to_owned()
            }
        );
        assert!(error.to_string().contains("vault"), "{error}");
        let not_a_handle = text.replace("vault:otel/token", "otel-token");
        assert_eq!(
            file(&not_a_handle),
            Err(SettingsError::Header {
                name: "authorization".to_owned()
            })
        );
    }

    #[test]
    fn a_header_with_a_line_break_is_refused() {
        for value in [
            r#""a\r\nx-injected: b""#,
            r#""a\nb""#,
            r#""a\rb""#,
            r#""a\u0000b""#,
        ] {
            let text =
                format!("endpoint = \"http://127.0.0.1:4318\"\n[headers]\nx-scope = {value}\n");
            assert_eq!(
                file(&text),
                Err(SettingsError::Header {
                    name: "x-scope".to_owned()
                }),
                "{value}"
            );
        }
        let tab = "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nx-scope = \"a\\tb\"\n";
        assert!(file(tab).is_ok(), "a tab is a character of a value");
    }

    #[test]
    fn a_header_that_http_does_not_allow_or_the_export_writes_is_refused() {
        for (name, written) in [
            ("host", "host"),
            ("content-length", "Content-Length"),
            ("content-type", "content-type"),
            ("connection", "connection"),
            ("transfer-encoding", "transfer-encoding"),
            ("user-agent", "User-Agent"),
            ("expect", "Expect"),
            ("x scope", "\"x scope\""),
            ("x:scope", "\"x:scope\""),
            ("", "\"\""),
        ] {
            let text =
                format!("endpoint = \"http://127.0.0.1:4318\"\n[headers]\n{written} = \"a\"\n");
            assert_eq!(
                file(&text),
                Err(SettingsError::Header {
                    name: name.to_owned()
                }),
                "{written}"
            );
        }
        let twice =
            "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nx-scope = \"a\"\nX-Scope = \"b\"\n";
        assert_eq!(
            file(twice),
            Err(SettingsError::Header {
                name: "x-scope".to_owned()
            }),
            "a name twice in another case"
        );
        let number = "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nx-scope = 5\n";
        assert!(matches!(file(number), Err(SettingsError::Header { .. })));
        let list = "endpoint = \"http://127.0.0.1:4318\"\nheaders = [\"a\"]\n";
        assert!(matches!(file(list), Err(SettingsError::NotToml(_))));
    }

    #[test]
    fn a_file_that_is_not_toml_says_why_and_on_which_line() {
        for (text, line) in [
            ("endpoint = \"http://127.0.0.1:4318\"\nsettle =\n", 2),
            (
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nx-scope = \"a\" b\n",
                3,
            ),
            (
                "endpoint = \"http://127.0.0.1:4318\"\nendpoint = \"http://127.0.0.1:4319\"\n",
                2,
            ),
        ] {
            let error = file(text).expect_err(text);
            let SettingsError::NotToml(why) = &error else {
                panic!("{error:?}");
            };
            assert!(why.ends_with(&format!(", at line {line}")), "{why}");
            assert!(!why.contains("expected,"), "{why}");
            assert!(why.len() > ", at line 2".len(), "a reason: {why}");
        }
    }

    #[test]
    fn a_header_value_never_shows_in_debug_or_in_an_error() {
        const PLANTED: &str = "planted-value-4f1c";
        let good = format!(
            "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = \"{PLANTED}\"\n"
        );
        let settings = file(&good).expect("a file");
        assert!(!format!("{settings:?}").contains(PLANTED));
        assert!(!format!("{:?}", settings.headers).contains(PLANTED));
        let bad = [
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = \"{PLANTED}\r\n\"\n"
            ),
            format!("endpoint = \"http://127.0.0.1:4318\"\n[headers]\nhost = \"{PLANTED}\"\n"),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = {{ token = \"{PLANTED}\" }}\n"
            ),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = {{ handle = \"{PLANTED}\" }}\n"
            ),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = [\"{PLANTED}\"]\n"
            ),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = \"{PLANTED}\" trailing\n"
            ),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = \"{PLANTED}\nx = 1\n"
            ),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = '{PLANTED}' = 2\n"
            ),
            format!("endpoint = \"http://127.0.0.1:4318\"\nheaders = \"{PLANTED}\"\n"),
            format!("endpoint = \"http://127.0.0.1:4318\"\ntoken = \"{PLANTED}\"\n"),
            format!("endpoint = \"http://127.0.0.1:4318\"\nsettle = \"{PLANTED}\"\n"),
            format!("endpoint = \"http://127.0.0.1:4318\"\nsampling = \"{PLANTED}\"\n"),
            format!("endpoint = \"http://{PLANTED}@127.0.0.1:4318\"\n"),
            format!("endpoint = \"{PLANTED}\"\n"),
            format!(
                "endpoint = \"http://127.0.0.1:4318\"\n[headers]\nauthorization = \"{PLANTED}\"\nauthorization = \"{PLANTED}\"\n"
            ),
        ];
        for text in bad {
            let error = file(&text).expect_err(&text);
            assert!(!error.to_string().contains(PLANTED), "{error}");
            assert!(!format!("{error:?}").contains(PLANTED), "{error:?}");
        }
    }

    #[test]
    fn sampling_outside_zero_to_one_is_refused() {
        for share in ["-0.1", "1.5", "2", "-1", "nan", "inf", "\"half\"", "true"] {
            let text = format!("endpoint = \"http://127.0.0.1:4318\"\nsampling = {share}\n");
            assert_eq!(file(&text), Err(SettingsError::Sampling), "{share}");
        }
        for (share, millionths) in [
            ("0", 0),
            ("1", 1_000_000),
            ("0.0", 0),
            ("1.0", 1_000_000),
            ("0.5", 500_000),
            ("0.0000004", 0),
            ("0.000001", 1),
            ("0.25", 250_000),
        ] {
            let text = format!("endpoint = \"http://127.0.0.1:4318\"\nsampling = {share}\n");
            assert_eq!(
                file(&text).map(|settings| settings.sampling),
                Ok(Sampling(millionths)),
                "{share}"
            );
        }
    }

    #[test]
    fn settle_interval_and_late_are_whole_seconds_from_one_to_an_hour() {
        for (key, value) in [
            ("settle", "0"),
            ("settle", "3601"),
            ("settle", "-5"),
            ("settle", "1.5"),
            ("interval", "0"),
            ("interval", "\"60\""),
        ] {
            let text = format!("endpoint = \"http://127.0.0.1:4318\"\n{key} = {value}\n");
            let expected = if key == "settle" {
                "settle"
            } else {
                "interval"
            };
            assert_eq!(
                file(&text),
                Err(SettingsError::Seconds(expected)),
                "{key} = {value}"
            );
        }
        let text = "endpoint = \"http://127.0.0.1:4318\"\nsettle = 1\ninterval = 3600\n";
        assert_eq!(
            file(text).expect("a file").late,
            seconds(2),
            "late is twice the settle where it is not written"
        );
        let late = file("endpoint = \"http://127.0.0.1:4318\"\nlate = 3600\n").expect("a file");
        assert_eq!((late.settle, late.late), (seconds(SETTLE), seconds(3600)));
        for bad in [
            "0",
            "3601",
            "98765",
            "-17",
            "\"60\"",
            "\"marker-of-the-file\"",
        ] {
            let refused = file(&format!(
                "endpoint = \"http://127.0.0.1:4318\"\nlate = {bad}\n"
            ));
            assert_eq!(refused, Err(SettingsError::Seconds("late")), "late = {bad}");
        }
        for bad in ["98765", "-17", "\"marker-of-the-file\""] {
            let said = file(&format!(
                "endpoint = \"http://127.0.0.1:4318\"\nlate = {bad}\n"
            ))
            .expect_err("refused")
            .to_string();
            assert!(
                !said.contains(bad.trim_matches('"')),
                "the message holds no value of the file: {said}"
            );
        }
        // Where it is not written, `late` is twice the settle, cut to an hour where that would
        // pass it.
        for (settle, late) in [(1000, 2000), (1800, 3600), (1801, 3600), (3600, 3600)] {
            let text = format!("endpoint = \"http://127.0.0.1:4318\"\nsettle = {settle}\n");
            assert_eq!(
                file(&text).expect("a file").late,
                seconds(late),
                "settle = {settle}"
            );
        }
        let settings = file(text).expect("a file");
        assert_eq!(
            (settings.settle, settings.interval),
            (seconds(1), seconds(3600))
        );
    }

    #[test]
    fn a_byte_order_mark_and_crlf_read_the_same() {
        let example = example();
        let windows = format!("\u{feff}{}", example.replace('\n', "\r\n"));
        assert!(windows.as_bytes().starts_with(b"\xef\xbb\xbf"));
        assert!(windows.contains("\r\n"));
        assert_eq!(file(&windows), file(&example));
        assert!(file(&windows).is_ok());
        let bom = format!("\u{feff}{example}");
        assert_eq!(file(&bom), file(&example));
        assert_eq!(
            read(b"endpoint = \"http://127.0.0.1:4318\"\n\xff\n", None),
            Err(SettingsError::NotToml("it is not UTF-8".to_owned()))
        );
    }

    #[test]
    fn sampling_by_the_ratio_follows_the_rightmost_56_bits() {
        let half = Sampling(500_000);
        // The threshold of a half is 2^55: the runs whose 56 bits at the right reach it are kept.
        assert!(half.keeps(run([0x80, 0, 0, 0, 0, 0, 0])));
        assert!(half.keeps(run([0xff; 7])));
        assert!(!half.keeps(run([0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])));
        assert!(!half.keeps(run([0; 7])));
        // The bits to the left of the 56 do not count.
        let mut left = [0xff; RANDOM_BYTES];
        left[3..].copy_from_slice(&[0x7f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        let other = RunId::new(Timestamp::from_unix_millis(1).expect("a time"), left);
        assert!(!half.keeps(other));
        let quarter = Sampling(250_000);
        assert!(quarter.keeps(run([0xc0, 0, 0, 0, 0, 0, 0])));
        assert!(!quarter.keeps(run([0xbf, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])));
        assert!(Sampling::ALL.keeps(run([0; 7])), "every run");
        assert!(
            Sampling(2_000_000).keeps(run([0; 7])),
            "more than every run is every run"
        );
        assert!(!Sampling(0).keeps(run([0xff; 7])), "no run");
        for right in [[0; 7], [0x40; 7], [0x80; 7], [0xff; 7]] {
            if quarter.keeps(run(right)) {
                assert!(
                    half.keeps(run(right)),
                    "a run that a lower share keeps, a higher one keeps"
                );
            }
        }
    }

    proptest! {
        #![proptest_config(hive_core::strategy::config())]

        /// The daemon keeps the export off where the file does not read, and goes on: so a file
        /// of any bytes reads or is refused, and never stops the reader. Besides bytes of any
        /// kind, the files are TOML that reads, with values of any text and number, so that each
        /// check of a value is reached.
        #[test]
        fn a_file_of_any_bytes_reads_or_is_refused_and_never_panics(
            bytes in prop::collection::vec(any::<u8>(), 0..256),
            scheme in prop::sample::select(vec!["http://", "HTTP://", "https://", "", "ftp://"]),
            url in "[a-zA-Z0-9:/\\[\\]@?#.%_ -]{0,40}",
            name in "[A-Za-z0-9:!#_ -]{0,12}",
            value in any::<String>(),
            handle in prop::option::of("vault:[a-z/-]{0,12}"),
            (key, number) in (
                prop::sample::select(vec!["sampling", "settle", "interval"]),
                prop_oneof![
                    any::<i64>().prop_map(|number| number.to_string()),
                    any::<f64>().prop_map(|number| format!("{number:?}")),
                    any::<String>().prop_map(|text| quoted(&text)),
                ],
            ),
        ) {
            let _ = read(&bytes, Some(7070));
            let value = handle.map_or_else(|| quoted(&value), |handle| format!("{{ handle = {} }}", quoted(&handle)));
            let file = format!(
                "endpoint = {}\n{key} = {number}\n[headers]\n{} = {value}\n",
                quoted(&format!("{scheme}{url}")),
                quoted(&name),
            );
            let _ = read(file.as_bytes(), Some(7070));
            let _ = read(file.as_bytes(), None);
        }

        #[test]
        fn sampling_keeps_the_same_runs_on_every_node_and_about_its_share(
            share in 0_u32..=100,
            randoms in prop::collection::vec(any::<[u8; RANDOM_BYTES]>(), 2048),
        ) {
            let text = format!("endpoint = \"http://127.0.0.1:4318\"\nsampling = {}\n", f64::from(share) / 100.0);
            let windows = format!("\u{feff}{}", text.replace('\n', "\r\n"));
            let here = file(&text).expect("a file").sampling;
            let there = file(&windows).expect("a file").sampling;
            prop_assert_eq!(here, there);
            let at = Timestamp::from_unix_millis(1_765_000_000_000).expect("a time");
            let runs: Vec<RunId> = randoms.into_iter().map(|random| RunId::new(at, random)).collect();
            let kept: Vec<bool> = runs.iter().map(|run| here.keeps(*run)).collect();
            let again: Vec<bool> = runs.iter().map(|run| there.keeps(*run)).collect();
            prop_assert_eq!(&kept, &again, "Sampling::keeps in settings.rs gives another answer for the same run");
            let count = kept.iter().filter(|kept| **kept).count();
            // A binomial count of 2048 draws strays from its mean by at most 23 in a standard
            // deviation; eight of them hold the count of every case of the fixed seed.
            let expected = 2048.0 * f64::from(share) / 100.0;
            #[allow(clippy::cast_precision_loss, reason = "a count of at most 2048")]
            let count = count as f64;
            prop_assert!((count - expected).abs() <= 8.0 * 23.0, "{} kept of 2048 at a share of {}%", count, share);
            if share == 0 { prop_assert!(count == 0.0); }
            if share == 100 { prop_assert!(count == 2048.0); }
        }
    }
}
