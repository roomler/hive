//! The state that the export keeps between two starts of the daemon: `export/state.json` in the
//! home of Hive, which the daemon reads and writes for it ([`Kept`]).
//!
//! It holds the endpoint that the state is for, the time `since` from which the export sends, the
//! position of the log up to which every run that an event touched was sent, and the runs that
//! an event touched and that were not sent yet. At a start the export sends again every run that
//! an event after that position touched, and every pending run, whole: so the collector takes
//! each span at least once, and a span that was sent just before a stop may come twice.
//!
//! A state for another endpoint is a fresh start: the new collector takes what comes from the
//! time of the change, as it would at the first switch-on. So is a state that does not read, which
//! the export says. A state that could not be read, as a file that another program holds for a
//! moment, is not: the export keeps no state over it, and tries the load again at each pass until
//! it reads ([`super::Said::Unread`]).

use core::fmt;
use std::collections::BTreeSet;
use std::io;

use hive_core::id::RunId;
use hive_core::time::Timestamp;
use hive_store::contract::Position;
use serde::{Deserialize, Serialize};

/// The version of the state that this build writes.
pub const VERSION: u32 = 1;

/// Where the state is kept. The daemon reads and writes the file in its home, as it writes its
/// own files: whole, through a file beside it that replaces it, and readable by its owner alone.
pub trait Kept: Send {
    /// The bytes that were kept, or `None` where nothing was.
    ///
    /// The export reads each answer so:
    ///
    /// - `Ok(Some(bytes))` is the kept state. Bytes that do not read as a state start the export
    ///   afresh, which it says.
    /// - `Ok(None)` is no state kept, as before the first switch-on: the export starts afresh and
    ///   keeps its state from then. A file that is missing is this answer, never an error.
    /// - An error is a state that could not be read. The export keeps no state at all, and so
    ///   writes nothing over the file, until a load succeeds: it tries again at each pass, and says
    ///   the error once. A `Kept` that gave an error for a missing file would keep no state on a
    ///   node that never had one.
    fn load(&mut self) -> io::Result<Option<Vec<u8>>>;
    /// Keeps the bytes in place of what was kept.
    fn save(&mut self, bytes: &[u8]) -> io::Result<()>;
}

/// The state of the export.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// The version of the state.
    pub version: u32,
    /// The endpoint that it is for, as the settings write it.
    pub endpoint: String,
    /// The time from which the export sends: a run whose end stands before it is not sent, and
    /// the metrics sum from it.
    pub since: Timestamp,
    /// The position of the log, as text, up to which every run that an event touched was sent.
    pub read: Option<String>,
    /// The runs that an event touched and whose spans were not all sent.
    pub pending: BTreeSet<RunId>,
}

/// Why kept bytes are not a state of this build.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StateError(pub String);

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StateError {}

impl State {
    /// The state of a first start, or of a start for another endpoint.
    pub fn fresh(endpoint: String, since: Timestamp) -> Self {
        Self {
            version: VERSION,
            endpoint,
            since,
            read: None,
            pending: BTreeSet::new(),
        }
    }

    /// Reads kept bytes: a state of [`VERSION`], and nothing else.
    pub fn read(bytes: &[u8]) -> Result<Self, StateError> {
        let state: Self =
            serde_json::from_slice(bytes).map_err(|error| StateError(error.to_string()))?;
        if state.version != VERSION {
            return Err(StateError(format!(
                "the state is of version {}, and this build reads version {VERSION}",
                state.version
            )));
        }
        Ok(state)
    }

    /// The bytes to keep.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The position that the state names, where it reads as one.
    pub fn position(&self) -> Option<Position> {
        self.read.as_deref().and_then(|text| text.parse().ok())
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use hive_core::clock::Draw;
    use hive_store::contract::StoreId;

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a time")
    }

    /// A state with a position and pending runs reads back as it was written, and its position
    /// reads back from its text.
    #[test]
    fn the_state_reads_back_what_it_wrote() {
        let since = at("2030-01-08T01:00:00.000Z");
        let store = StoreId::new(Draw::given(since, [3; 10]));
        let position = Position::new(store, NonZeroU64::new(127).expect("not zero"), 0x00c0_ffee);
        let mut state = State::fresh("http://127.0.0.1:4318".to_owned(), since);
        state.read = Some(position.to_string());
        state.pending = [
            RunId::new(since, [1; 10]),
            RunId::new(at("2030-01-08T01:00:01.000Z"), [2; 10]),
        ]
        .into();
        let bytes = state.to_bytes();
        assert_eq!(State::read(&bytes), Ok(state.clone()));
        assert_eq!(state.position(), Some(position));
        assert_eq!(
            State::fresh("http://127.0.0.1:4318".to_owned(), since).position(),
            None
        );
    }

    /// Bytes that are no state, a state with a field that this build does not know, and a state
    /// of another version do not read.
    #[test]
    fn what_is_not_a_state_of_this_build_does_not_read() {
        let since = at("2030-01-08T01:00:00.000Z");
        let state =
            String::from_utf8(State::fresh("http://127.0.0.1:4318".to_owned(), since).to_bytes())
                .expect("the state is text");
        let later = state.replace("\"version\":1", "\"version\":2");
        let unknown = state.replacen('{', "{\"more\":1,", 1);
        for bytes in [
            b"not a state".to_vec(),
            later.into_bytes(),
            unknown.into_bytes(),
        ] {
            assert!(
                State::read(&bytes).is_err(),
                "{}",
                String::from_utf8_lossy(&bytes)
            );
        }
    }
}
