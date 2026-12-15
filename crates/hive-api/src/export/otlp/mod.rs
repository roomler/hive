//! OTLP, the protocol of OpenTelemetry, over HTTP with the encoding JSON: what is sent
//! ([`wire`]), how ([`http`]), and what an answer means ([`outcome`]).
//!
//! The export writes the protocol by hand and takes no library of OpenTelemetry: the libraries are
//! below their version 1.0, read the real clock and make ids at random, while the export builds
//! whole traces from the log with ids of its own. The few types of the protocol that it sends
//! stand in [`wire`], behind the small interface [`Transport`], so a library can take their place
//! later without a change outside this module.
//!
//! What the export does with an answer:
//!
//! | Answer | [`Outcome`] | What the export does |
//! |---|---|---|
//! | 2xx | `Taken` | done; a count of refused items in `partialSuccess` is said once |
//! | 429, 502, 503, 504, no answer | `Again` | sends it again after the [`Backoff`], which honours `Retry-After` up to five minutes |
//! | 413 | `TooLarge` | sends it again in halves |
//! | 3xx, 401, 403, 404, 405, 415 | `Refused` | keeps it, sends it again after the longest wait, says so once |
//! | any other 4xx or 5xx | `Dropped` | drops it and says how many spans it held |

pub mod http;
pub mod wire;

use std::io;

use hive_core::time::Duration;
use serde_json::Value;

/// The version of Hive, which the resource, the scope and the header `User-Agent` name.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a batch holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Signal {
    /// Spans, posted to `/v1/traces`.
    Traces,
    /// Metrics, posted to `/v1/metrics`.
    Metrics,
}

impl Signal {
    /// The path of the signal below the base of the endpoint.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Traces => "/v1/traces",
            Self::Metrics => "/v1/metrics",
        }
    }
}

/// An answer of the collector.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Answer {
    /// Its status.
    pub status: u16,
    /// The wait that its header `Retry-After` asks for, in whole seconds.
    pub retry_after: Option<Duration>,
    /// Its body, at most [`MOST_ANSWER`] bytes of it.
    pub body: Vec<u8>,
}

/// The longest body of an answer that the export reads.
pub const MOST_ANSWER: usize = 64 * 1024;

/// The longest body of a batch that the export sends: a trace with more spans goes in several.
pub const MOST_BATCH: usize = 4 * 1024 * 1024;

/// The way to the collector.
pub trait Transport: Send {
    /// Posts one batch and gives the collector's answer, or why there was none.
    fn post(&mut self, signal: Signal, body: &[u8]) -> io::Result<Answer>;
}

/// What became of a batch.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// The collector took it; it may have refused some of its items, by their count.
    Taken {
        /// The items that the collector said it refused.
        refused: u64,
    },
    /// No answer, or an answer that asks for the batch again later: 429, 502, 503 and 504. It is
    /// kept and sent again after the wait.
    Again {
        /// The wait that the collector asked for.
        after: Option<Duration>,
    },
    /// The batch is too large (413): it is sent again in halves.
    TooLarge,
    /// An answer that trying again soon does not mend: a redirection, 401, 403, 404, 405 and 415.
    /// It is kept and sent again after the longest wait.
    Refused {
        /// The status.
        status: u16,
    },
    /// Any other answer of 400 or more: the batch is dropped.
    Dropped {
        /// The status.
        status: u16,
    },
}

/// What an answer, or the lack of one, means for the batch.
///
/// A status below 200 or above 599 is no answer that HTTP/1.1 gives to a post that asks for no
/// interim answer, so it counts as no answer at all: the batch is sent again.
pub fn outcome(answer: io::Result<Answer>) -> Outcome {
    let Ok(answer) = answer else {
        return Outcome::Again { after: None };
    };
    match answer.status {
        200..=299 => Outcome::Taken {
            refused: refused(&answer.body),
        },
        429 | 502 | 503 | 504 => Outcome::Again {
            after: answer.retry_after,
        },
        413 => Outcome::TooLarge,
        status @ (300..=399 | 401 | 403 | 404 | 405 | 415) => Outcome::Refused { status },
        status @ 400..=599 => Outcome::Dropped { status },
        _ => Outcome::Again { after: None },
    }
}

/// The items that the body of a taken batch says were refused: its `partialSuccess`, with the
/// count as decimal text or as a number. A body that says nothing of it, or that is not JSON,
/// refused nothing.
fn refused(body: &[u8]) -> u64 {
    let Ok(response) = serde_json::from_slice::<wire::ExportResponse>(body) else {
        return 0;
    };
    let Some(partial) = response.partial_success else {
        return 0;
    };
    count(partial.rejected_spans.as_ref())
        .saturating_add(count(partial.rejected_data_points.as_ref()))
}

/// A count of `partialSuccess`, as decimal text or as a number.
fn count(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::String(text)) => text.parse().unwrap_or(0),
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        _ => 0,
    }
}

/// The wait before a batch is sent again: one second, doubled after each failure in a row up to
/// [`LONGEST_WAIT_MS`], or the wait that the collector asked for where it is longer, up to the
/// same bound. A batch that the collector took sets it back to one second. The wait is a time of
/// the clock of Hive, which the export compares with the time of its next pass.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Backoff {
    failures: u32,
}

/// The first wait before a batch is sent again: one second.
pub const FIRST_WAIT_MS: u64 = 1000;

