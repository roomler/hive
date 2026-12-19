//! The fuzz target `hooks`: the input of a hook of Claude Code, as its adapter reads it into events
//! (`hive_claude::hooks::observe`, through the adapter with the source `hook`). The first byte
//! chooses what Hive knows of the session and of the home, and the rest is the input. Any input is
//! read without a panic, and every event that the reading makes is written as text.
//!
//! The values of the seeds are invented, in the forms of the tests of the adapter.

use hive_adapter::{Adapter, Cx, Input, Known, Tree};
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::event::Source;
use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, RANDOM_BYTES, RunId, SessionId};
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

/// What Hive knows of every session, as the first byte chose: whether Hive launched it, under
/// which tree, whether it holds its start, and whether it ended it.
struct Knows {
    launched: Option<Tree>,
    started: bool,
    ended: bool,
}

impl Known for Knows {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        self.launched
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        self.ended.then_some(EndCause::Closed {})
    }

    fn started(&self, _: SessionId) -> bool {
        self.started
    }
}

/// Reads the rest of `data` as the input of a hook, with what its first byte chose: whether Hive
/// holds the start of the session, whether it ended it, whether the home has a person, whether
/// there is entropy for a made id, and whether Hive launched the session.
pub fn fuzz(data: &[u8]) {
    let _ = events(data);
}

/// How many events the reading of `data` makes, each written as text: none where it does not read.
fn events(data: &[u8]) -> usize {
    let Some((&choice, input)) = data.split_first() else {
        return 0;
    };
    let Ok(at) = Timestamp::from_unix_millis(AT_MS) else {
        return 0;
    };
    let clock = Standing(at);
    let entropy = Bytes((choice & 8 == 0).then_some([3; RANDOM_BYTES]));
    let known = Knows {
        launched: (choice & 16 != 0).then(|| {
            Tree::new(
                RunId::new(at, [1; RANDOM_BYTES]),
                AgentId::new(at, [2; RANDOM_BYTES]),
                SessionId::new(at, [4; RANDOM_BYTES]),
            )
        }),
        started: choice & 1 != 0,
        ended: choice & 2 != 0,
    };
    let person = (choice & 4 != 0).then(|| PersonId::new(at, [9; RANDOM_BYTES]));
    let cx =
        Cx::new(NodeId::new(at, [7; RANDOM_BYTES]), &clock, &entropy, &known).with_person(person);
    let Ok(observed) = ClaudeCode::observing().observe(Input::new(&Source::Hook, input), &cx)
    else {
        return 0;
    };
    for event in &observed.events {
        if let Err(error) = serde_json::to_string(event) {
            panic!("an event that the reading of a hook made is written as text: {error}");
        }
    }
    observed.events.len()
}

#[cfg(test)]
#[test]
fn the_seeds_are_read_without_a_panic() {
    hive_testkit::nightly::seeds::play(file!(), fuzz);
}

/// The seeds that make events reach the reading of the adapter, so a target that read them as
/// another source, or with a context that refuses them, fails here.
#[cfg(test)]
#[test]
fn the_seeds_of_the_points_that_are_read_make_events() {
    let made: Vec<String> = hive_testkit::nightly::seeds::read(file!())
        .into_iter()
        .filter(|(_, data)| events(data) > 0)
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        made,
        [
            "a-a-session-that-starts",
            "b-a-prompt-of-the-person",
            "c-a-call-of-a-tool",
            "d-a-task-that-a-call-made",
            "g-the-stop-of-a-worker",
            "j-a-prompt-in-a-session-that-hive-launched",
        ],
        "the seeds of a point that is read, with entropy and with a session that Hive did not end, make events",
    );
}
