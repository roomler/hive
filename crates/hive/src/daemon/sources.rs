//! The system's clock, the system's randomness and the timer of real time. No other module of the
//! binary reads the first two or sets the third: everything else takes a [`Clock`] and an
//! [`Entropy`], and the socket of the daemon bounds what a client may hold with a [`Deadline`].

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hive_core::clock::{Clock, Entropy, NoEntropy};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;

/// The clock of the system, in whole milliseconds.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[allow(
        clippy::disallowed_methods,
        reason = "the one reading of the system's clock, which every other module takes as a Clock"
    )]
    fn now(&self) -> Timestamp {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|since| i64::try_from(since.as_millis()).ok())
            .unwrap_or(0);
        Timestamp::from_unix_millis(millis)
            .or_else(|_| Timestamp::from_unix_millis(0))
            .unwrap_or_else(|_| unreachable!("the first millisecond of Unix time is a time"))
    }
}

/// The randomness of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemEntropy;

impl Entropy for SystemEntropy {
    fn draw(&self) -> Result<[u8; RANDOM_BYTES], NoEntropy> {
        let mut bytes = [0; RANDOM_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| NoEntropy)?;
        Ok(bytes)
    }
}

/// A deadline of real time, ready once its wait has passed: the one timer of the daemon. Its socket
/// sets one for the head and the body of a request, for a close in stages, for the grace of a stop,
/// for the tick that closes the runs whose sessions ended (the module doc of `listen.rs`), and for
/// the next scan of the files of the registry (`defined.rs`). It runs on the timer of the runtime
/// of tokio.
pub struct Deadline(Pin<Box<tokio::time::Sleep>>);

impl Deadline {
    /// A deadline `wait` from now.
    #[allow(
        clippy::disallowed_methods,
        reason = "the one timer of real time, with which the socket of the daemon bounds what a client may hold"
    )]
    pub fn after(wait: Duration) -> Self {
        Self(Box::pin(tokio::time::sleep(wait)))
    }

    /// Whether the deadline has passed. Until it has, the waker of `cx` is woken when it does.
    pub fn passed(&mut self, cx: &mut Context<'_>) -> bool {
        self.0.as_mut().poll(cx).is_ready()
    }
}

impl Future for Deadline {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        self.0.as_mut().poll(cx)
    }
}

/// Waits `wait` of real time on the thread that calls it: the one wait of real time outside the
/// runtime. A start pauses between two reads of its `api.json` that the system did not let it read
/// (the module doc of `listen.rs`, The start), and a command line between two looks at the daemon
/// that it waits for (`command.rs`), each a bounded count of pauses, so no code reads a clock to
/// know how long it waited.
#[allow(
    clippy::disallowed_methods,
    reason = "the one wait of real time outside the runtime, which the start and the command line count"
)]
pub fn pause(wait: Duration) {
    std::thread::sleep(wait);
}

/// The 32 random bytes of a token.
pub fn token_bytes() -> Result<[u8; 32], NoEntropy> {
    drawn()
}

/// The 32 random bytes of the proof key of `api.json`, which the daemon draws beside its token.
pub fn proof_bytes() -> Result<[u8; 32], NoEntropy> {
    drawn()
}

/// The 16 random bytes of the nonce of one request of the command line.
pub fn nonce_bytes() -> Result<[u8; 16], NoEntropy> {
    drawn()
}

/// `N` bytes of the system's randomness.
fn drawn<const N: usize>() -> Result<[u8; N], NoEntropy> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| NoEntropy)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use hive_core::clock::draw;
    use hive_core::event::EventId;

    use super::*;

    /// Bytes as one number, the first byte the highest, so that two draws can be told to count
    /// on or not: the last sixteen bytes where there are more.
    fn number(bytes: &[u8]) -> u128 {
        let last = &bytes[bytes.len().saturating_sub(16)..];
        last.iter()
            .fold(0, |number, byte| (number << 8) | u128::from(*byte))
    }

    /// Whether the second number is the first counted on by one, either way.
    fn counted(first: u128, second: u128) -> bool {
        second == first.wrapping_add(1) || first == second.wrapping_add(1)
    }

    #[test]
    fn two_draws_of_the_system_differ_and_do_not_count() {
        let one = SystemEntropy.draw().expect("the system draws");
        let two = SystemEntropy.draw().expect("the system draws again");
        assert_ne!(one, two, "two draws of the system differ");
        assert!(
            !counted(number(&one), number(&two)),
            "a draw of the system is no counter: {one:?} then {two:?}"
        );
        let first = token_bytes().expect("the system draws a token");
        let second = token_bytes().expect("the system draws another token");
        assert_ne!(first, second, "two tokens differ");
        assert!(
            !counted(number(&first), number(&second)),
            "a token is no counter"
        );
        let key = proof_bytes().expect("the system draws a proof key");
        assert!(
            key != first && key != second,
            "a proof key is drawn apart from the token"
        );
        let one = nonce_bytes().expect("the system draws a nonce");
        let two = nonce_bytes().expect("the system draws another nonce");
        assert_ne!(one, two, "two nonces differ");
        assert!(
            !counted(number(&one), number(&two)),
            "a nonce is no counter"
        );
        let made = || {
            draw(&SystemClock, &SystemEntropy)
                .expect("the system draws")
                .id(EventId::new)
        };
        assert_ne!(made(), made(), "two ids that the system makes differ");
    }
}