/// The longest wait before a batch is sent again: five minutes.
pub const LONGEST_WAIT_MS: u64 = 5 * 60 * 1000;

impl Backoff {
    /// The wait after one more failure. `asked` is the wait that the collector asked for, which
    /// counts where it is longer than the backoff's own.
    pub fn failed(&mut self, asked: Option<Duration>) -> Duration {
        let own = FIRST_WAIT_MS.saturating_mul(1 << self.failures.min(20));
        let asked = asked.map_or(0, Duration::as_millis);
        self.failures = self.failures.saturating_add(1);
        millis(own.max(asked).min(LONGEST_WAIT_MS))
    }

    /// The collector took a batch.
    pub fn taken(&mut self) {
        self.failures = 0;
    }

    /// The longest wait, after which a refused batch is sent again.
    pub fn longest() -> Duration {
        millis(LONGEST_WAIT_MS)
    }
}

/// A duration of at most [`LONGEST_WAIT_MS`], which a duration always holds.
fn millis(millis: u64) -> Duration {
    Duration::from_millis(millis).unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(status: u16) -> io::Result<Answer> {
        Ok(Answer {
            status,
            retry_after: None,
            body: Vec::new(),
        })
    }

    fn seconds(seconds: u64) -> Duration {
        Duration::from_millis(seconds * 1000).expect("a short duration")
    }

    #[test]
    fn each_status_has_its_outcome() {
        for status in [200, 202, 204, 299] {
            assert_eq!(
                outcome(answered(status)),
                Outcome::Taken { refused: 0 },
                "{status}"
            );
        }
        for status in [429, 502, 503, 504] {
            assert_eq!(
                outcome(answered(status)),
                Outcome::Again { after: None },
                "{status}"
            );
        }
        assert_eq!(outcome(answered(413)), Outcome::TooLarge);
        for status in [301, 302, 307, 308, 401, 403, 404, 405, 415] {
            assert_eq!(
                outcome(answered(status)),
                Outcome::Refused { status },
                "{status}"
            );
        }
        for status in [400, 402, 406, 409, 410, 422, 431, 500, 501, 505, 599] {
            assert_eq!(
                outcome(answered(status)),
                Outcome::Dropped { status },
                "{status}"
            );
        }
        for status in [0, 100, 101, 199, 600, 999] {
            assert_eq!(
                outcome(answered(status)),
                Outcome::Again { after: None },
                "{status}"
            );
        }
        let refused_connection = Err(io::Error::from(io::ErrorKind::ConnectionRefused));
        assert_eq!(outcome(refused_connection), Outcome::Again { after: None });
        let timed_out = Err(io::Error::from(io::ErrorKind::TimedOut));
        assert_eq!(outcome(timed_out), Outcome::Again { after: None });
    }

    #[test]
    fn an_answer_that_asks_for_a_wait_carries_it_to_its_outcome() {
        let answer = Answer {
            status: 503,
            retry_after: Some(seconds(7)),
            body: Vec::new(),
        };
        assert_eq!(
            outcome(Ok(answer)),
            Outcome::Again {
                after: Some(seconds(7))
            }
        );
    }

    #[test]
    fn a_partial_success_gives_the_count_that_was_refused() {
        let taken = |body: &str| {
            outcome(Ok(Answer {
                status: 200,
                retry_after: None,
                body: body.as_bytes().to_vec(),
            }))
        };
        assert_eq!(
            taken(r#"{"partialSuccess":{"rejectedSpans":"3","errorMessage":"too old"}}"#),
            Outcome::Taken { refused: 3 }
        );
        assert_eq!(
            taken(r#"{"partialSuccess":{"rejectedDataPoints":4}}"#),
            Outcome::Taken { refused: 4 }
        );
        assert_eq!(
            taken(r#"{"partialSuccess":{}}"#),
            Outcome::Taken { refused: 0 }
        );
        assert_eq!(taken("{}"), Outcome::Taken { refused: 0 });
        assert_eq!(taken(""), Outcome::Taken { refused: 0 });
        assert_eq!(taken("not json"), Outcome::Taken { refused: 0 });
    }

    #[test]
    fn the_wait_doubles_to_five_minutes_and_a_taken_batch_sets_it_back() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..12)
            .map(|_| backoff.failed(None).as_millis() / 1000)
            .collect();
        assert_eq!(
            waits,
            [1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300, 300],
            "one second, doubled after each failure, up to five minutes"
        );
        for _ in 0..100 {
            assert_eq!(backoff.failed(None), Backoff::longest());
        }
        backoff.taken();
        assert_eq!(backoff.failed(None), seconds(1));
        assert_eq!(backoff.failed(None), seconds(2));
    }

    #[test]
    fn retry_after_is_honoured_up_to_the_longest_wait() {
        let mut backoff = Backoff::default();
        assert_eq!(
            backoff.failed(Some(seconds(120))),
            seconds(120),
            "a longer wait that the collector asks for counts"
        );
        assert_eq!(
            backoff.failed(Some(seconds(3600))),
            seconds(300),
            "the wait that the collector asks for is held to five minutes"
        );
        assert_eq!(
            backoff.failed(Some(Duration::ZERO)),
            seconds(4),
            "a shorter wait than the backoff's own does not shorten it"
        );
        assert_eq!(backoff.failed(None), seconds(8));
        assert_eq!(Backoff::longest(), seconds(300));
    }
}
