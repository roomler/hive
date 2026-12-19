//! The fuzz target `statusline`: the input of the status line of Claude Code, as its adapter reads
//! it into a reading of the status of a session (`hive_claude::statusline::observe`, through the
//! adapter with the source `status_line`). The first byte chooses whether the rest comes in the
//! envelope of Hive's own command, `{"profile":"<key>","status":<the rest>}`, or alone, and
//! whether there is entropy for the made id of the reading. Any input is read without a panic, and
//! every event that the reading makes is written as text.
//!
//! The values of the seeds are invented, in the forms of the tests of the adapter.

use hive_adapter::{Adapter, Cx, Input, Known, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::event::Source;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;

/// The time of every reading: 2030-01-01T00:00:00Z, whatever the clock of the machine says.
const AT_MS: i64 = 1_893_456_000_000;

/// A clock that stands at one time.
struct Standing(Timestamp);

impl Clock for Standing {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// Random bytes that are always the same, or none at all.
struct Bytes(Option<[u8; RANDOM_BYTES]>);

impl Entropy for Bytes {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        self.0.ok_or(NoEntropy)
    }
}

/// Hive launched no session, ended none and holds the start of none.
struct Nothing;

impl Known for Nothing {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// Reads the rest of `data` as the input of the status line, in the envelope or alone, as its
/// first byte chose.
pub fn fuzz(data: &[u8]) {
    let _ = events(data);
}

/// How many events the reading of `data` makes, each written as text: none where it does not read.
fn events(data: &[u8]) -> usize {
    let Some((&choice, rest)) = data.split_first() else {
        return 0;
    };
    let Ok(at) = Timestamp::from_unix_millis(AT_MS) else {
        return 0;
    };
    let input = if choice & 1 == 0 {
        rest.to_vec()
    } else {
        [br#"{"profile":"night","status":"#.as_slice(), rest, b"}"].concat()
    };
    let clock = Standing(at);
    let entropy = Bytes((choice & 2 == 0).then_some([3; RANDOM_BYTES]));
    let cx = Cx::new(
        NodeId::new(at, [7; RANDOM_BYTES]),
        &clock,
        &entropy,
        &Nothing,
    );
    let Ok(observed) =
        ClaudeCode::observing().observe(Input::new(&Source::StatusLine, &input), &cx)
    else {
        return 0;
    };
    for event in &observed.events {
        if let Err(error) = serde_json::to_string(event) {
            panic!("an event that the reading of a status line made is written as text: {error}");
        }
    }
    observed.events.len()
}

#[cfg(test)]
#[test]
fn the_seeds_are_read_without_a_panic() {
    hive_testkit::nightly::seeds::play(file!(), fuzz);
}

/// The seeds that make a reading reach the reading of the adapter, so a target that read them as
/// another source, or with a context that refuses them, fails here.
#[cfg(test)]
#[test]
fn the_seeds_of_a_status_make_a_reading() {
    let made: Vec<String> = hive_testkit::nightly::seeds::read(file!())
        .into_iter()
        .filter(|(_, data)| events(data) > 0)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        made,
        [
            "a-the-first-status-of-a-session",
            "b-a-status-with-the-cache-and-the-limits",
            "c-a-status-in-the-envelope",
        ],
        "the seeds of a status that names its session, with entropy, make a reading",
    );
}
