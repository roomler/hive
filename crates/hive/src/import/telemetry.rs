//! The receiver of the telemetry of Claude Code: what the daemon calls for each body that the
//! exporter of logs posts to `/telemetry/claude-code/v1/logs`.
//!
//! It takes the signal `logs` alone, in the content type `application/json` alone, and hands the
//! body to the adapter as an input of the source `telemetry`, inside the job of the keeper, with
//! the context of the tree that the writer holds, as a hook is observed. Its join with the daemon
//! of block B14 makes it the `Receiver` that `parts::receivers()` names.
//!
//! What the adapter observed comes with the lines that the daemon says of the body
//! ([`Received::said`]): each word of `query_source` that the adapter does not know, once for the
//! life of the receiver (decision D19 of block B13). Its requests are written from telemetry as
//! side requests and counted with every body; the word is named once, so that a part of the
//! harness that a new release adds shows in the daemon's diagnostics without a line for each
//! request. At most [`NAMED_MOST`] words are named: a sender that makes up words fills no memory.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use hive_adapter::{Adapter as _, Cx, ObserveError, Observed};
use hive_claude::adapter::ClaudeCode;
use hive_core::id::ReportedName;

/// The content type that the receiver reads.
pub const JSON: &str = "application/json";

/// Why the receiver takes no body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// A signal other than `logs`: the daemon answers `404`.
    Signal,
    /// A content type other than [`JSON`], such as protobuf: the daemon answers `415`.
    ContentType,
}

/// The most words of `query_source` that the receiver names in its life.
pub const NAMED_MOST: usize = 64;

/// What the receiver made of one body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Received {
    /// What the adapter observed of it.
    pub observed: Observed,
    /// What the daemon says of it in its diagnostics, each line once for the life of the receiver.
    pub said: Vec<String>,
}

/// The receiver of Claude Code.
pub struct Telemetry {
    adapter: ClaudeCode,
    /// The words of `query_source` that the receiver has named.
    named: Mutex<BTreeSet<ReportedName>>,
}

impl Telemetry {
    /// The receiver, with an adapter that observes.
    pub fn new() -> Self {
        Self {
            adapter: ClaudeCode::observing(),
            named: Mutex::new(BTreeSet::new()),
        }
    }

    /// The name of the harness, the last word of the path.
    pub fn harness(&self) -> &'static str {
        hive_claude::adapter::HARNESS
    }

    /// Whether the receiver takes a body of this signal in this content type, before it is read.
    pub fn takes(&self, signal: &str, content_type: &str) -> Result<(), Refused> {
        if signal != "logs" {
            return Err(Refused::Signal);
        }
        let essence = content_type.split(';').next().unwrap_or_default().trim();
        if !essence.eq_ignore_ascii_case(JSON) {
            return Err(Refused::ContentType);
        }
        Ok(())
    }

    /// Observes one body that [`Telemetry::takes`] took, as the adapter observes an input of the
    /// source `telemetry`, with a line for each word of `query_source` that the adapter does not
    /// know and that the receiver has not named before.
    pub fn receive(&self, body: &[u8], cx: &Cx<'_>) -> Result<Received, ObserveError> {
        let (observed, unknown) =
            hive_claude::telemetry::observe_naming(self.adapter.declaration(), body, cx);
        let mut named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        let mut said = Vec::new();
        for word in unknown {
            if named.len() < NAMED_MOST && named.insert(word.clone()) {
                said.push(format!(
                    "hive daemon: telemetry of {} names requests by the query_source {word}, which the adapter does not know: they are written from telemetry as side requests and counted, and the word is named once",
                    self.harness()
                ));
            }
        }
        Ok(Received { observed, said })
    }
}

impl Default for Telemetry {
    fn default() -> Self {
        Self::new()
    }
}
