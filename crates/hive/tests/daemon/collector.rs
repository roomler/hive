//! A collector of OTLP over HTTP for the tests of the export of the daemon. It listens on a port
//! of the loopback address that the test holds, answers every post `200` with an empty object of
//! JSON, and hands the bodies of the posts of traces to the test, which reads the runs that they
//! hold by the attribute `hive.run.id` of their spans. Nothing of it reaches past this node.

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hive_testkit::runner::process::Deadline;
use serde_json::Value;

/// The bound of each read and write of a post.
const WAIT: Duration = Duration::from_secs(30);

/// The key of the attribute of a span that names its run.
const RUN_ID: &str = "hive.run.id";

/// The answer to every post.
const TAKEN: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";

/// A collector that listens until it is dropped.
pub(super) struct Collector {
    address: SocketAddr,
    traces: mpsc::Receiver<Vec<u8>>,
    ended: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl Collector {
    /// A collector on `listener`, which the test bound on a port of `127.0.0.1` and holds until
    /// the collector takes it, so that no other test takes the port in between.
    pub(super) fn on(listener: TcpListener) -> Self {
        let address = listener
            .local_addr()
            .unwrap_or_else(|why| panic!("the address of the collector: {why}"));
        let (posted, traces) = mpsc::channel();
        let ended = Arc::new(AtomicBool::new(false));
        let accepting = {
            let ended = Arc::clone(&ended);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if ended.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(stream) = stream else {
                        continue;
                    };
                    if let Some((path, body)) = taken(&stream)
                        && path.ends_with("/v1/traces")
                        && posted.send(body).is_err()
                    {
                        return;
                    }
                }
            })
        };
        Self {
            address,
            traces,
            ended,
            accepting: Some(accepting),
        }
    }

    /// Waits within `bound` until the posts of traces hold a span of each run of `runs`, and gives
    /// the runs of which none came.
    pub(super) fn until_every_run(
        &self,
        runs: &BTreeSet<String>,
        bound: Duration,
    ) -> BTreeSet<String> {
        let mut missing = runs.clone();
        let deadline = Deadline::after(bound);
        while !missing.is_empty() {
            let Ok(body) = self.traces.recv_timeout(deadline.left()) else {
                break;
            };
            for run in runs_of(&body) {
                missing.remove(&run);
            }
        }
        missing
    }

    /// The runs of the first post of traces that comes within `bound`, or `None` where none comes.
    pub(super) fn first_traces(&self, bound: Duration) -> Option<BTreeSet<String>> {
        self.traces
            .recv_timeout(bound)
            .ok()
            .map(|body| runs_of(&body))
    }
}

impl Drop for Collector {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::SeqCst);
        // A connection wakes the accept that waits, which then sees the end.
        let _ = TcpStream::connect(self.address);
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

/// Reads one post whole from `stream` and answers it: its path and its body, or `None` where it
/// does not read.
fn taken(stream: &TcpStream) -> Option<(String, Vec<u8>)> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split(' ').nth(1)?.to_owned();
    let mut length = 0;
    loop {
        line.clear();
        reader.read_line(&mut line).ok()?;
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let mut writer = stream;
    writer.write_all(TAKEN).ok()?;
    Some((path, body))
}

/// The runs that the spans of a post of traces name.
fn runs_of(body: &[u8]) -> BTreeSet<String> {
    let mut runs = BTreeSet::new();
    if let Ok(value) = serde_json::from_slice::<Value>(body) {
        gather(&value, &mut runs);
    }
    runs
}

/// Gathers the value of every attribute `hive.run.id` below `value`.
fn gather(value: &Value, runs: &mut BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            if fields.get("key").and_then(Value::as_str) == Some(RUN_ID)
                && let Some(run) = fields["value"]["stringValue"].as_str()
            {
                runs.insert(run.to_owned());
            }
            for field in fields.values() {
                gather(field, runs);
            }
        }
        Value::Array(items) => {
            for item in items {
                gather(item, runs);
            }
        }
        _ => {}
    }
}
